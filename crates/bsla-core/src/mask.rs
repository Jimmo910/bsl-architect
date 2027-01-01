//! Name masks without regular expressions.

use crate::name;

/// "*" matches any sequence and "?" matches one Unicode character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask {
    pattern: Vec<char>,
}

impl Mask {
    /// Create a case-insensitive mask.
    pub fn new(pattern: &str) -> Self {
        Self {
            pattern: name::fold(pattern).chars().collect(),
        }
    }

    /// Match the entire string against the mask.
    pub fn matches(&self, value: &str) -> bool {
        let text: Vec<char> = name::fold(value).chars().collect();
        let (mut pattern, mut cursor) = (0, 0);
        let mut star = None;
        let mut retry = 0;
        while cursor < text.len() {
            match self.pattern.get(pattern) {
                Some('*') => {
                    star = Some(pattern);
                    pattern += 1;
                    retry = cursor;
                }
                Some(character) if *character == '?' || *character == text[cursor] => {
                    pattern += 1;
                    cursor += 1;
                }
                _ => match star {
                    Some(previous) => {
                        retry += 1;
                        cursor = retry;
                        pattern = previous + 1;
                    }
                    None => return false,
                },
            }
        }
        self.pattern[pattern..].iter().all(|character| *character == '*')
    }
}
