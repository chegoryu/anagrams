//! Russian texts of the search page.

use crate::api::FinishReason;
use crate::form::FormState;
use crate::search::{SearchFailure, SearchStatus};
use anagrams::query::{self, QueryError};

/// The page title: `Anagrams on web`, or `Anagrams on web (<summary>)` when the query has fields.
pub fn title(url_query: &str) -> String {
    let summary = summary(&FormState::from_url_query(url_query));
    if summary.is_empty() {
        "Anagrams on web".to_owned()
    } else {
        format!("Anagrams on web ({summary})")
    }
}

/// Explains a [`QueryError`] with the form's field names.
pub fn query_error(error: &QueryError) -> String {
    match error {
        QueryError::UnknownParameter(param) => format!("неизвестный параметр «{param}»"),
        QueryError::DuplicateParameter(param) => {
            format!("параметр «{}» указан несколько раз", param_label(param))
        }
        QueryError::InvalidNumber { param, value } => {
            format!(
                "поле «{}» должно быть числом, получено «{value}»",
                param_label(param)
            )
        }
        QueryError::UnexpectedValue { param, value } => {
            format!(
                "поле «{}» не принимает значение, получено «{value}»",
                param_label(param)
            )
        }
        QueryError::InvalidCharacter { param, character } => format!(
            "в поле «{}» символ «{character}» не является русской буквой",
            param_label(param)
        ),
        QueryError::TooLong { param } => format!(
            "поле «{}» длиннее {} символов",
            param_label(param),
            query::MAX_TEXT_CHARS
        ),
        QueryError::MissingLetters(letters) => {
            format!("для «со словами» в запросе не хватает букв «{letters}»")
        }
        QueryError::InvalidWordCount => format!(
            "число слов должно быть от {} до {}, не считая слов из «со словами»",
            query::WORDS_LIMIT.start(),
            query::WORDS_LIMIT.end()
        ),
        QueryError::InvalidWordLength => format!(
            "длина слов должна быть от {} до {}",
            query::WORD_LEN_LIMIT.start(),
            query::WORD_LEN_LIMIT.end()
        ),
    }
}

/// The status line under the results.
pub fn status(status: &SearchStatus) -> String {
    match status {
        SearchStatus::Idle => String::new(),
        SearchStatus::Invalid(error) => format!("Некорректный запрос: {}", query_error(error)),
        SearchStatus::Running { found } => format!("Поиск… найдено: {found}"),
        SearchStatus::Finished {
            found: 0,
            reason: FinishReason::Exhausted,
        } => "Ничего не найдено".to_owned(),
        SearchStatus::Finished {
            found,
            reason: FinishReason::Exhausted,
        } => {
            format!("Найдено: {found}")
        }
        SearchStatus::Finished {
            found,
            reason: FinishReason::TimedOut,
        } => {
            format!("Время поиска истекло, найдено: {found}")
        }
        SearchStatus::Finished {
            found,
            reason: FinishReason::LimitReached,
        } => {
            format!("Показаны первые {found} результатов")
        }
        SearchStatus::Stopped { found } => format!("Поиск остановлен, найдено: {found}"),
        SearchStatus::Failed {
            error: SearchFailure::Network,
            ..
        } => "Ошибка сети (попробуйте ещё раз)".to_owned(),
        SearchStatus::Failed {
            error: SearchFailure::BadRequest(message),
            ..
        } => {
            format!("Некорректный запрос: {message}")
        }
        SearchStatus::Failed {
            error: SearchFailure::Server(message),
            ..
        } => {
            format!("Ошибка сервера: {message}")
        }
    }
}

