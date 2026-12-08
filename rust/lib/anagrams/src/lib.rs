//! Anagram search for Russian text.
//!
//! A [`Dictionary`] is a trie of known words. [`search`] enumerates every combination of
//! dictionary words that is made of the given letters, and [`Query`] is the user-facing
//! description of a search that the web UI and the server exchange as a URL query string.

pub mod alphabet;
pub mod dictionary;
pub mod query;
pub mod search;

pub use alphabet::{ALPHABET_SIZE, Letter, LetterCounts, Symbol};
pub use dictionary::{Dictionary, DictionaryError};
pub use query::{PreparedQuery, Query, QueryError};
pub use search::{SearchOutcome, SearchParams, search};
