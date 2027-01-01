#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::needless_update)]
//! Map checks with data independent of metric calculations.
#[path = "../examples/sample_report.rs"]
#[allow(dead_code)]
mod samples;

#[path = "html_support/dom.rs"]
mod dom;
mod html_scenarios_data;

use bsla_core::*;
use html_scenarios_data::mutations::{ADDITIONAL_MUTATIONS, COPY_MUTATIONS};
use html_scenarios_data::pages::{reference_findings, scenario_pages};
use html_scenarios_data::report::sample;
use std::io::Write;
use std::process::{Command, Output, Stdio};

/// Neither mode should link the map to itself. Browser checks also decode shared string prefixes.
#[test]
fn map_pages_have_no_reference_to_the_map_in_findings() {
    let pages = scenario_pages_without_node();
    for (name, html) in &pages {
        assert!(
            !html.contains("see the full architecture map"),
            "page {name} refers to the map itself"
        );
    }
    assert_eq!(pages.len(), 4);
}

fn scenario_pages_without_node() -> Vec<(&'static str, String)> {
    let full = sample();
    let mut diff = full.clone();
    diff.mode = ReportMode::Diff;
    diff.base = Some(full.head.clone());
    diff.base_metrics = Some(full.head_metrics.clone());
    let mut reference_words = full.clone();
    reference_words.findings = reference_findings(&full);
    let mut reference_words_diff = diff.clone();
    reference_words_diff
        .findings
        .clone_from(&reference_words.findings);
    [
        ("full", &full),
        ("diff", &diff),
        ("reference_words", &reference_words),
        ("reference_words_diff", &reference_words_diff),
    ]
    .into_iter()
    .map(|(name, report)| (name, bsla_report::render_html(report)))
    .collect()
}

/// Run the Node.js scenario on the supplied pages and capture its output.
fn run_behavior(node: &std::ffi::OsStr, data: &serde_json::Value) -> Output {
    let mut child = Command::new(node)
        .args(["-e", include_str!("html_scenarios_behavior.js")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(data.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn map_behavior() {
    let Some(node) = dom::node_with_jsdom("map_behavior") else {
        return;
    };
    let data = scenario_pages();
    for mode in ["full", "diff", "empty", "empty_history", "summary"] {
        println!(
            "Sample size for {mode}: {} bytes",
            data[mode].as_str().unwrap().len()
        );
    }
    let result = run_behavior(&node, &data);
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    println!("{}", String::from_utf8_lossy(&result.stdout));
}

#[test]
fn report_top_level_sections_have_an_explicit_html_disposition() {
    let value = serde_json::to_value(sample()).unwrap();
    assert_eq!(
        value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec![
            "base",
            "base_metrics",
            "checks",
            "diff",
            "findings",
            "head",
            "head_metrics",
            "history",
            "history_note",
            "mode",
            "query",
            "run_mode",
            "schema_version",
            "settings",
            "summary",
            "tool"
        ]
    );
    // Cover each new top-level section explicitly.
}

#[test]
#[ignore = "Targeted mutations of HTML copies require Node.js and jsdom"]
fn targeted_copy_mutations_are_detected() {
    let Some(node) = dom::node_with_jsdom("targeted_copy_mutations_are_detected") else {
        return;
    };
    let pages = scenario_pages();
    assert_copy_mutations(&node, &pages, COPY_MUTATIONS);
}

fn assert_copy_mutations(
    node: &std::ffi::OsStr,
    pages: &serde_json::Value,
    mutations: &[(&str, &str, &str)],
) {
    for &(case, from, to) in mutations {
        let mut data = pages.clone();
        data["only"] = serde_json::json!(case);
        for mode in [
            "full",
            "diff",
            "empty",
            "empty_history",
            "paged",
            "summary",
            "scope",
            "containers",
            "counts",
            "scope_cycles",
            "placement",
            "halves",
            "no_subsystem",
            "no_subsystem_diff",
        ] {
            let html = data[mode].as_str().unwrap();
            assert!(html.contains(from), "Mutation target missing: {from}");
            data[mode] = serde_json::json!(html.replace(from, to));
        }
        // Mutate only the in-memory copy of the HTML.
        let result = run_behavior(node, &data);
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && error.contains(case),
            "Mutation survived: {from}: {error}"
        );
        println!("Detected mutation {from}: {case}");
    }
}

#[test]
fn additional_copy_mutations_are_detected_without_external_analyzers() {
    let Some(node) =
        dom::node_with_jsdom("additional_copy_mutations_are_detected_without_external_analyzers")
    else {
        return;
    };
    let pages = scenario_pages();
    assert_copy_mutations(&node, &pages, ADDITIONAL_MUTATIONS);
    let mut unknown = pages;
    unknown["summary_links"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(
            "New summary without a section: and 7 more - see the full architecture map."
        ));
    unknown["only"] = serde_json::json!("linked summaries");
    let output = run_behavior(&node, &unknown);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success()
            && error.contains("Missing section for summary: New summary without a section"),
        "{error}"
    );
    println!("Detected summary without a section: New summary without a section");
}
