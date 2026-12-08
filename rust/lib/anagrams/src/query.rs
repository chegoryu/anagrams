//! Search queries as users write them, and their URL query string format.

use crate::alphabet::{Letter, LetterCounts, Symbol, word_to_string};
use crate::search::SearchParams;
use std::fmt;
use std::ops::RangeInclusive;

/// URL query string parameter names.
pub mod param {
    pub const TEXT: &str = "q";
    pub const MIN_WORDS: &str = "wmin";
    pub const MAX_WORDS: &str = "wmax";
    pub const ALLOW_REPEATS: &str = "dups";
    pub const ALLOW_INCOMPLETE: &str = "inc";
    pub const SEED: &str = "r";
    pub const MIN_WORD_LEN: &str = "lmin";
    pub const MAX_WORD_LEN: &str = "lmax";
    pub const WITH: &str = "with";

    /// All parameters, in the order they are written in.
    pub const ALL: [&str; 9] = [
        TEXT,
        MIN_WORDS,
        MAX_WORDS,
        ALLOW_REPEATS,
        ALLOW_INCOMPLETE,
        SEED,
        MIN_WORD_LEN,
        MAX_WORD_LEN,
        WITH,
    ];
}

/// Maximum length of [`Query::text`] and [`Query::with`], in characters.
pub const MAX_TEXT_CHARS: usize = 200;

/// Allowed number of words in a match, not counting the words of [`Query::with`].
pub const WORDS_LIMIT: RangeInclusive<usize> = 1..=10;

/// Allowed length of words in a match.
pub const WORD_LEN_LIMIT: RangeInclusive<usize> = 1..=99;

/// A search as the user describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Text whose letters the matches are made of.
    pub text: String,
    /// Words every match includes: their letters are taken out of `text`.
    pub with: String,
    /// Minimum number of words, counting the words of `with`; 1 (not counting them) if unset.
    pub min_words: Option<u32>,
    /// Maximum number of words, counting the words of `with`; 10 (not counting them) if unset.
    pub max_words: Option<u32>,
    pub min_word_len: Option<u32>,
    pub max_word_len: Option<u32>,
    pub allow_repeats: bool,
    pub allow_incomplete: bool,
    pub seed: Option<u32>,
}

/// A validated query, ready to search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedQuery {
    pub params: SearchParams,
    /// Words of [`Query::with`], normalized and separated by spaces.
    pub with: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryError {
    UnknownParameter(String),
    DuplicateParameter(&'static str),
    InvalidNumber {
        param: &'static str,
        value: String,
    },
    UnexpectedValue {
        param: &'static str,
        value: String,
    },
    InvalidCharacter {
        param: &'static str,
        character: char,
    },
    TooLong {
        param: &'static str,
    },
    /// Letters of [`Query::with`] that [`Query::text`] does not have.
    MissingLetters(String),
    InvalidWordCount,
    InvalidWordLength,
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QueryError::UnknownParameter(param) => write!(f, "unknown parameter '{param}'"),
            QueryError::DuplicateParameter(param) => {
                write!(f, "parameter '{param}' is given more than once")
            }
            QueryError::InvalidNumber { param, value } => {
                write!(f, "parameter '{param}' must be a number, got '{value}'")
            }
            QueryError::UnexpectedValue { param, value } => {
                write!(f, "parameter '{param}' takes no value, got '{value}'")
            }
            QueryError::InvalidCharacter { param, character } => write!(
                f,
                "parameter '{param}' has character '{character}' that is not a Russian letter"
            ),
            QueryError::TooLong { param } => write!(
                f,
                "parameter '{param}' is longer than {MAX_TEXT_CHARS} characters"
            ),
            QueryError::MissingLetters(letters) => write!(
                f,
                "letters '{letters}' of '{}' are missing in '{}'",
                param::WITH,
                param::TEXT
            ),
            QueryError::InvalidWordCount => write!(
                f,
                "number of words must be within {}..={}, not counting the words of '{}'",
                WORDS_LIMIT.start(),
                WORDS_LIMIT.end(),
                param::WITH
            ),
            QueryError::InvalidWordLength => write!(
                f,
                "word length must be within {}..={}",
                WORD_LEN_LIMIT.start(),
                WORD_LEN_LIMIT.end()
            ),
        }
    }
}

