//! Browser side of `GET /api/search`: a cancellable stream of [`SearchEvent`]s.

use crate::api::SearchEvent;
use crate::search::SearchFailure;
use futures::StreamExt;
use wasm_bindgen::JsCast;
use wasm_streams::ReadableStream;

/// A response body of newline-delimited [`SearchEvent`]s.
///
/// Dropping the stream aborts the request.
pub struct EventStream {
    stream: std::pin::Pin<
        Box<dyn futures::Stream<Item = Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue>>>,
    >,
    buffer: Vec<u8>,
    _abort: AbortOnDrop,
}

struct AbortOnDrop(web_sys::AbortController);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub async fn open(url: &str) -> Result<EventStream, SearchFailure> {
    let window = web_sys::window().ok_or(SearchFailure::Network)?;
    let controller = web_sys::AbortController::new().map_err(|_| SearchFailure::Network)?;
    let init = web_sys::RequestInit::new();
    init.set_method("GET");
    init.set_signal(Some(&controller.signal()));

    let value = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str_and_init(url, &init))
        .await
        .map_err(|_| SearchFailure::Network)?;
    let response: web_sys::Response = value.dyn_into().map_err(|_| SearchFailure::Network)?;
    if !response.ok() {
        return Err(http_error(response).await);
    }
    let body = response.body().ok_or(SearchFailure::Network)?;
    Ok(EventStream {
        stream: Box::pin(ReadableStream::from_raw(body).into_stream()),
        buffer: Vec::new(),
        _abort: AbortOnDrop(controller),
    })
}

impl EventStream {
    /// The next event, or `None` when the response has ended.
    pub async fn next_event(&mut self) -> Option<Result<SearchEvent, SearchFailure>> {
        loop {
            if let Some(line) = take_line(&mut self.buffer) {
                if line.is_empty() {
                    continue;
                }
                return Some(parse_line(line));
            }
            match self.stream.next().await {
                None => {
                    if self.buffer.is_empty() {
                        return None;
                    }
                    return Some(parse_line(std::mem::take(&mut self.buffer)));
                }
                Some(Err(_)) => return Some(Err(SearchFailure::Network)),
                Some(Ok(value)) => match chunk_bytes(value) {
                    Ok(bytes) => self.buffer.extend(bytes),
                    Err(error) => return Some(Err(error)),
                },
            }
        }
    }
}

fn parse_line(line: Vec<u8>) -> Result<SearchEvent, SearchFailure> {
    let text = String::from_utf8(line).map_err(|error| SearchFailure::Server(error.to_string()))?;
    serde_json::from_str(&text).map_err(|error| SearchFailure::Server(error.to_string()))
}

fn take_line(buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    let end = buffer.iter().position(|byte| *byte == b'\n')?;
    let mut line: Vec<u8> = buffer.drain(..=end).collect();
    line.pop();
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    Some(line)
}

fn chunk_bytes(value: wasm_bindgen::JsValue) -> Result<Vec<u8>, SearchFailure> {
    if let Some(text) = value.as_string() {
        return Ok(text.into_bytes());
    }
    let array = value
        .dyn_into::<js_sys::Uint8Array>()
        .map_err(|_| SearchFailure::Server("chunk is not bytes".to_owned()))?;
    let mut bytes = vec![0; array.length() as usize];
    array.copy_to(&mut bytes);
    Ok(bytes)
}

async fn http_error(response: web_sys::Response) -> SearchFailure {
    let status = response.status();
    let message = response_text(&response).await;
    let message = shorten(&message);
    if status == 400 {
        SearchFailure::BadRequest(message)
    } else if message.is_empty() {
        SearchFailure::Server(status.to_string())
    } else {
        SearchFailure::Server(format!("{status} {message}"))
    }
}

async fn response_text(response: &web_sys::Response) -> String {
    let Ok(promise) = response.text() else {
        return String::new();
    };
    wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .ok()
        .and_then(|value| value.as_string())
        .unwrap_or_default()
}

fn shorten(text: &str) -> String {
    const MAX_CHARS: usize = 500;
    let text = text.trim();
    if text.chars().count() <= MAX_CHARS {
        return text.to_owned();
    }
    let end = text
        .char_indices()
        .nth(MAX_CHARS)
        .map(|(index, _)| index)
        .unwrap_or(text.len());
    format!("{}…", &text[..end])
}
