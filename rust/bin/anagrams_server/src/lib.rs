//! HTTP server: the search page and `GET /api/search`, which streams matches as they are found.

mod search_job;

use anagrams::{Dictionary, Query};
use anagrams_app::api::{SEARCH_CONTENT_TYPE, SEARCH_PATH};
use anagrams_app::messages;
use anagrams_app::{App, OUTPUT_NAME, PKG_DIR, shell};
use axum::Router;
use axum::body::Body;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures::StreamExt;
use leptos::prelude::{Env, LeptosOptions};
use leptos_axum::{LeptosRoutes, generate_route_list};
use std::convert::Infallible;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Semaphore, mpsc};
use tokio_stream::wrappers::ReceiverStream;

/// Files of the WebAssembly bundle, embedded into the release binary.
#[derive(Clone, Copy)]
pub struct Assets {
    pub js: &'static [u8],
    pub wasm: &'static [u8],
}

/// Shared state of every request.
#[derive(Clone)]
pub struct AppState {
    pub options: LeptosOptions,
    pub dictionary: Arc<Dictionary>,
    pub searches: Arc<Semaphore>,
    pub timeout: Duration,
    pub max_matches: usize,
    pub assets: Assets,
}

impl axum::extract::FromRef<AppState> for LeptosOptions {
    fn from_ref(state: &AppState) -> Self {
        state.options.clone()
    }
}

pub fn router(state: AppState) -> Router {
    let options = state.options.clone();
    let routes = generate_route_list(App);
    Router::new()
        .route(SEARCH_PATH, get(search))
        .route("/pkg/{file}", get(asset))
        .route("/ping", get(ping))
        .route("/version", get(version))
        .leptos_routes(&state, routes, move || shell(options.clone()))
        .fallback(not_found)
        .with_state(state)
}

pub fn leptos_options() -> LeptosOptions {
    LeptosOptions::builder()
        .output_name(OUTPUT_NAME)
        .site_pkg_dir(PKG_DIR)
        .env(Env::PROD)
        .build()
}

async fn ping() -> &'static str {
    "ok\n"
}

async fn version() -> String {
    format!("{}\n", build_info::PROGRAM_VERSION)
}

async fn not_found() -> (StatusCode, &'static str) {
    (StatusCode::NOT_FOUND, "Страница не найдена")
}

async fn search(State(state): State<AppState>, RawQuery(raw): RawQuery) -> Response {
    let raw = raw.unwrap_or_default();
    let prepared = match Query::from_url_query(&raw).and_then(|query| query.prepare()) {
        Ok(prepared) => prepared,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                messages::query_error(&error),
            )
                .into_response();
        }
    };

    let Ok(permit) = state.searches.clone().acquire_owned().await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };

    let (tx, rx) = mpsc::channel(8);
    let dictionary = Arc::clone(&state.dictionary);
    let timeout = state.timeout;
    let max_matches = state.max_matches;
    let query_for_log = raw;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let started = std::time::Instant::now();
        let report = search_job::run(&dictionary, &prepared, timeout, max_matches, &tx);
        tracing::info!(
            query = %query_for_log,
            found = report.found,
            reason = report.reason,
            elapsed_ms = started.elapsed().as_millis() as u64,
            "search finished"
        );
    });

    let body = Body::from_stream(ReceiverStream::new(rx).map(Ok::<String, Infallible>));
    Response::builder()
        .header(header::CONTENT_TYPE, SEARCH_CONTENT_TYPE)
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-accel-buffering", "no")
        .body(body)
        .expect("search response")
}