impl std::error::Error for QueryError {}

impl Query {
    /// Parses a URL query string such as `q=...&wmin=2&dups`, with or without the leading `?`.
    ///
    /// Empty numbers mean unset; flags may have an empty value or `on` (as HTML forms send).
    pub fn from_url_query(query: &str) -> Result<Query, QueryError> {
        let query = query.strip_prefix('?').unwrap_or(query);
        let mut result = Query::default();
        let mut seen = Vec::new();
        for (key, value) in form_urlencoded::parse(query.as_bytes()) {
            let name = *param::ALL
                .iter()
                .find(|name| **name == key)
                .ok_or_else(|| QueryError::UnknownParameter(key.clone().into_owned()))?;
            if seen.contains(&name) {
                return Err(QueryError::DuplicateParameter(name));
            }
            seen.push(name);

            match name {
                param::TEXT => result.text = value.into_owned(),
                param::WITH => result.with = value.into_owned(),
                param::MIN_WORDS => result.min_words = parse_number(name, &value)?,
                param::MAX_WORDS => result.max_words = parse_number(name, &value)?,
                param::MIN_WORD_LEN => result.min_word_len = parse_number(name, &value)?,
                param::MAX_WORD_LEN => result.max_word_len = parse_number(name, &value)?,
                param::SEED => result.seed = parse_number(name, &value)?,
                param::ALLOW_REPEATS => result.allow_repeats = parse_flag(name, &value)?,
                param::ALLOW_INCOMPLETE => result.allow_incomplete = parse_flag(name, &value)?,
                _ => unreachable!("parameter '{name}' is not handled"),
            }
        }
        Ok(result)
    }

    /// Formats the query as a URL query string (without the leading `?`), omitting unset
    /// parameters.
    pub fn to_url_query(&self) -> String {
        let mut serializer = form_urlencoded::Serializer::new(String::new());
        if !self.text.is_empty() {
            serializer.append_pair(param::TEXT, &self.text);
        }
        append_number_pair(&mut serializer, param::MIN_WORDS, self.min_words);
        append_number_pair(&mut serializer, param::MAX_WORDS, self.max_words);
        if self.allow_repeats {
            serializer.append_key_only(param::ALLOW_REPEATS);
        }
        if self.allow_incomplete {
            serializer.append_key_only(param::ALLOW_INCOMPLETE);
        }
        append_number_pair(&mut serializer, param::SEED, self.seed);
        append_number_pair(&mut serializer, param::MIN_WORD_LEN, self.min_word_len);
        append_number_pair(&mut serializer, param::MAX_WORD_LEN, self.max_word_len);
        if !self.with.is_empty() {
            serializer.append_pair(param::WITH, &self.with);
        }
        serializer.finish()
    }

