//! Check capitalization of call sites after a period
//! and the history line in Details.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use bsla_core::*;
use bsla_report::*;
use common::*;

fn render(r: &Report) -> String {
    render_comment(
        r,
        &CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    )
}

/// One warning in test module "ОМ_Модуль" and production module "Заплаты".
fn warned(message: &str, production: &[u32], tests: &[u32]) -> Report {
    let mut r = report(ReportMode::Diff);
    let mut test = module("ОМ_Модуль");
    test.role = ProjectRole::Test;
    r.head.modules.push(test.clone());
    let mut f = finding(Level::Warn);
    f.rule = "new-cycle".into();
    f.message = message.into();
    f.sites = production
        .iter()
        .map(|line| SiteRef {
            file: r.head.modules[0].path.clone(),
            line: *line,
        })
        .chain(tests.iter().map(|line| SiteRef {
            file: test.path.clone(),
            line: *line,
        }))
        .collect();
    r.findings = vec![f];
    r
}

#[test]
fn places_after_a_sentence_start_with_a_capital_letter() {
    let out = render(&warned(
        "Exported method changed. Call sites in head: 4 (tests: 4).",
        &[],
        &[338, 255, 313, 284],
    ));
    assert!(out.contains(
        "- 🟡 Exported method changed. Call sites in head: 4 (tests: 4). Tests `ОМ_Модуль`, lines 255, 284, 313 and 338\n"
    ));
}

#[test]
fn places_after_text_without_a_period_keep_their_lowercase_start() {
    let out = render(&warned("Method called:", &[], &[5]));
    assert!(out.contains("- 🟡 Method called: tests `ОМ_Модуль`, line 5\n"));
}

#[test]
fn only_the_first_place_is_capitalized_and_a_label_keeps_its_form() {
    let out = render(&warned("Method called.", &[3], &[7, 9]));
    assert!(out.contains("- 🟡 Method called. `Заплаты`, line 3; tests `ОМ_Модуль`, lines 7 and 9\n"));
}

#[test]
fn the_remainder_line_does_not_change_the_capital_start_of_the_list() {
    let lines: Vec<u32> = (1..=12).collect();
    let out = render(&warned("Method called.", &[], &lines));
    assert!(out.contains(
        "- 🟡 Method called. Tests `ОМ_Модуль`, lines 1, 2, 3, 4, 5, 6, 7, 8, 9 and 10; and 2 more - see the full architecture map\n"
    ));
}

#[test]
fn block_places_stay_separate_list_items_in_lowercase() {
    let mut r = warned("Method called.", &[], &[5]);
    r.findings[0].level = Level::Block;
    r.findings[0].advice = None;
    let out = render(&r);
    assert!(out.contains("Method called.\n\n- 🔴 tests `ОМ_Модуль`, line 5\n"));
}

#[test]
fn history_line_in_the_service_block_does_not_repeat_the_title() {
    for (note, expected) in [
        (
            "History unavailable when comparing directories (--base-dir)",
            "History unavailable when comparing directories (--base-dir).\n",
        ),
        (
            "History unavailable: revision has no SHA",
            "History unavailable: revision has no SHA.\n",
        ),
        ("shallow clone", "History: shallow clone.\n"),
    ] {
        let mut r = report(ReportMode::Diff);
        r.history = None;
        r.history_note = Some(note.into());
        let out = render(&r);
        assert!(out.contains(expected), "{note}: {out}");
        assert!(!out.contains("History: History"), "{note}");
    }
}
