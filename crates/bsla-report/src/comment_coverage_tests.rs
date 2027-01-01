#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;

use super::comment_text_guard as data;

#[test]
fn ten_thousand_long_findings_build_each_full_section_once_during_reduction() {
    let mut report = data::report(ReportMode::Diff);
    report.findings = (0..10_000)
        .map(|i| Finding {
            level: if i < 3 {
                Level::Block
            } else if i < 30 {
                Level::Info
            } else {
                Level::Warn
            },
            module: Some(data::key("ПадьЛуг_Завалы")),
            title: "check calls".into(),
            message: format!("Item{i:05}: {}", "More details 🦉 ".repeat(120)),
            advice: Some("fix the calls.".into()),
            ..Default::default()
        })
        .collect();
    report.diff.as_mut().unwrap().exports_changed = (0..10_000)
        .map(|i| ExportChange {
            module: data::key("ПадьЛуг_Завалы"),
            method: format!("М{i}"),
            ..Default::default()
        })
        .collect();
    SECTION_BUILDS.with(|counts| counts.borrow_mut().clear());
    let output = render_comment(
        &report,
        &CommentOptions {
            artifacts_url: None,
            max_chars: 4000,
        },
    );
    assert!(output.chars().count() <= 4000);
    assert_eq!(output.matches("**What to do:**").count(), 3);
    assert_eq!(output.matches("- 🟡 Item").count(), 5);
    assert_eq!(
        output
            .matches("and 9965 more - see the full architecture map")
            .count(),
        1
    );
    assert!(!output.contains("<summary>For information"));
    assert!(!output.contains("<summary>Coupling"));
    assert_eq!(output.matches("<summary>Details</summary>").count(), 1);
    for i in 0..3 {
        assert_eq!(output.matches(&format!("Item{i:05}:")).count(), 1);
    }
    SECTION_BUILDS.with(|counts| {
        assert_eq!(
            *counts.borrow(),
            BTreeMap::from([
                ("blocks".into(), 1),
                ("warnings".into(), 1),
                ("info".into(), 1),
                ("table".into(), 1),
            ])
        );
    });
}