    /// Validates the query and turns it into search parameters.
    pub fn prepare(&self) -> Result<PreparedQuery, QueryError> {
        let text = parse_words(param::TEXT, &self.text)?;
        let with = parse_words(param::WITH, &self.with)?;

        let letters = LetterCounts::of(text.iter().flatten().copied())
            .checked_sub(&LetterCounts::of(with.iter().flatten().copied()))
            .map_err(|missing| QueryError::MissingLetters(missing.to_string()))?;

        let with_words = with.len() as i64;
        let min_words = self.min_words.map_or(*WORDS_LIMIT.start() as i64, |count| {
            i64::from(count) - with_words
        });
        let max_words = self.max_words.map_or(*WORDS_LIMIT.end() as i64, |count| {
            i64::from(count) - with_words
        });
        let words =
            to_range(min_words, max_words, &WORDS_LIMIT).ok_or(QueryError::InvalidWordCount)?;

        let min_word_len = self
            .min_word_len
            .map_or(*WORD_LEN_LIMIT.start() as i64, i64::from);
        let max_word_len = self
            .max_word_len
            .map_or(*WORD_LEN_LIMIT.end() as i64, i64::from);
        let word_len = to_range(min_word_len, max_word_len, &WORD_LEN_LIMIT)
            .ok_or(QueryError::InvalidWordLength)?;

        Ok(PreparedQuery {
            params: SearchParams {
                letters,
                words,
                word_len,
                allow_repeats: self.allow_repeats,
                allow_incomplete: self.allow_incomplete,
                seed: self.seed.unwrap_or(0),
            },
            with: with
                .iter()
                .map(|word| word_to_string(word))
                .collect::<Vec<_>>()
                .join(" "),
        })
    }
}

impl PreparedQuery {
    /// Formats a match: its words separated by spaces, after the `with` words in brackets.
    pub fn format_match(&self, words: &[Vec<Letter>]) -> String {
        let mut line = String::new();
        if !self.with.is_empty() {
            line.push('[');
            line.push_str(&self.with);
            line.push_str("] ");
        }
        for (index, word) in words.iter().enumerate() {
            if index > 0 {
                line.push(' ');
            }
            line.extend(word.iter().map(|letter| letter.to_char()));
        }
        line
    }
}

fn append_number_pair(
    serializer: &mut form_urlencoded::Serializer<String>,
    name: &str,
    value: Option<u32>,
) {
    if let Some(value) = value {
        serializer.append_pair(name, &value.to_string());
    }
}

fn parse_number(param: &'static str, value: &str) -> Result<Option<u32>, QueryError> {
    if value.is_empty() {
        return Ok(None);
    }
    let invalid = || QueryError::InvalidNumber {
        param,
        value: value.to_owned(),
    };
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid());
    }
    value.parse().map(Some).map_err(|_| invalid())
}

fn parse_flag(param: &'static str, value: &str) -> Result<bool, QueryError> {
    match value {
        "" | "on" => Ok(true),
        _ => Err(QueryError::UnexpectedValue {
            param,
            value: value.to_owned(),
        }),
    }
}

