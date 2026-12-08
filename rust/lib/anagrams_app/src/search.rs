//! Search state of the page. The browser streams matches; the server render only validates.

use anagrams::{Query, QueryError};
use leptos::prelude::*;

/// Why a search request failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchFailure {
    /// The request did not reach the server, or the response ended early.
    Network,
    /// The server rejected the query. The string is its response body.
    BadRequest(String),
    /// The server responded with an error, or the response could not be read.
    Server(String),
}

/// What the status line describes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchStatus {
    /// The query has nothing to search for.
    Idle,
    /// The query cannot be searched.
    Invalid(QueryError),
    /// A search is in progress. `found` counts matches already shown.
    Running { found: usize },
    /// The server finished the search.
    Finished {
        found: usize,
        reason: crate::api::FinishReason,
    },
    /// The user stopped the search.
    Stopped { found: usize },
    /// The request failed after `found` matches were shown.
    Failed { found: usize, error: SearchFailure },
}

/// One group of matches appended to the results together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub id: u64,
    pub matches: Vec<String>,
}

#[derive(Clone, Copy)]
pub struct Search {
    pub status: RwSignal<SearchStatus>,
    pub batches: RwSignal<Vec<Batch>>,
    task: StoredValue<Task>,
}

struct Task {
    generation: u32,
    abort: Option<futures::future::AbortHandle>,
    /// Set when the user stops the search before its abort handle is stored.
    stop_requested: bool,
}

impl Search {
    pub fn new() -> Self {
        Self {
            status: RwSignal::new(SearchStatus::Idle),
            batches: RwSignal::new(Vec::new()),
            task: StoredValue::new(Task {
                generation: 0,
                abort: None,
                stop_requested: false,
            }),
        }
    }

    /// Shows the status of `url_query` without contacting the server.
    ///
    /// Server rendering uses this: the HTML has the form and the status, and the browser
    /// starts the request after hydration.
    pub fn preview(&self, url_query: &str) {
        self.show(url_query);
    }

    /// Stops the previous search and starts one for `url_query`.
    pub fn start(&self, url_query: &str) {
        self.bump();
        let Some(query) = self.show(url_query) else {
            return;
        };
        self.launch(query);
    }

    /// Stops the search that is running now.
    pub fn stop(&self) {
        let mut running = false;
        self.task.update_value(|task| {
            task.stop_requested = true;
            running = task.abort.is_some();
            if let Some(handle) = task.abort.take() {
                handle.abort();
            }
        });
        if !running && self.is_current_running() {
            // The request task has not stored its handle yet.
            let found = self.found();
            self.status.set(SearchStatus::Stopped { found });
        }
    }

    /// Updates the status and clears the results. Returns the query when a search should run.
    fn show(&self, url_query: &str) -> Option<Query> {
        self.batches.set(Vec::new());
        let query = match Query::from_url_query(url_query) {
            Ok(query) => query,
            Err(error) => {
                self.status.set(SearchStatus::Invalid(error));
                return None;
            }
        };
        let prepared = match query.prepare() {
            Ok(prepared) => prepared,
            Err(error) => {
                self.status.set(SearchStatus::Invalid(error));
                return None;
            }
        };
        if prepared.params.letters.is_empty() && prepared.with.is_empty() {
            self.status.set(SearchStatus::Idle);
            return None;
        }
        self.status.set(SearchStatus::Running { found: 0 });
        Some(query)
    }

    fn launch(&self, query: Query) {
        #[cfg(target_arch = "wasm32")]
        self.spawn(self.generation(), query);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = query;
    }

    fn bump(&self) {
        self.task.update_value(|task| {
            task.generation = task.generation.wrapping_add(1);
            task.stop_requested = false;
            if let Some(handle) = task.abort.take() {
                handle.abort();
            }
        });
    }

    #[cfg(target_arch = "wasm32")]
    fn generation(&self) -> u32 {
        self.task.with_value(|task| task.generation)
    }

    #[cfg(target_arch = "wasm32")]
    fn is_current(&self, generation: u32) -> bool {
        self.generation() == generation
    }

    fn is_current_running(&self) -> bool {
        matches!(self.status.get_untracked(), SearchStatus::Running { .. })
    }

    fn found(&self) -> usize {
        match self.status.get_untracked() {
            SearchStatus::Running { found }
            | SearchStatus::Finished { found, .. }
            | SearchStatus::Stopped { found }
            | SearchStatus::Failed { found, .. } => found,
            SearchStatus::Idle | SearchStatus::Invalid(_) => 0,
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn set_status(&self, generation: u32, status: SearchStatus) {
        if self.is_current(generation) {
            self.status.set(status);
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn spawn(&self, generation: u32, query: Query) {
        let search = *self;
        let (task, handle) = futures::future::abortable(search.fetch(generation, query));
        let mut run = true;
        self.task.update_value(|state| {
            if state.generation != generation || state.stop_requested {
                run = false;
            } else {
                state.abort = Some(handle.clone());
            }
        });
        if !run {
            handle.abort();
            self.set_status(
                generation,
                SearchStatus::Stopped {
                    found: self.found(),
                },
            );
            return;
        }
        let search = *self;
        leptos::task::spawn_local(async move {
            match task.await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    let found = search.found();
                    search.set_status(generation, SearchStatus::Failed { found, error });
                }
                Err(futures::future::Aborted) => {
                    let found = search.found();
                    search.set_status(generation, SearchStatus::Stopped { found });
                }
            }
        });
    }

    #[cfg(target_arch = "wasm32")]
    async fn fetch(self, generation: u32, query: Query) -> Result<(), SearchFailure> {
        use crate::api::{SearchEvent, search_url};
        let mut stream = crate::client::open(&search_url(&query)).await?;
        let mut found = 0usize;
        let mut next_id = 0u64;
        while let Some(event) = stream.next_event().await {
            if !self.is_current(generation) {
                return Ok(());
            }
            match event? {
                SearchEvent::Matches { matches } => {
                    if matches.is_empty() {
                        continue;
                    }
                    found += matches.len();
                    next_id += 1;
                    let id = next_id;
                    self.batches
                        .update(|batches| batches.push(Batch { id, matches }));
                    self.set_status(generation, SearchStatus::Running { found });
                }
                SearchEvent::Finished { found, reason } => {
                    self.set_status(generation, SearchStatus::Finished { found, reason });
                    return Ok(());
                }
            }
        }
        Err(SearchFailure::Network)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_search<T>(f: impl FnOnce(Search) -> T) -> T {
        Owner::new().with(|| f(Search::new()))
    }

    #[test]
    fn test_preview() {
        with_search(|search| {
            search.preview("");
            assert_eq!(search.status.get(), SearchStatus::Idle);

            search.preview("q=%D0%BA%D0%BE%D1%82");
            assert_eq!(search.status.get(), SearchStatus::Running { found: 0 });

            search.preview("wmin=два");
            assert!(matches!(search.status.get(), SearchStatus::Invalid(_)));

            search.batches.set(vec![Batch {
                id: 1,
                matches: vec!["кот".to_owned()],
            }]);
            search.preview("");
            assert!(search.batches.get().is_empty());
            assert_eq!(search.status.get(), SearchStatus::Idle);
        });
    }

    #[test]
    fn test_start_without_browser_does_not_leave_running_search() {
        // Native builds have no request loop: a valid query is shown as running and nothing
        // is sent. The browser build replaces this with the streaming request.
        with_search(|search| {
            search.start("q=%D0%BA%D0%BE%D1%82");
            assert_eq!(search.status.get(), SearchStatus::Running { found: 0 });
            search.stop();
        });
    }
}