async fn asset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(file): Path<String>,
) -> Response {
    let bytes = if file == format!("{OUTPUT_NAME}.js") {
        state.assets.js
    } else if file == format!("{OUTPUT_NAME}_bg.wasm") {
        state.assets.wasm
    } else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if bytes.is_empty() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let tag = etag(bytes);
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        == Some(tag.as_str())
    {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let content_type = if file.ends_with(".wasm") {
        "application/wasm"
    } else {
        "text/javascript; charset=utf-8"
    };
    Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-cache")
        .header(header::ETAG, tag)
        .body(Body::from(bytes))
        .expect("asset response")
}

fn etag(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("\"{:x}\"", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anagrams_app::api::{FinishReason, SearchEvent};
    use axum::body::to_bytes;
    use axum::http::Request;
    use tower::ServiceExt;

    fn state(max_matches: usize) -> AppState {
        AppState {
            options: leptos_options(),
            dictionary: Arc::new(Dictionary::parse("кот\nток\nкто\nсок\n").unwrap()),
            searches: Arc::new(Semaphore::new(2)),
            timeout: Duration::from_secs(2),
            max_matches,
            assets: Assets {
                js: b"console.log('ok');\n",
                wasm: b"\0asm",
            },
        }
    }

    async fn body(response: Response) -> String {
        let bytes = to_bytes(response.into_body(), 2_000_000).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    fn events(text: &str) -> Vec<SearchEvent> {
        text.lines()
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[tokio::test]
    async fn test_ping_and_version() {
        let response = router(state(10))
            .oneshot(Request::get("/ping").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body(response).await, "ok\n");

        let response = router(state(10))
            .oneshot(Request::get("/version").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert!(!body(response).await.trim().is_empty());
    }

    #[tokio::test]
    async fn test_page_renders_query() {
        let response = router(state(10))
            .oneshot(
                Request::get("/?q=%D0%BA%D0%BE%D1%82")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let html = body(response).await;
        assert!(html.contains("value=\"кот\""), "{html}");
        assert!(html.contains("Поиск… найдено: 0"), "{html}");
        assert!(html.contains("/pkg/anagrams_app.js"), "{html}");
        assert!(html.contains("#def7f6"), "{html}");
    }

    #[tokio::test]
    async fn test_search_streams_matches() {
        let response = router(state(10))
            .oneshot(
                Request::get("/api/search?q=%D0%BA%D0%BE%D1%82")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            SEARCH_CONTENT_TYPE
        );
        let parsed = events(&body(response).await);
        let matches: Vec<&str> = parsed
            .iter()
            .filter_map(|event| match event {
                SearchEvent::Matches { matches } => Some(matches.as_slice()),
                SearchEvent::Finished { .. } => None,
            })
            .flatten()
            .map(String::as_str)
            .collect();
        assert_eq!(matches, ["кот", "кто", "ток"]);
        assert_eq!(
            parsed.last(),
            Some(&SearchEvent::Finished {
                found: 3,
                reason: FinishReason::Exhausted,
            })
        );
    }

    #[tokio::test]
    async fn test_search_limit() {
        let response = router(state(1))
            .oneshot(
                Request::get("/api/search?q=%D0%BA%D0%BE%D1%82")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let parsed = events(&body(response).await);
        assert_eq!(
            parsed.last(),
            Some(&SearchEvent::Finished {
                found: 1,
                reason: FinishReason::LimitReached,
            })
        );
    }

    #[tokio::test]
    async fn test_bad_query() {
        let response = router(state(10))
            .oneshot(
                Request::get("/api/search?wmin=два")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let text = body(response).await;
        assert!(text.contains("число слов"), "{text}");
    }

    #[tokio::test]
    async fn test_asset() {
        let app = router(state(10));
        let response = app
            .oneshot(
                Request::get("/pkg/anagrams_app.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let etag = response.headers().get(header::ETAG).unwrap().clone();
        assert_eq!(body(response).await, "console.log('ok');\n");

        let response = router(state(10))
            .oneshot(
                Request::get("/pkg/anagrams_app.js")
                    .header(header::IF_NONE_MATCH, etag)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_MODIFIED);

        let response = router(state(10))
            .oneshot(Request::get("/pkg/missing.js").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
