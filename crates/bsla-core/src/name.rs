//! Case-insensitive comparison of 1C names.
use unicode_normalization::UnicodeNormalization;
mod unicode;

/// Normalize to NFC and preserve case.
pub fn nfc(value: &str) -> String {
    value.nfc().collect()
}

/// Lowercase each character using Unicode 17.0.0. Distinct diacritics stay distinct.
/// Pinned tables keep name matching and HTML search stable across compilers.
pub fn fold(value: &str) -> String {
    let mut folded = String::with_capacity(value.len());
    for letter in value.chars() {
        if letter.is_ascii() {
            folded.push(letter.to_ascii_lowercase());
        } else if let Ok(at) = unicode::LOWERCASE.binary_search_by_key(&letter, |(key, _)| *key) {
            folded.push_str(unicode::LOWERCASE[at].1);
        } else {
            folded.push(letter);
        }
    }
    folded
}

/// An uppercase character changes under the pinned fold.
pub fn is_uppercase(letter: char) -> bool {
    fold(&letter.to_string()) != letter.to_string()
}

fn contains(ranges: &[(u32, u32)], letter: char) -> bool {
    let code = u32::from(letter);
    let at = ranges.partition_point(|(_, end)| *end < code);
    ranges.get(at).is_some_and(|(start, _)| *start <= code)
}

/// A BSL identifier starts with "_" or a Unicode 17.0.0 Alphabetic character.
pub fn identifier_start(letter: char) -> bool {
    letter == '_' || contains(unicode::ALPHABETIC, letter)
}

/// Subsequent characters may also be Unicode 17.0.0 Numeric characters.
pub fn identifier_continue(letter: char) -> bool {
    identifier_start(letter) || contains(unicode::NUMERIC, letter)
}

/// Validate BSL names with shared tables for code, regions and metadata.
pub fn is_identifier(value: &str) -> bool {
    let mut letters = value.chars();
    letters.next().is_some_and(identifier_start) && letters.all(identifier_continue)
}

/// Compare names case-insensitively.
pub fn eq(left: &str, right: &str) -> bool {
    fold(left) == fold(right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uppercase_uses_pinned_fold_including_expanding_and_future_letters() {
        for letter in ['А', 'Ё', 'Z', 'İ', 'Σ'] {
            assert!(is_uppercase(letter), "{letter}");
        }
        for letter in ['а', 'ё', 'z', 'я', '中', '1', '_', '\u{a7dd}'] {
            assert!(!is_uppercase(letter), "{letter}");
        }
    }
}
