//! Values of the search form fields.

use anagrams::query::param;

/// The search form's fields as the user typed them; [`anagrams::Query`] validates them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormState {
    pub text: String,
    pub min_words: String,
    pub max_words: String,
    pub allow_repeats: bool,
    pub allow_incomplete: bool,
    pub seed: String,
    pub min_word_len: String,
    pub max_word_len: String,
    pub with: String,
}

impl FormState {
    /// Reads the fields from a URL query string, ignoring parameters it does not know.
    pub fn from_url_query(query: &str) -> FormState {
        let query = query.strip_prefix('?').unwrap_or(query);
        let mut form = FormState::default();
        for (key, value) in form_urlencoded::parse(query.as_bytes()) {
            let value = value.into_owned();
            match key.as_ref() {
                param::TEXT => form.text = value,
                param::MIN_WORDS => form.min_words = value,
                param::MAX_WORDS => form.max_words = value,
                param::ALLOW_REPEATS => form.allow_repeats = true,
                param::ALLOW_INCOMPLETE => form.allow_incomplete = true,
                param::SEED => form.seed = value,
                param::MIN_WORD_LEN => form.min_word_len = value,
                param::MAX_WORD_LEN => form.max_word_len = value,
                param::WITH => form.with = value,
                _ => {}
            }
        }
        form
    }

    /// Writes the filled fields as a URL query string (without the leading `?`).
    pub fn to_url_query(&self) -> String {
        let mut serializer = form_urlencoded::Serializer::new(String::new());
        for (name, value) in [
            (param::TEXT, &self.text),
            (param::MIN_WORDS, &self.min_words),
            (param::MAX_WORDS, &self.max_words),
        ] {
            if !value.is_empty() {
                serializer.append_pair(name, value);
            }
        }
        if self.allow_repeats {
            serializer.append_key_only(param::ALLOW_REPEATS);
        }
        if self.allow_incomplete {
            serializer.append_key_only(param::ALLOW_INCOMPLETE);
        }
        for (name, value) in [
            (param::SEED, &self.seed),
            (param::MIN_WORD_LEN, &self.min_word_len),
            (param::MAX_WORD_LEN, &self.max_word_len),
            (param::WITH, &self.with),
        ] {
            if !value.is_empty() {
                serializer.append_pair(name, value);
            }
        }
        serializer.finish()
    }

    /// Whether any of the fields of the "more options" row is filled.
    pub fn has_more_options(&self) -> bool {
        self.allow_repeats
            || self.allow_incomplete
            || !self.seed.is_empty()
            || !self.min_word_len.is_empty()
            || !self.max_word_len.is_empty()
            || !self.with.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anagrams::Query;

    fn full_form() -> FormState {
        FormState {
            text: "Александр Пушкин".to_owned(),
            min_words: "2".to_owned(),
            max_words: "3".to_owned(),
            allow_repeats: true,
            allow_incomplete: true,
            seed: "42".to_owned(),
            min_word_len: "4".to_owned(),
            max_word_len: "7".to_owned(),
            with: "сад".to_owned(),
        }
    }

    #[test]
    fn test_url_query_round_trip() {
        for form in [FormState::default(), full_form()] {
            assert_eq!(FormState::from_url_query(&form.to_url_query()), form);
        }
        assert_eq!(FormState::default().to_url_query(), "");
    }

    #[test]
    fn test_from_url_query() {
        assert_eq!(
            FormState::from_url_query("?q=кот&wmin=два&unknown=1&inc=on"),
            FormState {
                text: "кот".to_owned(),
                min_words: "два".to_owned(),
                allow_incomplete: true,
                ..FormState::default()
            }
        );
    }

    #[test]
    fn test_url_query_matches_query() {
        // The form writes the query string format that `Query` reads.
        assert_eq!(
            Query::from_url_query(&full_form().to_url_query()),
            Ok(Query {
                text: "Александр Пушкин".to_owned(),
                with: "сад".to_owned(),
                min_words: Some(2),
                max_words: Some(3),
                min_word_len: Some(4),
                max_word_len: Some(7),
                allow_repeats: true,
                allow_incomplete: true,
                seed: Some(42),
            })
        );
        let query = Query::from_url_query(&full_form().to_url_query()).unwrap();
        assert_eq!(query.to_url_query(), full_form().to_url_query());
    }

    #[test]
    fn test_has_more_options() {
        assert!(!FormState::default().has_more_options());
        assert!(
            !FormState {
                text: "кот".to_owned(),
                min_words: "1".to_owned(),
                max_words: "2".to_owned(),
                ..FormState::default()
            }
            .has_more_options()
        );
        assert!(full_form().has_more_options());
        assert!(
            FormState {
                with: "кот".to_owned(),
                ..FormState::default()
            }
            .has_more_options()
        );
    }
}
