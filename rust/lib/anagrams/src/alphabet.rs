//! The Russian alphabet the engine works with.

use std::fmt;

/// Number of letters in the alphabet: `а`..=`я`, with `ё` folded into `е`.
pub const ALPHABET_SIZE: usize = 32;

const FIRST_LETTER: u32 = 'а' as u32;

/// A letter of the alphabet, identified by its index (`а` is 0, `я` is 31).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Letter(u8);

impl Letter {
    /// All letters, in alphabetical order.
    pub const ALL: [Letter; ALPHABET_SIZE] = {
        let mut all = [Letter(0); ALPHABET_SIZE];
        let mut index = 0;
        while index < ALPHABET_SIZE {
            all[index] = Letter(index as u8);
            index += 1;
        }
        all
    };

    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    pub fn to_char(self) -> char {
        char::from_u32(FIRST_LETTER + u32::from(self.0)).expect("alphabet letters are valid chars")
    }
}

/// How a single character of user input or of the dictionary is treated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// A letter of the alphabet (case-insensitive, `ё` is read as `е`).
    Letter(Letter),
    /// Whitespace, punctuation and other non-alphanumeric characters separate words.
    Separator,
    /// Alphanumeric characters outside of the alphabet: digits, Latin letters and so on.
    Invalid,
}

impl Symbol {
    pub fn classify(c: char) -> Symbol {
        let lower = c.to_lowercase().next().unwrap_or(c);
        let lower = if lower == 'ё' { 'е' } else { lower };
        match u32::from(lower).checked_sub(FIRST_LETTER) {
            Some(index) if index < ALPHABET_SIZE as u32 => Symbol::Letter(Letter(index as u8)),
            _ if c.is_alphanumeric() => Symbol::Invalid,
            _ => Symbol::Separator,
        }
    }
}

/// Formats a word as lowercase text.
pub fn word_to_string(word: &[Letter]) -> String {
    word.iter().map(|letter| letter.to_char()).collect()
}

/// A multiset of letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LetterCounts([u32; ALPHABET_SIZE]);

impl LetterCounts {
    pub fn of(letters: impl IntoIterator<Item = Letter>) -> LetterCounts {
        let mut counts = LetterCounts::default();
        for letter in letters {
            counts.0[letter.index()] += 1;
        }
        counts
    }

    pub fn get(&self, letter: Letter) -> u32 {
        self.0[letter.index()]
    }

    pub fn total(&self) -> u32 {
        self.0.iter().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// Removes `other` from `self`, or returns the letters of `other` that `self` lacks.
    #[allow(clippy::result_large_err)] // `LetterCounts` is 32 counts; boxing it is not worth it.
    pub fn checked_sub(&self, other: &LetterCounts) -> Result<LetterCounts, LetterCounts> {
        let mut rest = LetterCounts::default();
        let mut missing = LetterCounts::default();
        for letter in Letter::ALL {
            let (have, need) = (self.get(letter), other.get(letter));
            rest.0[letter.index()] = have.saturating_sub(need);
            missing.0[letter.index()] = need.saturating_sub(have);
        }
        if missing.is_empty() {
            Ok(rest)
        } else {
            Err(missing)
        }
    }
}

/// Formats the letters in alphabetical order, each repeated as many times as it is counted.
impl fmt::Display for LetterCounts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for letter in Letter::ALL {
            for _ in 0..self.get(letter) {
                write!(f, "{}", letter.to_char())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter(c: char) -> Letter {
        match Symbol::classify(c) {
            Symbol::Letter(letter) => letter,
            other => panic!("{c:?} is not a letter but {other:?}"),
        }
    }

    #[test]
    fn test_letters() {
        assert_eq!(Letter::ALL.len(), ALPHABET_SIZE);
        assert_eq!(Letter::ALL[0].to_char(), 'а');
        assert_eq!(Letter::ALL[ALPHABET_SIZE - 1].to_char(), 'я');
        for (index, letter) in Letter::ALL.into_iter().enumerate() {
            assert_eq!(letter.index(), index);
            assert_eq!(Symbol::classify(letter.to_char()), Symbol::Letter(letter));
        }
    }

    #[test]
    fn test_classify() {
        assert_eq!(letter('А'), letter('а'));
        assert_eq!(letter('Я'), letter('я'));
        assert_eq!(letter('ё'), letter('е'));
        assert_eq!(letter('Ё'), letter('е'));

        for c in [
            ' ', '\t', '\n', ',', '-', '.', ';', ':', '"', '\'', '!', '«', '»', '—',
        ] {
            assert_eq!(Symbol::classify(c), Symbol::Separator, "{c:?}");
        }
        for c in ['a', 'Z', '0', '9', 'é', 'ї', 'ў', '中'] {
            assert_eq!(Symbol::classify(c), Symbol::Invalid, "{c:?}");
        }
    }

    #[test]
    fn test_word_to_string() {
        assert_eq!(word_to_string(&[]), "");
        assert_eq!(
            word_to_string(&[letter('к'), letter('о'), letter('т')]),
            "кот"
        );
    }

    #[test]
    fn test_letter_counts() {
        let counts = LetterCounts::of("абракадабра".chars().map(letter));
        assert_eq!(counts.get(letter('а')), 5);
        assert_eq!(counts.get(letter('б')), 2);
        assert_eq!(counts.get(letter('я')), 0);
        assert_eq!(counts.total(), 11);
        assert!(!counts.is_empty());
        assert!(LetterCounts::default().is_empty());
        assert_eq!(counts.to_string(), "аааааббдкрр");
    }

    #[test]
    fn test_letter_counts_checked_sub() {
        let of = |text: &str| LetterCounts::of(text.chars().map(letter));

        assert_eq!(
            of("абракадабра").checked_sub(&of("кадр")),
            Ok(of("абаабра"))
        );
        assert_eq!(
            of("кот").checked_sub(&of("кот")),
            Ok(LetterCounts::default())
        );
        assert_eq!(of("кот").checked_sub(&of("котик")), Err(of("ик")));
        assert_eq!(of("кот").checked_sub(&of("ттт")), Err(of("тт")));
    }
}
