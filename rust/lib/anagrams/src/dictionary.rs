//! A compact trie of dictionary words.

use crate::alphabet::{Letter, Symbol};
use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

pub(crate) type NodeId = u32;

pub(crate) const ROOT: NodeId = 0;

/// A trie node. Children of a node are stored contiguously, ordered by letter.
#[derive(Clone, Copy, Debug, Default)]
struct Node {
    /// Bit `i` is set if the node has a child for the letter with index `i`.
    children: u32,
    first_child: NodeId,
    terminal: bool,
}

/// A set of words, stored as a trie.
pub struct Dictionary {
    nodes: Vec<Node>,
    word_count: usize,
}

#[derive(Debug)]
pub enum DictionaryError {
    Io { path: PathBuf, source: io::Error },
    InvalidWord { line: usize, word: String },
}

impl fmt::Display for DictionaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DictionaryError::Io { path, source } => {
                write!(f, "failed to read '{}': {}", path.display(), source)
            }
            DictionaryError::InvalidWord { line, word } => {
                write!(f, "line {line}: '{word}' is not a word of Russian letters")
            }
        }
    }
}

impl std::error::Error for DictionaryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            DictionaryError::Io { source, .. } => Some(source),
            DictionaryError::InvalidWord { .. } => None,
        }
    }
}

impl Dictionary {
    /// Reads a dictionary file, see [`Dictionary::parse`].
    pub fn load(path: &Path) -> Result<Dictionary, DictionaryError> {
        let text = fs::read_to_string(path).map_err(|source| DictionaryError::Io {
            path: path.to_owned(),
            source,
        })?;
        Dictionary::parse(&text)
    }

    /// Parses whitespace-separated words. Words consist of Russian letters only and are
    /// case-insensitive.
    pub fn parse(text: &str) -> Result<Dictionary, DictionaryError> {
        let mut words = Vec::new();
        for (line_index, line) in text.lines().enumerate() {
            for token in line.split_whitespace() {
                let word = token
                    .chars()
                    .map(|c| match Symbol::classify(c) {
                        Symbol::Letter(letter) => Some(letter),
                        Symbol::Separator | Symbol::Invalid => None,
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| DictionaryError::InvalidWord {
                        line: line_index + 1,
                        word: token.to_owned(),
                    })?;
                words.push(word);
            }
        }
        Ok(Dictionary::from_words(words))
    }

    fn from_words(mut words: Vec<Vec<Letter>>) -> Dictionary {
        words.sort_unstable();
        words.dedup();

        let mut nodes = vec![Node::default()];
        // Nodes whose children are not built yet: the node, the range of `words` that start
        // with the node's prefix, and the prefix length.
        let mut pending = vec![(ROOT, 0..words.len(), 0)];
        while let Some((node, mut range, depth)) = pending.pop() {
            // Sorting puts the prefix itself (if it is a word) before its extensions.
            if !range.is_empty() && words[range.start].len() == depth {
                nodes[node as usize].terminal = true;
                range.start += 1;
            }

            let first_child = node_id(nodes.len());
            let mut children = 0;
            let mut start = range.start;
            while start < range.end {
                let letter = words[start][depth];
                let end =
                    start + words[start..range.end].partition_point(|word| word[depth] == letter);
                children |= 1 << letter.index();
                pending.push((node_id(nodes.len()), start..end, depth + 1));
                nodes.push(Node::default());
                start = end;
            }
            nodes[node as usize].children = children;
            nodes[node as usize].first_child = first_child;
        }

        Dictionary {
            nodes,
            word_count: words.len(),
        }
    }

    /// Number of distinct words.
    pub fn word_count(&self) -> usize {
        self.word_count
    }

    /// Number of trie nodes.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn contains(&self, word: &str) -> bool {
        let mut node = ROOT;
        for c in word.chars() {
            let Symbol::Letter(letter) = Symbol::classify(c) else {
                return false;
            };
            let Some(child) = self.child(node, letter) else {
                return false;
            };
            node = child;
        }
        self.is_terminal(node)
    }

    pub(crate) fn child(&self, node: NodeId, letter: Letter) -> Option<NodeId> {
        let node = &self.nodes[node as usize];
        let bit = 1 << letter.index();
        if node.children & bit == 0 {
            return None;
        }
        Some(node.first_child + (node.children & (bit - 1)).count_ones())
    }

    pub(crate) fn is_terminal(&self, node: NodeId) -> bool {
        self.nodes[node as usize].terminal
    }
}

fn node_id(index: usize) -> NodeId {
    NodeId::try_from(index).expect("dictionary trie has too many nodes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse() {
        let dictionary = Dictionary::parse("кот\nток кто\n\n  Кит\tКОТ\nёж\n").unwrap();
        assert_eq!(dictionary.word_count(), 5);
        for word in ["кот", "ток", "кто", "кит", "КоТ", "ёж", "еж"] {
            assert!(dictionary.contains(word), "{word}");
        }
        for word in ["", "к", "ко", "котик", "окт", "cat", "ко т"] {
            assert!(!dictionary.contains(word), "{word}");
        }
    }

    #[test]
    fn test_parse_prefixes() {
        let dictionary = Dictionary::parse("котик кот ко к").unwrap();
        assert_eq!(dictionary.word_count(), 4);
        // Root plus one node per prefix: к, ко, кот, коти, котик.
        assert_eq!(dictionary.node_count(), 6);
        for word in ["к", "ко", "кот", "котик"] {
            assert!(dictionary.contains(word), "{word}");
        }
        assert!(!dictionary.contains("коти"));
    }

    #[test]
    fn test_parse_empty() {
        let dictionary = Dictionary::parse(" \n\n").unwrap();
        assert_eq!(dictionary.word_count(), 0);
        assert_eq!(dictionary.node_count(), 1);
        assert!(!dictionary.contains(""));
        assert!(!dictionary.contains("а"));
    }

    #[test]
    fn test_parse_invalid_word() {
        for (text, line, word) in [
            ("кот\nкто-то\n", 2, "кто-то"),
            ("кот cat", 1, "cat"),
            ("\n\nкот2", 3, "кот2"),
        ] {
            match Dictionary::parse(text) {
                Err(DictionaryError::InvalidWord {
                    line: error_line,
                    word: error_word,
                }) => {
                    assert_eq!((error_line, error_word.as_str()), (line, word), "{text:?}");
                }
                other => panic!("{text:?}: unexpected result {:?}", other.err()),
            }
        }
    }

    #[test]
    fn test_load_missing_file() {
        let error = Dictionary::load(Path::new("this_file_does_not_exist.txt"))
            .err()
            .unwrap();
        assert!(matches!(error, DictionaryError::Io { .. }));
        assert!(
            error
                .to_string()
                .starts_with("failed to read 'this_file_does_not_exist.txt': ")
        );
    }
}