fn parse_words(param: &'static str, text: &str) -> Result<Vec<Vec<Letter>>, QueryError> {
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(QueryError::TooLong { param });
    }
    let mut words = Vec::new();
    let mut word = Vec::new();
    for character in text.chars() {
        match Symbol::classify(character) {
            Symbol::Letter(letter) => word.push(letter),
            Symbol::Separator => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            Symbol::Invalid => return Err(QueryError::InvalidCharacter { param, character }),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    Ok(words)
}

fn to_range(min: i64, max: i64, limit: &RangeInclusive<usize>) -> Option<RangeInclusive<usize>> {
    let (min, max) = (usize::try_from(min).ok()?, usize::try_from(max).ok()?);
    (limit.contains(&min) && limit.contains(&max) && min <= max).then_some(min..=max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(text: &str) -> LetterCounts {
        LetterCounts::of(text.chars().map(|c| match Symbol::classify(c) {
            Symbol::Letter(letter) => letter,
            other => panic!("{c:?} is not a letter but {other:?}"),
        }))
    }

    fn query(text: &str) -> Query {
        Query {
            text: text.to_owned(),
            ..Query::default()
        }
    }

    #[test]
    fn test_from_url_query() {
        assert_eq!(Query::from_url_query(""), Ok(Query::default()));
        assert_eq!(Query::from_url_query("?"), Ok(Query::default()));
        assert_eq!(
            Query::from_url_query("q=%D0%BA%D0%BE%D1%82"),
            Ok(query("кот"))
        );
        assert_eq!(
            Query::from_url_query(
                "?q=Александр+Пушкин&wmin=2&wmax=3&dups&inc=on&r=42&lmin=4&lmax=7&with=кот%20ток"
            ),
            Ok(Query {
                text: "Александр Пушкин".to_owned(),
                with: "кот ток".to_owned(),
                min_words: Some(2),
                max_words: Some(3),
                min_word_len: Some(4),
                max_word_len: Some(7),
                allow_repeats: true,
                allow_incomplete: true,
                seed: Some(42),
            })
        );
        // HTML forms send every field, empty ones included.
        assert_eq!(
            Query::from_url_query("q=кот&wmin=&wmax=&r=&lmin=&lmax=&with="),
            Ok(query("кот"))
        );
    }

    #[test]
    fn test_from_url_query_errors() {
        for (url_query, error) in [
            ("x=1", QueryError::UnknownParameter("x".to_owned())),
            ("q=кот&Q=кот", QueryError::UnknownParameter("Q".to_owned())),
            ("q=кот&q=ток", QueryError::DuplicateParameter(param::TEXT)),
            (
                "dups&dups",
                QueryError::DuplicateParameter(param::ALLOW_REPEATS),
            ),
            (
                "wmin=два",
                QueryError::InvalidNumber {
                    param: param::MIN_WORDS,
                    value: "два".to_owned(),
                },
            ),
            (
                "r=-1",
                QueryError::InvalidNumber {
                    param: param::SEED,
                    value: "-1".to_owned(),
                },
            ),
            (
                "lmax=%2B5",
                QueryError::InvalidNumber {
                    param: param::MAX_WORD_LEN,
                    value: "+5".to_owned(),
                },
            ),
            (
                "r=99999999999",
                QueryError::InvalidNumber {
                    param: param::SEED,
                    value: "99999999999".to_owned(),
                },
            ),
            (
                "inc=1",
                QueryError::UnexpectedValue {
                    param: param::ALLOW_INCOMPLETE,
                    value: "1".to_owned(),
                },
            ),
        ] {
            assert_eq!(Query::from_url_query(url_query), Err(error), "{url_query}");
        }
    }

    #[test]
    fn test_to_url_query() {
        assert_eq!(Query::default().to_url_query(), "");
        assert_eq!(query("кот").to_url_query(), "q=%D0%BA%D0%BE%D1%82");

        let full = Query {
            text: "Пушкин & Co".to_owned(),
            with: "кот ток".to_owned(),
            min_words: Some(2),
            max_words: Some(3),
            min_word_len: Some(4),
            max_word_len: Some(7),
            allow_repeats: true,
            allow_incomplete: true,
            seed: Some(0),
        };
        let url_query = full.to_url_query();
        let names: Vec<_> = url_query
            .split('&')
            .map(|pair| pair.split('=').next().unwrap())
            .collect();
        assert_eq!(names, param::ALL);
        assert_eq!(Query::from_url_query(&url_query), Ok(full));
    }

    #[test]
    fn test_prepare() {
        let prepared = query("Кот, ёж!").prepare().unwrap();
        assert_eq!(
            prepared,
            PreparedQuery {
                params: SearchParams {
                    letters: letters("котеж"),
                    words: WORDS_LIMIT,
                    word_len: WORD_LEN_LIMIT,
                    allow_repeats: false,
                    allow_incomplete: false,
                    seed: 0,
                },
                with: String::new(),
            }
        );

        let prepared = Query {
            text: "Александр Пушкин".to_owned(),
            with: " Пушкин,\tсад ".to_owned(),
            min_words: Some(3),
            max_words: Some(4),
            min_word_len: Some(2),
            max_word_len: Some(5),
            allow_repeats: true,
            allow_incomplete: true,
            seed: Some(7),
        }
        .prepare()
        .unwrap();
        assert_eq!(
            prepared,
            PreparedQuery {
                params: SearchParams {
                    letters: letters("алекнр"),
                    words: 1..=2,
                    word_len: 2..=5,
                    allow_repeats: true,
                    allow_incomplete: true,
                    seed: 7,
                },
                with: "пушкин сад".to_owned(),
            }
        );
    }

    #[test]
    fn test_prepare_word_count() {
        let with = |with: &str, min_words, max_words| Query {
            text: "кот ток кит".to_owned(),
            with: with.to_owned(),
            min_words,
            max_words,
            ..Query::default()
        };
        let words = |query: Query| query.prepare().map(|prepared| prepared.params.words);

        assert_eq!(words(with("", None, None)), Ok(1..=10));
        assert_eq!(words(with("", Some(2), None)), Ok(2..=10));
        assert_eq!(words(with("", None, Some(2))), Ok(1..=2));
        assert_eq!(words(with("", Some(3), Some(3))), Ok(3..=3));
        // Unset limits do not count the words of `with`, set ones do.
        assert_eq!(words(with("кот", None, None)), Ok(1..=10));
        assert_eq!(words(with("кот ток", Some(3), Some(12))), Ok(1..=10));

        for (with_words, min_words, max_words) in [
            ("", Some(0), None),
            ("", None, Some(0)),
            ("", None, Some(11)),
            ("", Some(3), Some(2)),
            ("кот", Some(1), None),
            ("кот", None, Some(1)),
            ("кот", Some(3), Some(2)),
        ] {
            assert_eq!(
                words(with(with_words, min_words, max_words)),
                Err(QueryError::InvalidWordCount),
                "{with_words:?} {min_words:?} {max_words:?}"
            );
        }
    }

    #[test]
    fn test_prepare_word_len() {
        let word_len = |min_word_len, max_word_len| {
            Query {
                min_word_len,
                max_word_len,
                ..query("кот")
            }
            .prepare()
            .map(|prepared| prepared.params.word_len)
        };

        assert_eq!(word_len(None, None), Ok(1..=99));
        assert_eq!(word_len(Some(3), Some(3)), Ok(3..=3));
        assert_eq!(word_len(Some(99), None), Ok(99..=99));
        for (min_word_len, max_word_len) in [
            (Some(0), None),
            (None, Some(100)),
            (Some(5), Some(4)),
            (Some(100), None),
        ] {
            assert_eq!(
                word_len(min_word_len, max_word_len),
                Err(QueryError::InvalidWordLength),
                "{min_word_len:?} {max_word_len:?}"
            );
        }
    }

    #[test]
    fn test_prepare_errors() {
        assert_eq!(
            query("кот2").prepare(),
            Err(QueryError::InvalidCharacter {
                param: param::TEXT,
                character: '2'
            })
        );
        assert_eq!(
            Query {
                with: "cat".to_owned(),
                ..query("кот")
            }
            .prepare(),
            Err(QueryError::InvalidCharacter {
                param: param::WITH,
                character: 'c'
            })
        );
        assert_eq!(
            Query {
                with: "котик кит".to_owned(),
                ..query("кот")
            }
            .prepare(),
            Err(QueryError::MissingLetters("ииккт".to_owned()))
        );
        assert!(query(&"а".repeat(MAX_TEXT_CHARS)).prepare().is_ok());
        assert_eq!(
            query(&"а".repeat(MAX_TEXT_CHARS + 1)).prepare(),
            Err(QueryError::TooLong { param: param::TEXT })
        );
    }

    #[test]
    fn test_format_match() {
        let word = |text: &str| -> Vec<Letter> {
            text.chars()
                .map(|c| match Symbol::classify(c) {
                    Symbol::Letter(letter) => letter,
                    other => panic!("{c:?} is not a letter but {other:?}"),
                })
                .collect()
        };
        let words = [word("кот"), word("ток")];

        let prepared = query("коткот").prepare().unwrap();
        assert_eq!(prepared.format_match(&words), "кот ток");

        let prepared = Query {
            with: "Кит,  СОК".to_owned(),
            ..query("коткоткитсок")
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.format_match(&words), "[кит сок] кот ток");
    }
}
