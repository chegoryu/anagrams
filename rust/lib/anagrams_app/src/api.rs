//! The search API: `GET /api/search?<query>` (see [`anagrams::Query`] for the query format).
//!
//! An invalid query gets `400 Bad Request` with the error as plain text. Otherwise the
//! response streams [`SearchEvent`]s as newline-delimited JSON while the search runs.

use anagrams::Query;
use serde::{Deserialize, Serialize};

pub const SEARCH_PATH: &str = "/api/search";

pub const SEARCH_CONTENT_TYPE: &str = "application/x-ndjson; charset=utf-8";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SearchEvent {
    /// Matches found since the previous event, formatted for display.
    Matches { matches: Vec<String> },
    /// The search is over; this is the last event.
    Finished { found: usize, reason: FinishReason },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    /// Every combination was checked.
    Exhausted,
    /// The search ran out of time.
    TimedOut,
    /// The search found as many matches as the server returns.
    LimitReached,
}

pub fn search_url(query: &Query) -> String {
    format!("{SEARCH_PATH}?{}", query.to_url_query())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_search_event_json() {
        for (event, json) in [
            (
                SearchEvent::Matches {
                    matches: vec!["кот".to_owned(), "кот ток".to_owned()],
                },
                r#"{"type":"matches","matches":["кот","кот ток"]}"#,
            ),
            (
                SearchEvent::Finished {
                    found: 2,
                    reason: FinishReason::Exhausted,
                },
                r#"{"type":"finished","found":2,"reason":"exhausted"}"#,
            ),
            (
                SearchEvent::Finished {
                    found: 0,
                    reason: FinishReason::TimedOut,
                },
                r#"{"type":"finished","found":0,"reason":"timed_out"}"#,
            ),
            (
                SearchEvent::Finished {
                    found: 2000,
                    reason: FinishReason::LimitReached,
                },
                r#"{"type":"finished","found":2000,"reason":"limit_reached"}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&event).unwrap(), json);
            assert_eq!(serde_json::from_str::<SearchEvent>(json).unwrap(), event);
        }
    }

    #[test]
    fn test_search_url() {
        assert_eq!(search_url(&Query::default()), "/api/search?");
        let query = Query {
            text: "кот".to_owned(),
            allow_repeats: true,
            ..Query::default()
        };
        assert_eq!(search_url(&query), "/api/search?q=%D0%BA%D0%BE%D1%82&dups");
    }
}
