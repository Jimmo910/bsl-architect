#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Missing browser tools fail CI and skip local scenarios with a log entry.
//! BSLA_HTML_DOM_SKIP also skips scenarios in CI.
#[path = "html_support/dom.rs"]
mod dom;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Output};

/// Simulate the environment without touching process variables.
fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let map: BTreeMap<String, OsString> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
        .collect();
    move |name| map.get(name).cloned()
}

/// Map scenarios need Node.js and jsdom.
fn resolve(get: impl Fn(&str) -> Option<OsString>) -> Result<Option<OsString>, String> {
    dom::resolve_needing(get, &["BSLA_HTML_JSDOM"])
}

#[test]
fn both_variables_set_run_the_scenario_with_the_given_node_in_and_out_of_a_pipeline() {
    let local = [("BSLA_HTML_NODE", "/opt/node"), ("BSLA_HTML_JSDOM", "/opt/jsdom")];
    assert_eq!(resolve(env(&local)), Ok(Some(OsString::from("/opt/node"))));
    let pipeline = [local[0], local[1], ("CI", "true")];
    assert_eq!(resolve(env(&pipeline)), Ok(Some(OsString::from("/opt/node"))));
}

#[test]
fn missing_variables_outside_a_pipeline_skip_the_scenario() {
    assert_eq!(resolve(env(&[])), Ok(None));
    assert_eq!(resolve(env(&[("BSLA_HTML_NODE", "/opt/node")])), Ok(None));
    assert_eq!(resolve(env(&[("BSLA_HTML_JSDOM", "/opt/jsdom")])), Ok(None));
}

#[test]
fn an_empty_pipeline_variable_is_not_a_pipeline() {
    assert_eq!(resolve(env(&[("CI", "")])), Ok(None));
}

#[test]
fn a_pipeline_without_both_variables_is_an_error_naming_what_is_missing() {
    let error = resolve(env(&[("CI", "true")])).unwrap_err();
    assert!(error.contains("BSLA_HTML_NODE and BSLA_HTML_JSDOM"), "{error}");
    let error = resolve(env(&[("CI", "true"), ("BSLA_HTML_NODE", "/opt/node")])).unwrap_err();
    assert!(error.contains("missing BSLA_HTML_JSDOM:"), "{error}");
    let error = resolve(env(&[("CI", "true"), ("BSLA_HTML_JSDOM", "/opt/jsdom")])).unwrap_err();
    assert!(error.contains("missing BSLA_HTML_NODE:"), "{error}");
}

#[test]
fn an_empty_value_counts_as_not_set() {
    let pipeline = [
        ("CI", "true"),
        ("BSLA_HTML_NODE", "/opt/node"),
        ("BSLA_HTML_JSDOM", ""),
    ];
    let error = resolve(env(&pipeline)).unwrap_err();
    assert!(error.contains("missing BSLA_HTML_JSDOM:"), "{error}");
    let local = [("BSLA_HTML_NODE", ""), ("BSLA_HTML_JSDOM", "/opt/jsdom")];
    assert_eq!(resolve(env(&local)), Ok(None));
}

#[test]
fn the_skip_variable_skips_the_scenario_in_a_pipeline_with_and_without_the_environment() {
    let bare = [("CI", "true"), ("BSLA_HTML_DOM_SKIP", "1")];
    assert_eq!(resolve(env(&bare)), Ok(None));
    let ready = [
        ("CI", "true"),
        ("BSLA_HTML_DOM_SKIP", "1"),
        ("BSLA_HTML_NODE", "/opt/node"),
        ("BSLA_HTML_JSDOM", "/opt/jsdom"),
    ];
    assert_eq!(resolve(env(&ready)), Ok(None));
    assert_eq!(dom::resolve_needing(env(&bare), &[]), Ok(None));
}

