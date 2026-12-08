//! Anagram search: enumerating combinations of dictionary words made of given letters.

use crate::alphabet::{ALPHABET_SIZE, Letter, LetterCounts};
use crate::dictionary::{Dictionary, NodeId, ROOT};
use std::ops::{ControlFlow, RangeInclusive};
use std::time::Instant;

/// What to search for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchParams {
    /// Letters the matches are made of.
    pub letters: LetterCounts,
    /// Allowed number of words in a match.
    pub words: RangeInclusive<usize>,
    /// Allowed length of each word of a match.
    pub word_len: RangeInclusive<usize>,
    /// Whether a match may contain the same word more than once.
    pub allow_repeats: bool,
    /// Whether a match may leave some of the letters unused.
    pub allow_incomplete: bool,
    /// A non-zero seed shuffles the alphabet, which changes the order matches are found in.
    pub seed: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchOutcome {
    /// Every combination was checked.
    Exhausted,
    /// The deadline passed before every combination was checked.
    TimedOut,
    /// The match callback asked to stop.
    Stopped,
}

/// Finds combinations of dictionary words made of `params.letters` and passes each of them to
/// `on_match`, which can stop the search by returning [`ControlFlow::Break`].
///
/// Every combination is reported once, with its words sorted (alphabetically, or in the
/// shuffled alphabet order when `params.seed` is set).
pub fn search<F>(
    dictionary: &Dictionary,
    params: &SearchParams,
    deadline: Option<Instant>,
    on_match: F,
) -> SearchOutcome
where
    F: FnMut(&[Vec<Letter>]) -> ControlFlow<()>,
{
    let mut finder = Finder::new(dictionary, params, deadline, on_match);
    match finder.visit(ROOT) {
        ControlFlow::Continue(()) => SearchOutcome::Exhausted,
        ControlFlow::Break(outcome) => outcome,
    }
}

/// Reading the clock on every step is too slow, so the deadline is checked once per this many.
const STEPS_PER_DEADLINE_CHECK: u64 = 256;

/// The search runs over letter ranks rather than letters: rank order defines the order words
/// of a match are sorted in, and `Finder::letters` maps ranks back to letters.
type Rank = u8;

#[derive(Clone, Copy)]
struct Available {
    rank: Rank,
    letter: Letter,
    left: u32,
}

struct Finder<'a, F> {
    dictionary: &'a Dictionary,
    params: &'a SearchParams,
    deadline: Option<Instant>,
    on_match: F,
    /// Letter of each rank.
    letters: [Letter; ALPHABET_SIZE],
    /// Distinct letters of the search, ordered by rank, with their unused counts.
    available: Vec<Available>,
    /// Total number of unused letters.
    left: u32,
    /// Words of the current combination; the last one is the word being built.
    words: Vec<Vec<Rank>>,
    /// Buffer for the matches passed to `on_match`.
    found: Vec<Vec<Letter>>,
    steps: u64,
}

impl<'a, F> Finder<'a, F>
where
    F: FnMut(&[Vec<Letter>]) -> ControlFlow<()>,
{
    fn new(
        dictionary: &'a Dictionary,
        params: &'a SearchParams,
        deadline: Option<Instant>,
        on_match: F,
    ) -> Self {
        let letters = shuffled_alphabet(params.seed);
        let available = letters
            .iter()
            .enumerate()
            .filter(|(_, letter)| params.letters.get(**letter) > 0)
            .map(|(rank, &letter)| Available {
                rank: rank as Rank,
                letter,
                left: params.letters.get(letter),
            })
            .collect();
        Finder {
            dictionary,
            params,
            deadline,
            on_match,
            letters,
            available,
            left: params.letters.total(),
            words: vec![Vec::new()],
            found: Vec::new(),
            steps: 0,
        }
    }

    /// Explores combinations that extend the current one, `node` being the trie node of the
    /// word being built.
    fn visit(&mut self, node: NodeId) -> ControlFlow<SearchOutcome> {
        self.steps += 1;
        if self.steps % STEPS_PER_DEADLINE_CHECK == 0
            && self
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return ControlFlow::Break(SearchOutcome::TimedOut);
        }

        if node == ROOT {
            let complete_words = self.words.len() - 1;
            let enough_words = complete_words >= *self.params.words.start();
            if self.left == 0 {
                return if enough_words {
                    self.report()
                } else {
                    ControlFlow::Continue(())
                };
            }
            if self.params.allow_incomplete && enough_words {
                self.report()?;
            }
            if complete_words == *self.params.words.end() {
                return ControlFlow::Continue(());
            }
        }

        if self.dictionary.is_terminal(node) && self.can_finish_word() {
            self.words.push(Vec::new());
            let flow = self.visit(ROOT);
            self.words.pop();
            flow?;
        }

        if self.current_word().len() < *self.params.word_len.end() {
            for index in 0..self.available.len() {
                let Available { rank, letter, left } = self.available[index];
                if left == 0 {
                    continue;
                }
                let Some(child) = self.dictionary.child(node, letter) else {
                    continue;
                };

                self.available[index].left -= 1;
                self.left -= 1;
                self.current_word_mut().push(rank);

                let flow = if self.can_extend_word() {
                    self.visit(child)
                } else {
                    ControlFlow::Continue(())
                };

                self.current_word_mut().pop();
                self.left += 1;
                self.available[index].left += 1;
                flow?;
            }
        }

        ControlFlow::Continue(())
    }

    fn report(&mut self) -> ControlFlow<SearchOutcome> {
        let complete_words = &self.words[..self.words.len() - 1];
        self.found.resize_with(complete_words.len(), Vec::new);
        for (found, word) in self.found.iter_mut().zip(complete_words) {
            found.clear();
            found.extend(word.iter().map(|&rank| self.letters[usize::from(rank)]));
        }
        (self.on_match)(&self.found).map_break(|()| SearchOutcome::Stopped)
    }

    fn current_word(&self) -> &[Rank] {
        self.words
            .last()
            .expect("there is always a word being built")
    }

    fn current_word_mut(&mut self) -> &mut Vec<Rank> {
        self.words
            .last_mut()
            .expect("there is always a word being built")
    }

    fn previous_word(&self) -> Option<&[Rank]> {
        self.words
            .len()
            .checked_sub(2)
            .map(|index| self.words[index].as_slice())
    }

    /// Whether the word being built can be finished: it has an allowed length and keeps the
    /// words of the combination sorted.
    fn can_finish_word(&self) -> bool {
        let current = self.current_word();
        self.params.word_len.contains(&current.len())
            && self.previous_word().is_none_or(|previous| {
                current > previous || (self.params.allow_repeats && current == previous)
            })
    }

    /// Whether the word being built can still be extended to a word that keeps the words of
    /// the combination sorted.
    fn can_extend_word(&self) -> bool {
        let current = self.current_word();
        self.previous_word().is_none_or(|previous| {
            let len = current.len().min(previous.len());
            current[..len] >= previous[..len]
        })
    }
}