fn summary(form: &FormState) -> String {
    let mut text = form.text.clone();
    if !form.min_words.is_empty() || !form.max_words.is_empty() {
        text.push_str("; ");
        text.push_str(or_default(&form.min_words, "1"));
        text.push_str("..");
        text.push_str(or_default(&form.max_words, "∞"));
    }
    if !form.seed.is_empty() && form.seed != "0" {
        text.push_str("; #");
        text.push_str(&form.seed);
    }
    if form.allow_repeats || form.allow_incomplete {
        text.push_str("; ");
        if form.allow_repeats {
            text.push('D');
        }
        if form.allow_incomplete {
            text.push('I');
        }
    }
    if !form.min_word_len.is_empty() || !form.max_word_len.is_empty() {
        text.push_str("; W: ");
        text.push_str(or_default(&form.min_word_len, "1"));
        text.push_str("..");
        text.push_str(or_default(&form.max_word_len, "∞"));
    }
    if !form.with.is_empty() {
        text.push_str("; -");
        text.push_str(&form.with);
    }
    text
}

fn or_default<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.is_empty() { default } else { value }
}

fn param_label(param: &str) -> &'static str {
    match param {
        query::param::TEXT => "запрос",
        query::param::WITH => "со словами",
        query::param::MIN_WORDS => "число слов от",
        query::param::MAX_WORDS => "число слов до",
        query::param::MIN_WORD_LEN => "длина слов от",
        query::param::MAX_WORD_LEN => "длина слов до",
        query::param::SEED => "ключ рандома",
        query::param::ALLOW_REPEATS => "с повторениями",
        query::param::ALLOW_INCOMPLETE => "неполные комбинации",
        _ => "параметр",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anagrams::query::param;

    #[test]
    fn test_title() {
        assert_eq!(title(""), "Anagrams on web");
        assert_eq!(title("q=%D0%BA%D0%BE%D1%82"), "Anagrams on web (кот)");
        assert_eq!(
            title("q=%D0%BA%D0%BE%D1%82&wmin=2&dups&inc&r=7&lmin=3&with=%D1%81%D0%B0%D0%B4"),
            "Anagrams on web (кот; 2..∞; #7; DI; W: 3..∞; -сад)"
        );
        assert_eq!(title("wmax=4"), "Anagrams on web (; 1..4)");
        assert_eq!(title("r=0"), "Anagrams on web");
    }

    #[test]
    fn test_query_error() {
        let message = query_error(&QueryError::InvalidNumber {
            param: param::MIN_WORDS,
            value: "два".to_owned(),
        });
        assert_eq!(
            message,
            "поле «число слов от» должно быть числом, получено «два»"
        );
        assert!(query_error(&QueryError::MissingLetters("к".to_owned())).contains('к'));
        assert!(query_error(&QueryError::InvalidWordCount).contains("со словами"));
    }

    #[test]
    fn test_status() {
        assert_eq!(status(&SearchStatus::Idle), "");
        assert_eq!(
            status(&SearchStatus::Running { found: 3 }),
            "Поиск… найдено: 3"
        );
        assert_eq!(
            status(&SearchStatus::Finished {
                found: 0,
                reason: FinishReason::Exhausted
            }),
            "Ничего не найдено"
        );
        assert_eq!(
            status(&SearchStatus::Finished {
                found: 4,
                reason: FinishReason::Exhausted
            }),
            "Найдено: 4"
        );
        assert_eq!(
            status(&SearchStatus::Finished {
                found: 4,
                reason: FinishReason::TimedOut
            }),
            "Время поиска истекло, найдено: 4"
        );
        assert_eq!(
            status(&SearchStatus::Finished {
                found: 2000,
                reason: FinishReason::LimitReached
            }),
            "Показаны первые 2000 результатов"
        );
        assert_eq!(
            status(&SearchStatus::Stopped { found: 2 }),
            "Поиск остановлен, найдено: 2"
        );
        assert_eq!(
            status(&SearchStatus::Failed {
                found: 1,
                error: SearchFailure::Network
            }),
            "Ошибка сети (попробуйте ещё раз)"
        );
        assert_eq!(
            status(&SearchStatus::Failed {
                found: 0,
                error: SearchFailure::Server("500".to_owned()),
            }),
            "Ошибка сервера: 500"
        );
        assert!(
            status(&SearchStatus::Invalid(QueryError::InvalidWordLength))
                .starts_with("Некорректный запрос:")
        );
    }
}