#[test]
fn an_empty_skip_variable_is_not_a_skip() {
    let error = resolve(env(&[("CI", "true"), ("BSLA_HTML_DOM_SKIP", "")])).unwrap_err();
    assert!(error.contains("BSLA_HTML_NODE and BSLA_HTML_JSDOM"), "{error}");
    let ready = [
        ("BSLA_HTML_DOM_SKIP", ""),
        ("BSLA_HTML_NODE", "/opt/node"),
        ("BSLA_HTML_JSDOM", "/opt/jsdom"),
    ];
    assert_eq!(resolve(env(&ready)), Ok(Some(OsString::from("/opt/node"))));
}

#[test]
fn the_error_of_a_pipeline_names_the_skip_variable_as_the_explicit_way_out() {
    let error = resolve(env(&[("CI", "true")])).unwrap_err();
    assert!(error.contains("explicitly set BSLA_HTML_DOM_SKIP"), "{error}");
}

#[test]
fn extra_variables_are_required_on_top_of_node_and_jsdom() {
    let needs = ["BSLA_HTML_JSDOM", "BSLA_GFM_MARKED"];
    let base = [("BSLA_HTML_NODE", "/opt/node"), ("BSLA_HTML_JSDOM", "/opt/jsdom")];
    assert_eq!(dom::resolve_needing(env(&base), &needs), Ok(None));
    let pipeline = [base[0], base[1], ("CI", "true")];
    let error = dom::resolve_needing(env(&pipeline), &needs).unwrap_err();
    assert!(error.contains("missing BSLA_GFM_MARKED:"), "{error}");
    let complete = [
        base[0],
        base[1],
        ("CI", "true"),
        ("BSLA_GFM_MARKED", "/opt/marked.js"),
    ];
    assert_eq!(
        dom::resolve_needing(env(&complete), &needs),
        Ok(Some(OsString::from("/opt/node")))
    );
}

#[test]
fn a_node_only_check_needs_no_jsdom() {
    let node = [("CI", "true"), ("BSLA_HTML_NODE", "/opt/node")];
    assert_eq!(
        dom::resolve_needing(env(&node), &[]),
        Ok(Some(OsString::from("/opt/node")))
    );
    let error = dom::resolve_needing(env(&[("CI", "true")]), &[]).unwrap_err();
    assert!(error.contains("missing BSLA_HTML_NODE:"), "{error}");
}

#[test]
fn skips_are_appended_to_the_log_one_name_per_line() {
    let directory = tempfile::tempdir().unwrap();
    let log = directory.path().join("skips.log");
    dom::record_skip(&log, "first_test");
    dom::record_skip(&log, "second_test");
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "first_test\nsecond_test\n"
    );
}

/// Run the actual jsdom helper in a child process.
#[test]
#[ignore = "Probe run by the environment test in a child process"]
fn probe_node_with_jsdom() {
    if std::env::var_os("BSLA_DOM_PROBE").is_none() {
        return;
    }
    println!("PROBE {:?}", dom::node_with_jsdom("probe"));
}

/// Run the actual marked helper in a child process.
#[test]
#[ignore = "Probe run by the environment test in a child process"]
fn probe_node_with_jsdom_and_marked() {
    if std::env::var_os("BSLA_DOM_PROBE").is_none() {
        return;
    }
    println!("PROBE {:?}", dom::node_with_jsdom_and_marked("probe"));
}

/// Run the probe in this test binary with the supplied environment.
fn run_probe(env: &[(&str, &str)], log: Option<&Path>) -> Output {
    run_named_probe("probe_node_with_jsdom", env, log)
}

/// Run a named probe with the supplied environment.
fn run_named_probe(probe: &str, env: &[(&str, &str)], log: Option<&Path>) -> Output {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--ignored", "--exact", probe, "--nocapture"])
        .env("BSLA_DOM_PROBE", "1")
        .env_remove("CI")
        .env_remove("BSLA_HTML_NODE")
        .env_remove("BSLA_HTML_JSDOM")
        .env_remove("BSLA_GFM_MARKED")
        .env_remove("BSLA_HTML_DOM_SKIP")
        .env_remove("BSLA_HTML_SKIP_LOG")
        .envs(env.iter().copied());
    if let Some(log) = log {
        command.env("BSLA_HTML_SKIP_LOG", log);
    }
    command.output().unwrap()
}

