//! Reject change descriptions in each field of a project finding.
use super::*;

#[test]
fn project_guard_rejects_event_words_in_each_finding_field() {
    for field in ["title", "message", "advice"] {
        let mut finding = Finding {
            rule: "unused-export".into(),
            ..Default::default()
        };
        match field {
            "title" => finding.title = "new exported method".into(),
            "message" => finding.message = "A dependency appeared.".into(),
            _ => finding.advice = Some("check why the metric grew.".into()),
        }
        assert!(
            std::panic::catch_unwind(|| comment_text_guard::assert_finding(&finding, true)).is_err(),
            "{field}"
        );
        comment_text_guard::assert_finding(&finding, false);
    }
}

#[test]
fn guard_accepts_the_undefined_share_dash() {
    // A dash marks an undefined share when the denominator is zero.
    for text in [
        "Subsystems: 0 objects, in own subsystems 0/0 (—), in components 0.",
        "History: 2025-01-01 to 2026-01-01. Commits: 10 total, 0 included, 0/0 with a task number (—).",
        "Without a task number: 0/0 (—).",
    ] {
        assert_eq!(
            comment_text_guard::violations(text, bsla_core::boundaries::FINDING_TEXT_LIMIT),
            std::collections::BTreeSet::new(),
            "{text}"
        );
    }
}
