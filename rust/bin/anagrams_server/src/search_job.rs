//! Runs one search on a blocking thread and writes newline-delimited events to a channel.

use anagrams::{PreparedQuery, SearchOutcome, search};
use anagrams_app::api::{FinishReason, SearchEvent};
use std::ops::ControlFlow;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const BATCH_LEN: usize = 32;
const BATCH_WAIT: Duration = Duration::from_millis(20);

pub struct Report {
    pub found: usize,
    pub reason: &'static str,
}

pub fn run(
    dictionary: &anagrams::Dictionary,
    prepared: &PreparedQuery,
    timeout: Duration,
    max_matches: usize,
    tx: &mpsc::Sender<String>,
) -> Report {
    let deadline = Instant::now().checked_add(timeout);
    let mut found = 0usize;
    let mut batch = Vec::new();
    let mut last_flush = Instant::now();
    let mut hit_limit = false;
    let mut cancelled = false;

    let outcome = search(dictionary, &prepared.params, deadline, |words| {
        batch.push(prepared.format_match(words));
        found += 1;
        let flush = found == 1
            || batch.len() >= BATCH_LEN
            || found >= max_matches
            || last_flush.elapsed() >= BATCH_WAIT;
        if flush {
            if !send_matches(tx, &mut batch) {
                cancelled = true;
                return ControlFlow::Break(());
            }
            last_flush = Instant::now();
        }
        if found >= max_matches {
            hit_limit = true;
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    });

    if cancelled || (!batch.is_empty() && !send_matches(tx, &mut batch)) {
        return Report {
            found,
            reason: "cancelled",
        };
    }

    let (reason, finish) = match outcome {
        SearchOutcome::Exhausted => ("exhausted", FinishReason::Exhausted),
        SearchOutcome::TimedOut => ("timed_out", FinishReason::TimedOut),
        SearchOutcome::Stopped if hit_limit => ("limit_reached", FinishReason::LimitReached),
        SearchOutcome::Stopped => {
            return Report {
                found,
                reason: "cancelled",
            };
        }
    };
    let event = SearchEvent::Finished {
        found,
        reason: finish,
    };
    if send_event(tx, &event).is_err() {
        return Report {
            found,
            reason: "cancelled",
        };
    }
    Report { found, reason }
}

fn send_matches(tx: &mpsc::Sender<String>, batch: &mut Vec<String>) -> bool {
    if batch.is_empty() {
        return true;
    }
    let matches = std::mem::take(batch);
    send_event(tx, &SearchEvent::Matches { matches }).is_ok()
}

fn send_event(
    tx: &mpsc::Sender<String>,
    event: &SearchEvent,
) -> Result<(), mpsc::error::SendError<String>> {
    let line = serde_json::to_string(event).expect("search event serializes");
    tx.blocking_send(format!("{line}\n"))
}