#[test]
fn the_real_function_fails_in_a_pipeline_and_skips_with_a_log_entry_outside_it() {
    let directory = tempfile::tempdir().unwrap();
    let log = directory.path().join("skips.log");

    let pipeline = run_probe(&[("CI", "true")], Some(&log));
    assert!(!pipeline.status.success());
    let stderr = String::from_utf8_lossy(&pipeline.stderr);
    assert!(stderr.contains("probe: in CI"), "{stderr}");
    assert!(
        stderr.contains("missing BSLA_HTML_NODE and BSLA_HTML_JSDOM"),
        "{stderr}"
    );
    assert!(!log.exists(), "CI failures must not log a skip");

    let local = run_probe(&[], Some(&log));
    assert!(
        local.status.success(),
        "{}",
        String::from_utf8_lossy(&local.stderr)
    );
    assert!(String::from_utf8_lossy(&local.stdout).contains("PROBE None"));
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "probe\n");

    let without_log = run_probe(&[], None);
    assert!(without_log.status.success());

    // Node.js alone is insufficient. Log a local skip if jsdom is missing.
    let node_only = run_probe(&[("BSLA_HTML_NODE", "/opt/node")], Some(&log));
    assert!(
        node_only.status.success(),
        "{}",
        String::from_utf8_lossy(&node_only.stderr)
    );
    assert!(String::from_utf8_lossy(&node_only.stdout).contains("PROBE None"));
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "probe\nprobe\n");
    // Name only the missing dependency.
    let stderr = String::from_utf8_lossy(&node_only.stderr);
    assert!(
        stderr.contains("Skipping probe: missing BSLA_HTML_JSDOM\n"),
        "{stderr}"
    );
    assert!(!stderr.contains("BSLA_HTML_NODE"), "{stderr}");

    let ready = run_probe(
        &[
            ("CI", "true"),
            ("BSLA_HTML_NODE", "/opt/node"),
            ("BSLA_HTML_JSDOM", "/opt/jsdom"),
        ],
        Some(&log),
    );
    assert!(
        ready.status.success(),
        "{}",
        String::from_utf8_lossy(&ready.stderr)
    );
    assert!(String::from_utf8_lossy(&ready.stdout).contains("PROBE Some(\"/opt/node\")"));
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "probe\nprobe\n",
        "a complete environment must not log a skip"
    );
}

/// Missing marked must fail CI and produce a visible, logged skip locally.
#[test]
fn the_real_marked_check_fails_in_a_pipeline_without_marked_and_skips_with_a_log_entry_outside_it() {
    let directory = tempfile::tempdir().unwrap();
    let log = directory.path().join("skips.log");
    let probe = "probe_node_with_jsdom_and_marked";
    let node_and_jsdom = [("BSLA_HTML_NODE", "/opt/node"), ("BSLA_HTML_JSDOM", "/opt/jsdom")];

    let pipeline = run_named_probe(
        probe,
        &[node_and_jsdom[0], node_and_jsdom[1], ("CI", "true")],
        Some(&log),
    );
    assert!(!pipeline.status.success());
    let stderr = String::from_utf8_lossy(&pipeline.stderr);
    assert!(stderr.contains("probe: in CI"), "{stderr}");
    assert!(stderr.contains("missing BSLA_GFM_MARKED:"), "{stderr}");
    assert!(!log.exists(), "CI failures must not log a skip");

    let local = run_named_probe(probe, &node_and_jsdom, Some(&log));
    assert!(
        local.status.success(),
        "{}",
        String::from_utf8_lossy(&local.stderr)
    );
    assert!(String::from_utf8_lossy(&local.stdout).contains("PROBE None"));
    let stderr = String::from_utf8_lossy(&local.stderr);
    assert!(
        stderr.contains("Skipping probe: missing BSLA_GFM_MARKED\n"),
        "{stderr}"
    );
    assert!(!stderr.contains("BSLA_HTML_NODE"), "{stderr}");
    let nothing = run_named_probe(probe, &[], None);
    let stderr = String::from_utf8_lossy(&nothing.stderr);
    assert!(
        stderr.contains("Skipping probe: missing BSLA_HTML_NODE and BSLA_HTML_JSDOM and BSLA_GFM_MARKED\n"),
        "{stderr}"
    );
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "probe\n");

    let ready = run_named_probe(
        probe,
        &[
            node_and_jsdom[0],
            node_and_jsdom[1],
            ("CI", "true"),
            ("BSLA_GFM_MARKED", "/opt/marked.js"),
        ],
        Some(&log),
    );
    assert!(
        ready.status.success(),
        "{}",
        String::from_utf8_lossy(&ready.stderr)
    );
    assert!(String::from_utf8_lossy(&ready.stdout).contains("PROBE Some(\"/opt/node\")"));
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "probe\n",
        "a complete environment must not log a skip"
    );
}