/// The alphabet in the order defined by `seed`: alphabetical for 0, shuffled otherwise.
fn shuffled_alphabet(seed: u32) -> [Letter; ALPHABET_SIZE] {
    let mut letters = Letter::ALL;
    if seed != 0 {
        // SplitMix64 is tiny and well mixed; the order only has to be stable for a seed.
        let mut state = u64::from(seed);
        let mut next = || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        for index in (1..ALPHABET_SIZE).rev() {
            let other = (next() % (index as u64 + 1)) as usize;
            letters.swap(index, other);
        }
    }
    letters
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alphabet::{Symbol, word_to_string};
    use std::collections::BTreeSet;
    use std::time::Duration;

    fn letters(text: &str) -> LetterCounts {
        LetterCounts::of(text.chars().filter_map(|c| match Symbol::classify(c) {
            Symbol::Letter(letter) => Some(letter),
            _ => None,
        }))
    }

    fn params(text: &str) -> SearchParams {
        SearchParams {
            letters: letters(text),
            words: 1..=10,
            word_len: 1..=99,
            allow_repeats: false,
            allow_incomplete: false,
            seed: 0,
        }
    }

    /// Runs a search to the end and returns its matches, words joined by spaces.
    fn find(dictionary: &str, params: &SearchParams) -> Vec<String> {
        let dictionary = Dictionary::parse(dictionary).unwrap();
        let mut matches = Vec::new();
        let outcome = search(&dictionary, params, None, |words| {
            let words: Vec<_> = words.iter().map(|word| word_to_string(word)).collect();
            matches.push(words.join(" "));
            ControlFlow::Continue(())
        });
        assert_eq!(outcome, SearchOutcome::Exhausted);
        matches
    }

    fn sorted(matches: Vec<String>) -> Vec<String> {
        let set: BTreeSet<_> = matches.iter().cloned().collect();
        assert_eq!(set.len(), matches.len(), "duplicate matches in {matches:?}");
        set.into_iter().collect()
    }

    #[test]
    fn test_single_words() {
        assert_eq!(
            sorted(find("кот ток кто окно кит", &params("тОк"))),
            ["кот", "кто", "ток"]
        );
        assert!(find("кот ток кто", &params("кит")).is_empty());
        assert!(find("кот ток кто", &params("")).is_empty());
        assert!(find("", &params("кот")).is_empty());
    }

    #[test]
    fn test_multiple_words() {
        // Every combination is reported once, with its words in alphabetical order.
        assert_eq!(
            find("кот ток кит сок оса", &params("котсок")),
            ["кот сок", "сок ток"]
        );
        assert_eq!(
            find("а б аб ба", &params("аабб")),
            ["а аб б", "а б ба", "аб ба"]
        );
    }

    #[test]
    fn test_word_that_is_a_prefix_of_another() {
        // The word after a shorter one may start with it (the C++ engine skipped these).
        assert_eq!(find("кот котик", &params("коткотик")), ["кот котик"]);
        assert_eq!(find("а аб абв", &params("аабабв")), ["а аб абв"]);
    }

    #[test]
    fn test_repeats() {
        let mut params = params("коткот");
        assert_eq!(sorted(find("кот ток", &params)), ["кот ток"]);

        params.allow_repeats = true;
        assert_eq!(
            sorted(find("кот ток", &params)),
            ["кот кот", "кот ток", "ток ток"]
        );
    }

    #[test]
    fn test_word_count() {
        let dictionary = "а аа ааа";
        let mut params = params("аааа");
        assert_eq!(sorted(find(dictionary, &params)), ["а ааа"]);

        params.allow_repeats = true;
        assert_eq!(
            sorted(find(dictionary, &params)),
            ["а а а а", "а а аа", "а ааа", "аа аа"]
        );

        params.words = 2..=3;
        assert_eq!(
            sorted(find(dictionary, &params)),
            ["а а аа", "а ааа", "аа аа"]
        );

        params.words = 4..=4;
        assert_eq!(sorted(find(dictionary, &params)), ["а а а а"]);
    }

    #[test]
    fn test_word_len() {
        let dictionary = "а аа ааа";
        let mut params = params("аааа");
        params.allow_repeats = true;

        params.word_len = 2..=99;
        assert_eq!(sorted(find(dictionary, &params)), ["аа аа"]);

        params.word_len = 1..=1;
        assert_eq!(sorted(find(dictionary, &params)), ["а а а а"]);

        params.word_len = 3..=3;
        assert!(find(dictionary, &params).is_empty());
    }

    #[test]
    fn test_incomplete() {
        let mut params = params("коток");
        params.allow_incomplete = true;
        assert_eq!(
            sorted(find("кот ток кто ко", &params)),
            ["ко", "ко кот", "ко кто", "ко ток", "кот", "кто", "ток"]
        );

        params.words = 2..=10;
        assert_eq!(
            sorted(find("кот ток кто ко", &params)),
            ["ко кот", "ко кто", "ко ток"]
        );
    }

    #[test]
    fn test_seed() {
        let dictionary = "кот ток кто сок оса скот кости сто";
        let mut params = params("костьоскот");
        params.allow_incomplete = true;
        params.allow_repeats = true;

        // Matches are the same combinations, but their words may be sorted differently.
        let combinations = |matches: Vec<String>| -> BTreeSet<Vec<String>> {
            matches
                .iter()
                .map(|line| {
                    let mut words: Vec<_> = line.split(' ').map(String::from).collect();
                    words.sort();
                    words
                })
                .collect()
        };
        let expected = combinations(find(dictionary, &params));
        assert!(expected.len() > 10, "{expected:?}");
        for seed in [1, 2, 3, 42, 1_000_000, u32::MAX] {
            params.seed = seed;
            let matches = find(dictionary, &params);
            assert_eq!(combinations(matches.clone()), expected, "seed {seed}");
            assert_eq!(
                find(dictionary, &params),
                matches,
                "seed {seed} is unstable"
            );
        }
    }

    #[test]
    fn test_shuffled_alphabet() {
        assert_eq!(shuffled_alphabet(0), Letter::ALL);
        for seed in [1, 2, 12345] {
            let shuffled = shuffled_alphabet(seed);
            assert_ne!(shuffled, Letter::ALL, "seed {seed}");
            assert_eq!(shuffled, shuffled_alphabet(seed), "seed {seed}");
            let mut sorted = shuffled;
            sorted.sort();
            assert_eq!(sorted, Letter::ALL, "seed {seed}");
        }
        assert_ne!(shuffled_alphabet(1), shuffled_alphabet(2));
    }

    #[test]
    fn test_stop() {
        let dictionary = Dictionary::parse("а б аб ба").unwrap();
        let mut count = 0;
        let outcome = search(&dictionary, &params("аабб"), None, |_| {
            count += 1;
            if count == 2 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        assert_eq!(outcome, SearchOutcome::Stopped);
        assert_eq!(count, 2);
    }

    #[test]
    fn test_deadline() {
        // Every word of up to 3 letters over 'абв': the search takes many steps.
        let mut dictionary = String::new();
        for a in "абв".chars() {
            dictionary.push_str(&format!("{a} "));
            for b in "абв".chars() {
                dictionary.push_str(&format!("{a}{b} "));
                for c in "абв".chars() {
                    dictionary.push_str(&format!("{a}{b}{c} "));
                }
            }
        }
        let dictionary = Dictionary::parse(&dictionary).unwrap();
        let mut params = params("аааабббвв");
        params.allow_repeats = true;

        let mut count = 0;
        let outcome = search(&dictionary, &params, None, |_| {
            count += 1;
            ControlFlow::Continue(())
        });
        assert_eq!(outcome, SearchOutcome::Exhausted);
        assert!(count > 100, "{count}");

        let past = Instant::now() - Duration::from_secs(1);
        let outcome = search(&dictionary, &params, Some(past), |_| {
            ControlFlow::Continue(())
        });
        assert_eq!(outcome, SearchOutcome::TimedOut);

        let future = Instant::now() + Duration::from_secs(3600);
        let outcome = search(&dictionary, &params, Some(future), |_| {
            ControlFlow::Continue(())
        });
        assert_eq!(outcome, SearchOutcome::Exhausted);
    }
}
