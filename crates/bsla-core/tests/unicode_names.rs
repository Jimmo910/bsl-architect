#![forbid(unsafe_code)]
use bsla_core::name;
use sha2::{Digest, Sha256};

#[test]
fn unicode_17_names_keep_the_baseline_for_every_scalar() {
    // Independent Unicode 17.0.0 char fingerprint recorded separately from the tables.
    let mut digest = Sha256::new();
    for letter in (0..=0x10ffff).filter_map(char::from_u32) {
        let folded = name::fold(&letter.to_string());
        digest.update(u32::from(letter).to_le_bytes());
        digest.update([
            u8::from(letter != '_' && name::identifier_start(letter)),
            u8::from(letter != '_' && name::identifier_continue(letter)),
            folded.len() as u8,
        ]);
        digest.update(folded.as_bytes());
    }
    assert_eq!(
        hex::encode(digest.finalize()),
        "5b867d6662c3eb1e36f58e6d4883816c3292db6b25167e4399011167de8b6e25"
    );
}

#[test]
fn names_keep_unicode_17_case_expansion_and_identifier_boundaries() {
    assert_eq!(name::fold("ЁЕİǅ꟝"), "ёеi\u{307}ǆ꟝");
    for value in ["_", "_1", "ЗаказЁж", "Method2", "İ", "名", "АⅧ"] {
        assert!(name::is_identifier(value), "{value}");
    }
    for value in ["", "1А", "꟝", "А꟝", "А-Б", "а\u{301}"] {
        assert!(!name::is_identifier(value), "{value}");
    }
}