/// A separate skip in the markup test would hide missing marked in CI.
#[test]
fn the_marked_check_of_the_comment_takes_its_environment_from_the_helper_that_requires_marked() {
    let source = include_str!("comment_polish.rs");
    let body = source
        .split_once("fn coverage_gfm_preserves_code_text_and_table_cells()")
        .unwrap()
        .1;
    assert!(
        body.contains("dom::node_with_jsdom_and_marked(test)"),
        "the markup check must require marked via the environment helper"
    );
    assert!(
        !body.contains("dom::skip("),
        "a separate skip would hide the markup check in CI"
    );
}

#[test]
fn the_skip_reason_names_what_is_skipped_and_what_it_needs_for_each_kind_of_check() {
    // Each check should identify its own dependencies.
    assert_eq!(
        dom::skip_reason(&["BSLA_HTML_JSDOM"]),
        "BSLA_HTML_DOM_SKIP is set: skipping map scenario in the browser model (requires Node.js and jsdom) because the profile disables Node.js checks"
    );
    assert_eq!(
        dom::skip_reason(&["BSLA_HTML_JSDOM", "BSLA_GFM_MARKED"]),
        "BSLA_HTML_DOM_SKIP is set: skipping comment markup check with marked (requires Node.js, jsdom and marked) because the profile disables Node.js checks"
    );
    assert_eq!(
        dom::skip_reason(&["BSL_LS_JAR"]),
        "BSLA_HTML_DOM_SKIP is set: skipping non-map check (requires Node.js and BSL Language Server (BSL_LS_JAR)) because the profile disables all Node.js checks, even those without jsdom"
    );
}

#[test]
fn the_pipeline_error_names_the_kind_of_the_check_that_cannot_be_skipped_silently() {
    let node = [("CI", "true"), ("BSLA_HTML_NODE", "/opt/node")];
    let error = dom::resolve_needing(env(&node), &["BSL_LS_JAR"]).unwrap_err();
    assert!(
        error.contains("missing BSL_LS_JAR: cannot silently skip non-map check"),
        "{error}"
    );
    let error = resolve(env(&node)).unwrap_err();
    assert!(
        error.contains("missing BSLA_HTML_JSDOM: cannot silently skip map scenario in the browser model"),
        "{error}"
    );
}

#[test]
fn the_real_function_skips_with_a_visible_line_and_a_log_entry_when_the_skip_variable_is_set_in_a_pipeline() {
    let directory = tempfile::tempdir().unwrap();
    let log = directory.path().join("skips.log");
    let skipped = run_probe(&[("CI", "true"), ("BSLA_HTML_DOM_SKIP", "1")], Some(&log));
    assert!(
        skipped.status.success(),
        "{}",
        String::from_utf8_lossy(&skipped.stderr)
    );
    assert!(String::from_utf8_lossy(&skipped.stdout).contains("PROBE None"));
    let stderr = String::from_utf8_lossy(&skipped.stderr);
    assert!(
        stderr.contains("Skipping probe: BSLA_HTML_DOM_SKIP is set"),
        "{stderr}"
    );
    // Print the full reason on one line.
    assert!(
        stderr.contains(&format!(
            "Skipping probe: {}\n",
            dom::skip_reason(&["BSLA_HTML_JSDOM"])
        )),
        "{stderr}"
    );
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "probe\n");
}
