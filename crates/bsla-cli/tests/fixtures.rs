#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Check every fixture expectation with a real BSL LS.
mod common;
#[path = "../../bsla-report/tests/html_support/dom.rs"]
#[allow(dead_code)]
mod dom;
#[path = "fixtures/queue.rs"]
mod queue;
use bsla_core::fs;
use queue::{
    fixture_fail_fast, fixture_first, fixture_jobs, fixture_only, fixture_shard, parallel_cases_until,
    shard_cases,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    process::Command,
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}
fn read(path: impl AsRef<Path>) -> Value {
    serde_json::from_str(&fs::read_text(path).unwrap()).unwrap()
}
fn assert_fresh_bytes(first: &[u8], second: &Path) {
    let bytes = std::fs::read(fs::extended(second.join("architecture.json")))
        .expect("The second run must create a fresh architecture.json");
    assert_eq!(first, bytes, "JSON must match byte for byte, including the BOM");
}

fn deviation_rows(comment: &str) -> Vec<Vec<String>> {
    let mut lines = comment
        .lines()
        .skip_while(|line| line.trim_start_matches('#').trim() != "Non-default settings");
    if lines.next().is_none() {
        return vec![];
    }
    let mut table = false;
    let mut rows = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.starts_with('#') {
            break;
        }
        if !line.starts_with('|') {
            if table || !line.is_empty() {
                break;
            }
            continue;
        }
        table = true;
        let Some(inner) = line.strip_prefix('|').and_then(|s| s.strip_suffix('|')) else {
            break;
        };
        let mut cells: Vec<_> = inner.split('|').map(|s| s.trim().to_owned()).collect();
        if let Some(key) = cells.first_mut() {
            if let Some(inner) = key.strip_prefix('`').and_then(|s| s.strip_suffix('`')) {
                *key = inner.to_owned();
            }
        }
        rows.push(cells);
    }
    rows
}

fn cases() -> Vec<(String, PathBuf)> {
    let mut cases = Vec::new();
    for entry in std::fs::read_dir(fs::extended(root())).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        for file in std::fs::read_dir(entry.path()).unwrap() {
            let file = file.unwrap();
            let name = file.file_name().to_string_lossy().into_owned();
            if name.starts_with("expected") && name.ends_with(".json") {
                cases.push((
                    format!("{}/{}", entry.file_name().to_string_lossy(), name),
                    file.path(),
                ));
            }
        }
    }
    cases.sort();
    cases
}

fn canonical(value: &Value) -> Value {
    match value {
        Value::Number(number) => {
            // Compare JSON numbers by value so a metric of 0.0 matches 0.
            let text = number.to_string();
            text.strip_suffix(".0")
                .and_then(|integer| serde_json::from_str(integer).ok())
                .unwrap_or_else(|| value.clone())
        }
        Value::Array(items) => {
            let mut items: Vec<_> = items.iter().map(canonical).collect();
            items.sort_by_key(Value::to_string);
            Value::Array(items)
        }
        Value::Object(items) => Value::Object(items.iter().map(|(k, v)| (k.clone(), canonical(v))).collect()),
        _ => value.clone(),
    }
}
fn difference(section: &str, expected: &Value, actual: &Value, errors: &mut Vec<Value>) {
    let expected = canonical(expected);
    let actual = canonical(actual);
    if expected != actual {
        errors.push(json!({"section":section, "expected":expected, "actual":actual}));
    }
}
// Graph lists are sorted, but each nested module pair is directed.
fn ordered_component_value(value: &Value) -> Value {
    match value {
        Value::Number(_) => canonical(value),
        Value::Array(items) => Value::Array(items.iter().map(ordered_component_value).collect()),
        Value::Object(items) => Value::Object(
            items
                .iter()
                .map(|(key, value)| (key.clone(), ordered_component_value(value)))
                .collect(),
        ),
        _ => value.clone(),
    }
}
fn project(value: &Value, keys: &BTreeSet<String>) -> Value {
    Value::Object(keys.iter().map(|key| (key.clone(), value[key].clone())).collect())
}
fn collection(section: &str, expected: &Value, actual: Vec<Value>, unique: bool, errors: &mut Vec<Value>) {
    let expected = expected.as_array().unwrap();
    let keys: BTreeSet<String> = expected
        .iter()
        .filter_map(Value::as_object)
        .flat_map(|o| o.keys().cloned())
        .collect();
    let normalize = |v: &Value| {
        canonical(&if v.is_object() && !keys.is_empty() {
            project(v, &keys)
        } else {
            v.clone()
        })
    };
    let counts = |items: Vec<Value>| {
        let mut counts = BTreeMap::new();
        for item in items {
            let count = counts.entry(normalize(&item).to_string()).or_insert(0);
            if unique {
                *count = 1;
            } else {
                *count += 1;
            }
        }
        counts
    };
    let expected = counts(expected.clone());
    let actual = counts(actual);
    for item in expected.keys().chain(actual.keys()).collect::<BTreeSet<_>>() {
        let before = expected.get(item).copied().unwrap_or(0);
        let after = actual.get(item).copied().unwrap_or(0);
        if before != after {
            errors.push(json!({"section":section,"item":serde_json::from_str::<Value>(item).unwrap(),"expected_count":before,"actual_count":after}));
        }
    }
}
fn edge(edge: &Value, external: bool) -> Value {
    let mut item = edge.as_object().unwrap().clone();
    item.insert("from".into(), edge["from_module"].clone());
    if external {
        item.insert(
            "module".into(),
            edge["to"][if external { "external" } else { "internal" }]["module"].clone(),
        );
        item.insert(
            "method".into(),
            edge["to"][if external { "external" } else { "internal" }]["method"].clone(),
        );
    } else {
        item.insert(
            "to".into(),
            edge["to"][if external { "external" } else { "internal" }]["module"].clone(),
        );
        item.insert(
            "to_method".into(),
            edge["to"][if external { "external" } else { "internal" }]["method"].clone(),
        );
    }
    Value::Object(item)
}
fn compare(expected: &Value, report: &Value, comment: &str, exit: i32) -> Vec<Value> {
    let mut errors = Vec::new();
    for section in ["subsystems", "placements"] {
        if let Some(wanted) = expected.get(section) {
            let actual = if section == "subsystems" {
                &report["head"][section]
            } else {
                &report["head_metrics"]["components"][section]
            };
            if wanted != actual {
                errors.push(json!({"section":section,"expected":wanted,"actual":actual}));
            }
        }
    }
    if let Some(wanted) = expected.get("components_report") {
        for (field, value) in wanted.as_object().unwrap() {
            let expected = ordered_component_value(value);
            let actual = ordered_component_value(&report["head_metrics"]["components"][field]);
            if expected != actual {
                errors.push(json!({"section":format!("components_report.{field}"),"expected":expected,"actual":actual}));
            }
        }
    }
    if let Some(wanted) = expected.get("coverage") {
        difference(
            "coverage",
            wanted,
            &report["head_metrics"]["components"]["coverage"],
            &mut errors,
        );
    }
    difference("exit_code", &expected["exit_code"], &json!(exit), &mut errors);
    for (section, external) in [("edges", false), ("external_edges", true)] {
        if let Some(wanted) = expected.get(section) {
            let actual = report["head"]["edges"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| (e["to"].get("external").is_some()) == external)
                .map(|e| edge(e, external))
                .collect();
            collection(section, wanted, actual, false, &mut errors);
        }
    }
    if let Some(modules) = expected.get("methods") {
        for (module, methods) in modules.as_object().unwrap() {
            let actual = report["head"]["modules"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["key"] == *module);
            for (method, fields) in methods.as_object().unwrap() {
                let found = actual
                    .and_then(|m| m["methods"].as_array())
                    .and_then(|methods| methods.iter().find(|m| m["name"] == *method));
                if found.is_none() {
                    errors.push(json!({"section":format!("methods.{module}.{method}"),"expected":"method exists","actual":Value::Null}));
                    continue;
                }
                for (field, value) in fields.as_object().unwrap() {
                    let actual = &found.unwrap()[field];
                    // Region, parameter and range order matters.
                    if value != actual {
                        errors.push(json!({"section":format!("methods.{module}.{method}.{field}"),"expected":value,"actual":actual}));
                    }
                }
            }
        }
    }
    if let Some(modules) = expected.get("method_declarations") {
        for (module, wanted) in modules.as_object().unwrap() {
            let keys: BTreeSet<_> = wanted
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|method| method.as_object().unwrap().keys().cloned())
                .collect();
            let actual = report["head"]["modules"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["key"] == *module)
                .map_or(Value::Null, |m| {
                    Value::Array(
                        m["methods"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|method| project(method, &keys))
                            .collect(),
                    )
                });
            if *wanted != actual {
                errors.push(json!({"section":format!("method_declarations.{module}"),"expected":wanted,"actual":actual}));
            }
        }
    }
    if let Some(modules) = expected.get("data_objects") {
        for (module, wanted) in modules.as_object().unwrap() {
            let actual = report["head"]["modules"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["key"] == *module)
                .map_or(Value::Null, |m| m["data_objects"].clone());
            if *wanted != actual {
                errors.push(
                    json!({"section":format!("data_objects.{module}"),"expected":wanted,"actual":actual}),
                );
            }
        }
    }
    for section in ["metrics", "base_metrics"] {
        if let Some(modules) = expected.get(section) {
            let source = if section == "metrics" {
                "head_metrics"
            } else {
                "base_metrics"
            };
            for (module, fields) in modules.as_object().unwrap() {
                let actual = report[source]["modules"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|m| m["module"] == *module);
                for (field, value) in fields.as_object().unwrap() {
                    difference(
                        &format!("{section}.{module}.{field}"),
                        value,
                        &actual.map_or(Value::Null, |m| m[field].clone()),
                        &mut errors,
                    );
                }
            }
        }
    }
    for section in [
        "unresolved",
        "unparsed",
        "findings",
        "cycles",
        "unused_exports",
        "deviations",
    ] {
        let Some(wanted) = expected.get(section) else {
            continue;
        };
        let actual: Vec<_> = match section {
            "deviations" => report["settings"][section].as_array().unwrap().clone(),
            "findings" => report[section].as_array().unwrap().clone(),
            "cycles" => report["head_metrics"][section]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["modules"].clone())
                .collect(),
            "unused_exports" => report["head_metrics"]["modules"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|m| {
                    report["head"]["modules"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|d| d["key"] == m["module"] && d["role"] == "production")
                })
                .flat_map(|m| {
                    m[section].as_array().unwrap().iter().map(|u| {
                        let mut u = u.as_object().unwrap().clone();
                        u.insert("module".into(), m["module"].clone());
                        Value::Object(u)
                    })
                })
                .collect(),
            _ => report["head"][section].as_array().unwrap().clone(),
        };
        collection(
            section,
            wanted,
            actual,
            section == "findings"
                || section == "cycles"
                || section == "unparsed"
                || section == "unused_exports",
            &mut errors,
        );
    }
    if let Some(diff) = expected.get("diff") {
        for (field, wanted) in diff.as_object().unwrap() {
            let actual = report["diff"][field]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| {
                    if field == "sites_added" || field == "sites_removed" {
                        edge(v, v["to"].get("external").is_some())
                    } else {
                        v.clone()
                    }
                })
                .collect();
            collection(
                &format!("diff.{field}"),
                wanted,
                actual,
                !matches!(
                    field.as_str(),
                    "sites_added" | "sites_removed" | "methods_added" | "methods_changed" | "methods_renamed"
                ),
                &mut errors,
            );
        }
    }
    if let Some(parts) = expected.get("mr_comment_contains") {
        for part in parts.as_array().unwrap() {
            difference(
                &format!("comment.contains.{}", part.as_str().unwrap()),
                &json!(true),
                &json!(comment.contains(part.as_str().unwrap())),
                &mut errors,
            );
        }
    }
    if let Some(rows) = expected.get("mr_comment_deviation_rows") {
        let actual = deviation_rows(comment);
        for row in rows.as_array().unwrap() {
            let row: Vec<_> = row
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            if !actual.contains(&row) {
                difference(
                    &format!("comment.row.{}", row[0]),
                    &json!(row),
                    &json!(actual),
                    &mut errors,
                );
            }
        }
    }
    let unexplained: Vec<_> = report["head"]["discrepancies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["explained"].is_null())
        .cloned()
        .collect();
    // Every fixture must account for all differences.
    difference(
        "discrepancies_unexplained",
        &json!([]),
        &json!(unexplained),
        &mut errors,
    );
    if let Some(base) = report.get("base").filter(|b| !b.is_null()) {
        let unexplained: Vec<_> = base["discrepancies"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["explained"].is_null())
            .cloned()
            .collect();
        difference(
            "base.discrepancies_unexplained",
            &json!([]),
            &json!(unexplained),
            &mut errors,
        );
    }
    errors
}

fn run_case(id: &str, path: &Path) -> Vec<Value> {
    let expected = read(path);
    let fixture = path.parent().unwrap();
    let out = tempfile::tempdir().unwrap();
    let command = |out: &Path| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bsl-architect"));
        command
            .arg(expected["command"].as_str().unwrap())
            .arg("--repo")
            .arg(fixture.join("head"))
            .arg("--out")
            .arg(out)
            .arg("--no-cache")
            .arg("--mode")
            .arg(expected["run_mode"].as_str().unwrap_or("warn"));
        command.env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA");
        if expected["command"] == "diff" {
            command.arg("--base-dir").arg(fixture.join("base"));
        }
        command
    };
    let first = command(out.path()).args(["--lsp-jobs", "1"]).output().unwrap();
    let report_path = out.path().join("architecture.json");
    let bytes = std::fs::read(fs::extended(&report_path))
        .unwrap_or_else(|e| panic!("{id}: {e}; {}", String::from_utf8_lossy(&first.stderr)));
    let text = String::from_utf8(bytes.clone()).unwrap();
    let report: Value = serde_json::from_str(&text).unwrap();
    let schema: Value = serde_json::from_str(bsla_report::schema()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let validation: Vec<_> = validator.iter_errors(&report).map(|e| e.to_string()).collect();
    assert_eq!(validation, Vec::<String>::new(), "{id}: schema");
    let comment = fs::read_text(out.path().join("mr-comment.md")).unwrap();
    let errors = compare(&expected, &report, &comment, first.status.code().unwrap());
    let second_out = tempfile::tempdir().unwrap();
    let second = command(second_out.path())
        .args(["--lsp-jobs", "4"])
        .output()
        .unwrap();
    assert_eq!(
        first.status.code(),
        second.status.code(),
        "{id}: exit code on second run"
    );
    assert_fresh_bytes(&bytes, second_out.path());
    if let Some(directory) = std::env::var_os("BSLA_FIXTURE_RESULTS") {
        let directory = PathBuf::from(directory).join(id);
        fs::write_text(directory.join("architecture.json"), &text).unwrap();
        fs::write_text(directory.join("mr-comment.md"), &comment).unwrap();
        fs::write_text(
            directory.join("differences.json"),
            &serde_json::to_string_pretty(&errors).unwrap(),
        )
        .unwrap();
    }
    errors
}

fn run_group() {
    // Validate the shard before skipping for a missing BSL LS so invalid values fail visibly.
    let shard = fixture_shard(std::env::var_os("BSLA_FIXTURE_SHARD").as_deref())
        .unwrap_or_else(|message| panic!("{message}"));
    let Some(_) = std::env::var_os("BSL_LS_JAR") else {
        eprintln!("Skipped: live fixtures require BSL_LS_JAR");
        return;
    };
    let jobs = fixture_jobs(std::env::var_os("BSLA_FIXTURE_JOBS").as_deref())
        .unwrap_or_else(|message| panic!("{message}"));
    let fail_fast = fixture_fail_fast(std::env::var_os("BSLA_FIXTURE_FAIL_FAST").as_deref())
        .unwrap_or_else(|message| panic!("{message}"));
    let all_cases = cases();
    assert!(all_cases.len() >= 22, "Keep all existing fixture expectations");
    let expected_directories: BTreeSet<_> = std::fs::read_dir(fs::extended(root()))
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .filter(|entry| {
            std::fs::read_dir(entry.path())
                .unwrap()
                .map(Result::unwrap)
                .any(|file| {
                    let name = file.file_name();
                    let name = name.to_string_lossy();
                    file.file_type().unwrap().is_file()
                        && name.starts_with("expected")
                        && name.ends_with(".json")
                })
        })
        .map(|entry| entry.path())
        .collect();
    // Discover all fixtures in every shard to catch missing or misplaced expectations.
    let discovered_directories: BTreeSet<_> = all_cases
        .iter()
        .map(|(_, path)| path.parent().unwrap().to_path_buf())
        .collect();
    assert_eq!(
        discovered_directories, expected_directories,
        "Discover every fixtures/*/ directory containing expected*.json"
    );
    let selected = fixture_only(std::env::var_os("BSLA_FIXTURE_ONLY").as_deref(), &all_cases)
        .unwrap_or_else(|message| panic!("{message}"));
    let cases = fixture_first(
        std::env::var_os("BSLA_FIXTURE_FIRST").as_deref(),
        &shard_cases(&selected, shard),
    )
    .unwrap_or_else(|message| panic!("{message}"));
    eprintln!(
        "Fixture shard {}/{}: {} of {}",
        shard.0,
        shard.1,
        cases.len(),
        selected.len()
    );
    let expected_cases: BTreeSet<_> = cases.iter().map(|(_, path)| path.clone()).collect();
    let mut processed_cases = BTreeSet::new();
    let mut failures = Vec::new();
    // Each free worker takes the next isolated mini-project immediately.
    let results = parallel_cases_until(
        &cases,
        jobs,
        |actual: &Vec<Value>| fail_fast && !actual.is_empty(),
        |(id, path)| run_case(id, path),
    );
    let stopped_early = results.len() < cases.len();
    if stopped_early {
        eprintln!(
            "Stopped at first mismatch: processed {} of {}",
            results.len(),
            cases.len()
        );
    }
    for (index, actual) in results {
        let (id, path) = &cases[index];
        assert!(processed_cases.insert(path.clone()), "Processed {id} twice");
        eprintln!("{id}: mismatches: {}", actual.len());
        if !actual.is_empty() {
            failures.push(json!({"fixture":id,"actual":actual}));
        }
    }
    // Only a mismatch stops the queue. The final assert_eq identifies it.
    if !stopped_early {
        assert_eq!(
            processed_cases, expected_cases,
            "Process all expectations in this shard"
        );
    }
    assert_eq!(
        failures,
        Vec::<Value>::new(),
        "{}",
        serde_json::to_string_pretty(&failures).unwrap()
    );
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn fixtures_match_contracts() {
    run_group();
}

#[test]
fn comparison_detects_missing_extra_duplicate_and_changed_items() {
    assert_eq!(canonical(&json!(0)), canonical(&json!(0.0)));
    assert_ne!(canonical(&json!(1)), canonical(&json!(1.5)));
    let expected = json!([{"kind":"call","line":2}]);
    let mut errors = Vec::new();
    collection(
        "edges",
        &expected,
        vec![
            json!({"kind":"call","line":3}),
            json!({"kind":"call","line":2}),
            json!({"kind":"call","line":2}),
        ],
        false,
        &mut errors,
    );
    assert_eq!(
        errors,
        vec![
            json!({"section":"edges","item":{"kind":"call","line":2},"expected_count":1,"actual_count":2}),
            json!({"section":"edges","item":{"kind":"call","line":3},"expected_count":0,"actual_count":1})
        ]
    );
    errors.clear();
    collection("edges", &expected, vec![], false, &mut errors);
    assert_eq!(
        errors,
        vec![json!({"section":"edges","item":{"kind":"call","line":2},"expected_count":1,"actual_count":0})]
    );
}

#[test]
fn comparison_counts_duplicate_method_changes_in_diff() {
    for field in ["methods_added", "methods_changed"] {
        let item = json!({"module":"Рабочий:CommonModule.Модуль","method":"Метод"});
        let expected = json!({"exit_code":0,"diff":{field:[item]}});
        let report = json!({"head":{"discrepancies":[]},"diff":{field:[item]}});
        assert_eq!(compare(&expected, &report, "", 0), Vec::<Value>::new());
        for (items, count) in [(json!([]), 0), (json!([item, item]), 2)] {
            let mut changed = report.clone();
            changed["diff"][field] = items;
            assert_eq!(
                compare(&expected, &changed, "", 0),
                [
                    json!({"section":format!("diff.{field}"),"item":item,"expected_count":1,"actual_count":count})
                ]
            );
        }
    }
}

#[test]
fn repeatability_requires_a_new_file_and_preserves_bom_bytes() {
    let out = tempfile::tempdir().unwrap();
    assert!(std::panic::catch_unwind(|| assert_fresh_bytes(b"{}", out.path())).is_err());
    fs::write_text(out.path().join("architecture.json"), "{}").unwrap();
    assert_fresh_bytes(b"{}", out.path());
    assert!(std::panic::catch_unwind(|| assert_fresh_bytes(b"\xef\xbb\xbf{}", out.path())).is_err());
}

#[test]
fn comparison_requires_the_command_module_and_exact_metrics() {
    let module = "Рабочий:CommonCommand.Команда";
    let expected = json!({"exit_code":0,"metrics":{module:{"ce":0,"ca_files":0,"ca_sites":0,"lcom4":1}}});
    let mut report = json!({"head":{"discrepancies":[]},"head_metrics":{"modules":[{"module":module,"ce":0,"ca_files":0,"ca_sites":0,"lcom4":1}]}});
    assert_eq!(compare(&expected, &report, "", 0), Vec::<Value>::new());
    report["head_metrics"]["modules"][0]["lcom4"] = json!(2);
    assert_eq!(
        compare(&expected, &report, "", 0),
        vec![json!({"section":format!("metrics.{module}.lcom4"),"expected":1,"actual":2})]
    );
    report["head_metrics"]["modules"] = json!([]);
    let errors = compare(&expected, &report, "", 0);
    assert_eq!(errors.len(), 4);
    assert!(errors.contains(&json!({"section":format!("metrics.{module}.ce"),"expected":0,"actual":null})));
}

#[test]
fn deviations_are_cells_in_one_table_and_only_key_loses_one_backtick_pair() {
    let title = "### Non-default settings\n\n";
    assert_eq!(
        deviation_rows(&format!("{title}| `k` | 1 | 2 |\n")),
        vec![vec!["k", "1", "2"]]
    );
    assert_eq!(
        deviation_rows(&format!("{title}| ``k`` | `1` | ``2`` |\n")),
        vec![vec!["`k`", "`1`", "``2``"]]
    );
    assert_eq!(
        deviation_rows(&format!("{title}### Another section\n| k | 1 | 2 |\n")),
        Vec::<Vec<String>>::new()
    );
    assert_eq!(
        deviation_rows(&format!("{title}| a | 1 | 2 |\n\n| k | 1 | 2 |\n")),
        vec![vec!["a", "1", "2"]]
    );
}

#[test]
fn corrected_fixture_expectations_follow_the_own_graph_and_module_model() {
    use bsla_core::{LspIndex, Revision};
    for fixture in ["by-name", "unused-exports", "unparsed-file"] {
        let directory = root().join(fixture);
        let head = directory.join("head");
        let settings = bsla_rules::load(&head, None).unwrap().settings;
        let model = bsla_model::load(&head, &settings);
        let own = bsla_bsl::extract(&head, &model, &settings);
        let snapshot = bsla_graph::merge(
            own,
            &LspIndex {
                server_version: "1.1.0-rc.10".into(),
                references: BTreeMap::new(),
                symbols: BTreeMap::new(),
            },
            model.projects,
            Revision {
                sha: None,
                dirty: false,
                label: "fixture".into(),
            },
            &BTreeSet::new(),
        );
        let metrics = bsla_graph::metrics(&snapshot, &settings, &BTreeMap::new());
        let expected = read(directory.join("expected.json"));
        match fixture {
            "by-name" => {
                // A direct call and a by-name call form one connected component.
                let module = "Рабочий:CommonModule.Вызовы";
                let actual = metrics.modules.iter().find(|m| m.module.0 == module).unwrap();
                assert_eq!(actual.lcom4, 1);
                assert_eq!(expected["metrics"][module]["lcom4"], 1);
            }
            "unused-exports" => {
                // A common command has a single module, so ModuleKey omits the part.
                let module = "Рабочий:CommonCommand.Команда";
                let actual = metrics.modules.iter().find(|m| m.module.0 == module).unwrap();
                assert_eq!(
                    (actual.ce, actual.ca_files, actual.ca_sites, actual.lcom4),
                    (0, 0, 0, 1)
                );
                assert_eq!(
                    expected["metrics"][module],
                    json!({"ce":0,"ca_files":0,"ca_sites":0,"lcom4":1})
                );
            }
            "unparsed-file" => {
                // Two unclosed elements yield two reasons for the same file starting on lines 5 and 6.
                let actual: Vec<_> = snapshot
                    .unparsed
                    .iter()
                    .map(|u| json!({"file":u.file,"line":u.line}))
                    .collect();
                assert_eq!(
                    actual,
                    vec![
                        json!({"file":"Рабочий/src/CommonModules/Сломанный/Module.bsl","line":5}),
                        json!({"file":"Рабочий/src/CommonModules/Сломанный/Module.bsl","line":6})
                    ]
                );
                assert_eq!(expected["unparsed"], json!(actual));
                let findings = bsla_rules::evaluate(&bsla_rules::RuleInput {
                    history: None,
                    history_changed_modules: None,
                    head: &snapshot,
                    head_metrics: &metrics,
                    base: None,
                    diff: None,
                    settings: &settings,
                });
                let mut lines: Vec<_> = findings
                    .iter()
                    .filter(|f| f.rule == "unparsed-file")
                    .flat_map(|f| f.sites.iter().map(|s| s.line))
                    .collect();
                lines.sort();
                assert_eq!(lines, vec![5, 6]);
            }
            _ => unreachable!(),
        }
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn removed_module_head_snapshot_is_identical_in_analyze_and_diff() {
    let directory = root().join("diff-removed-module");
    let mut snapshots = Vec::new();
    for mode in ["analyze", "diff"] {
        let output_dir = tempfile::tempdir().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_bsl-architect"));
        command
            .arg(mode)
            .arg("--repo")
            .arg(directory.join("head"))
            .arg("--out")
            .arg(output_dir.path())
            .args(["--no-cache", "--lsp-jobs", "4"]);
        if mode == "diff" {
            command.arg("--base-dir").arg(directory.join("base"));
        }
        let output = command.output().unwrap();
        assert!(
            matches!(output.status.code(), Some(0 | 74)),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report = read(output_dir.path().join("architecture.json"));
        let edges = report["head"]["edges"].as_array().unwrap();
        assert_eq!(edges.len(), 3);
        assert_eq!(
            edges
                .iter()
                .filter(|e| e["to"]["external"]["module"] == "ТолькоФорма")
                .count(),
            1
        );
        if mode == "diff" {
            assert_eq!(report["diff"]["removed_calls"].as_array().unwrap().len(), 3);
        }
        snapshots.push(report["head"].clone());
    }
    assert_eq!(snapshots[0], snapshots[1]);
}

#[test]
fn subsystems_fixture_checks_composition_placements_and_every_coverage_field() {
    use bsla_core::{LspIndex, Revision};
    let directory = root().join("subsystems");
    let settings = bsla_core::Settings::default();
    let model = bsla_model::load(&directory.join("head"), &settings);
    assert_eq!(model.unparsed, vec![]);
    let own = bsla_bsl::extract(&directory.join("head"), &model, &settings);
    let lsp = LspIndex {
        server_version: "1.1.0-rc.10".into(),
        references: BTreeMap::new(),
        symbols: own
            .modules
            .iter()
            .map(|module| {
                (
                    module.key.0.clone(),
                    module.methods.iter().map(|m| m.name.clone()).collect(),
                )
            })
            .collect(),
    };
    let object_belongings = model.object_belongings();
    let mut snapshot = bsla_graph::merge(
        own,
        &lsp,
        model.projects,
        Revision {
            sha: None,
            dirty: false,
            label: "fixture".into(),
        },
        &BTreeSet::new(),
    );
    snapshot.subsystems = model.subsystems;
    snapshot.object_belongings = object_belongings;
    let metrics = bsla_graph::metrics(&snapshot, &settings, &BTreeMap::new());
    let expected = read(directory.join("expected.json"));
    let report = json!({"head":snapshot,"head_metrics":metrics,"findings":[]});
    assert_eq!(compare(&expected, &report, "", 0), Vec::<Value>::new());
    for field in expected["coverage"].as_object().unwrap().keys() {
        let mut broken = report.clone();
        broken["head_metrics"]["components"]["coverage"][field] = json!(999);
        assert_eq!(
            compare(&expected, &broken, "", 0),
            [
                json!({"section":"coverage","expected":expected["coverage"],"actual":broken["head_metrics"]["components"]["coverage"]})
            ]
        );
    }
    for (section, owner) in [("subsystems", "head"), ("placements", "head_metrics")] {
        let mut broken = report.clone();
        let actual = if owner == "head" {
            &mut broken[owner][section]
        } else {
            &mut broken[owner]["components"][section]
        };
        actual.as_array_mut().unwrap().pop();
        let errors = compare(&expected, &broken, "", 0);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0]["section"], section);
        assert_eq!(errors[0]["expected"], expected[section]);
        let mut broken = report.clone();
        let actual = if owner == "head" {
            &mut broken[owner][section]
        } else {
            &mut broken[owner]["components"][section]
        };
        actual.as_array_mut().unwrap().swap(0, 1);
        let errors = compare(&expected, &broken, "", 0);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0]["section"], section);
    }
    let mut broken = report.clone();
    broken["head_metrics"]["components"]["placements"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["components"].as_array().unwrap().len() == 2)
        .unwrap()["components"]
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    let errors = compare(&expected, &broken, "", 0);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["section"], "placements");
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn subsystems_analyze_prints_coverage_fraction_in_stderr() {
    let empty = tempfile::tempdir().unwrap();
    fs::write_text(
        empty.path().join("Рабочий/src/Configuration/Configuration.mdo"),
        "<Configuration uuid=\"empty\"><name>Рабочий</name></Configuration>",
    )
    .unwrap();
    for (repo, expected) in [
        (
            root().join("subsystems/head"),
            "Subsystems: own 5, components 4, containers 1. Objects: 8 total, in own subsystems 6/8 (75.0%), in components 4, only in containers 2, only in adopted subsystems 1, unassigned 1.",
        ),
        (
            empty.path().to_path_buf(),
            "Subsystems: own 0, components 0, containers 0. Objects: 0 total, in own subsystems 0/0 (—), in components 0, only in containers 0, only in adopted subsystems 0, unassigned 0.",
        ),
    ] {
        let out = tempfile::tempdir().unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .arg("analyze")
            .arg("--repo")
            .arg(repo)
            .arg("--out")
            .arg(out.path())
            .arg("--no-cache")
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        assert_eq!(
            stderr
                .lines()
                .filter(|line| line.starts_with("Subsystems:"))
                .collect::<Vec<_>>(),
            [expected]
        );
    }
}

#[test]
fn comparison_preserves_method_fact_order_and_requires_the_named_method() {
    let report = json!({"head":{"discrepancies":[],"modules":[{"key":"П:CommonModule.М", "methods":[{"name":"М", "regions":["Public","Тема"], "parameters":[{"name":"А"},{"name":"Б"}]}]}]}});
    let expected = json!({"exit_code":0,"methods":{"П:CommonModule.М":{"М":{"regions":["Public","Тема"],"parameters":[{"name":"А"},{"name":"Б"}]}}}});
    assert_eq!(compare(&expected, &report, "", 0), Vec::<Value>::new());
    let mut reversed = report.clone();
    reversed["head"]["modules"][0]["methods"][0]["parameters"]
        .as_array_mut()
        .unwrap()
        .reverse();
    let errors = compare(&expected, &reversed, "", 0);
    assert_eq!(
        errors,
        [
            json!({"section":"methods.П:CommonModule.М.М.parameters","expected":[{"name":"А"},{"name":"Б"}],"actual":[{"name":"Б"},{"name":"А"}]})
        ]
    );
    reversed = report.clone();
    reversed["head"]["modules"][0]["methods"][0]["regions"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(
        compare(&expected, &reversed, "", 0),
        [
            json!({"section":"methods.П:CommonModule.М.М.regions","expected":["Public","Тема"],"actual":["Тема","Public"]})
        ]
    );
    reversed["head"]["modules"][0]["methods"][0]["name"] = json!("Другой");
    assert_eq!(
        compare(&expected, &reversed, "", 0),
        [json!({"section":"methods.П:CommonModule.М.М","expected":"method exists","actual":null})]
    );
}

#[test]
fn comparison_requires_complete_ordered_data_objects_for_the_named_module() {
    let expected =
        json!({"exit_code":0,"data_objects":{"П:CommonModule.М":["Catalog.Товары","Document.Заказ"]}});
    let report = json!({"head":{"discrepancies":[],"modules":[{"key":"П:CommonModule.М","data_objects":["Catalog.Товары","Document.Заказ"]}]}});
    assert_eq!(compare(&expected, &report, "", 0), Vec::<Value>::new());
    for actual in [
        json!([]),
        json!(["Catalog.Товары"]),
        json!(["Document.Заказ", "Catalog.Товары"]),
        json!(["Catalog.Товары", "Document.Заказ", "Document.Лишний"]),
    ] {
        let mut changed = report.clone();
        changed["head"]["modules"][0]["data_objects"] = actual.clone();
        assert_eq!(
            compare(&expected, &changed, "", 0),
            [
                json!({"section":"data_objects.П:CommonModule.М","expected":["Catalog.Товары","Document.Заказ"],"actual":actual})
            ]
        );
    }
    let mut missing = report;
    missing["head"]["modules"] = json!([]);
    assert_eq!(
        compare(&expected, &missing, "", 0),
        [
            json!({"section":"data_objects.П:CommonModule.М","expected":["Catalog.Товары","Document.Заказ"],"actual":null})
        ]
    );
}

#[test]
fn comparison_preserves_multiplicity_of_new_diff_method_lists() {
    for field in ["methods_added", "methods_changed"] {
        let item = if field == "methods_added" {
            json!({"module":"Рабочий:CommonModule.А","method":"Итог"})
        } else {
            json!({"module":"Рабочий:CommonModule.А","method":"Итог","base_module":"Рабочий:CommonModule.А","base_method":"Итог"})
        };
        let expected = json!({"exit_code":0,"diff":{field:[item.clone(), item.clone()]}});
        let mut report = json!({"head":{"discrepancies":[]},"diff":{field:[item.clone(), item.clone()]}});
        assert_eq!(compare(&expected, &report, "", 0), Vec::<Value>::new());
        for (count, entries) in [(1, vec![item.clone()]), (3, vec![item.clone(); 3])] {
            report["diff"][field] = json!(entries);
            assert_eq!(
                compare(&expected, &report, "", 0),
                vec![
                    json!({"section":format!("diff.{field}"),"item":item,"expected_count":2,"actual_count":count})
                ]
            );
        }
    }
}

#[test]
fn conditional_declarations_fixture_preserves_positions_and_second_body_change() {
    use bsla_core::*;
    let settings = Settings::default();
    let snapshot = |side: &str| {
        let directory = root().join("diff-conditional-methods").join(side);
        let model = bsla_model::load(&directory, &settings);
        assert_eq!(model.unparsed, vec![]);
        let own = bsla_bsl::extract(&directory, &model, &settings);
        assert_eq!(own.unparsed, vec![]);
        bsla_graph::merge(
            own,
            &LspIndex {
                server_version: "recorded".into(),
                references: BTreeMap::new(),
                symbols: BTreeMap::new(),
            },
            model.projects,
            Revision {
                label: side.into(),
                ..Default::default()
            },
            &BTreeSet::new(),
        )
    };
    let base = snapshot("base");
    let head = snapshot("head");
    let key = ModuleKey("Рабочий:CommonModule.Расчёты".into());
    let old = base.modules.iter().find(|m| m.key == key).unwrap();
    let new = head.modules.iter().find(|m| m.key == key).unwrap();
    assert_eq!(
        old.methods
            .iter()
            .map(|m| (&*m.name, m.line_start))
            .collect::<Vec<_>>(),
        vec![("Итог", 2), ("Итог", 6)]
    );
    assert_eq!(
        new.methods
            .iter()
            .map(|m| (&*m.name, m.line_start))
            .collect::<Vec<_>>(),
        vec![("Итог", 2), ("Итог", 6)]
    );
    assert_eq!(old.methods[0].body_hash, new.methods[0].body_hash);
    assert_ne!(old.methods[1].body_hash, new.methods[1].body_hash);
    let query = bsla_graph::query(&head, &["Расчёты.Итог".into()], Direction::Callees, 1);
    assert_eq!(
        query
            .sites
            .iter()
            .map(|edge| (&*edge.file, edge.line, &edge.to))
            .collect::<Vec<_>>(),
        vec![
            (
                "Рабочий/src/CommonModules/Расчёты/Module.bsl",
                3,
                &Target::Internal {
                    module: ModuleKey("Рабочий:CommonModule.Сервис".into()),
                    method: "Сервер".into()
                }
            ),
            (
                "Рабочий/src/CommonModules/Расчёты/Module.bsl",
                7,
                &Target::Internal {
                    module: ModuleKey("Рабочий:CommonModule.Сервис".into()),
                    method: "Клиент".into()
                }
            ),
        ]
    );
    let matched = bsla_diff::match_revisions(&base, &head, &[]);
    let pairs: Vec<_> = matched
        .methods_matched
        .iter()
        .filter(|m| m.head_module == key)
        .map(|m| (m.base_index, m.head_index))
        .collect();
    assert_eq!(pairs, vec![(0, 0), (1, 1)]);
    let result = bsla_diff::diff_with_match(
        &matched,
        &base,
        &GraphMetrics::default(),
        &head,
        &GraphMetrics::default(),
        &[],
    );
    assert_eq!(result.methods_added, vec![]);
    let mut expected_change = MethodChange {
        module: key.clone(),
        method: "Итог".into(),
        base_module: key,
        base_method: "Итог".into(),
        ..Default::default()
    };
    // The second conditional branch declares the name on line 6 in both revisions.
    expected_change.line = 6;
    expected_change.base_line = 6;
    assert_eq!(result.methods_changed, vec![expected_change]);
}

#[test]
fn comparison_requires_every_conditional_declaration_in_text_order() {
    let key = "Рабочий:CommonModule.Расчёты";
    let declarations = json!([{"name":"Итог","line_start":2},{"name":"Итог","line_start":6}]);
    let expected = json!({"exit_code":0,"method_declarations":{key:declarations}});
    let mut report = json!({"head":{"modules":[{"key":key,"methods":declarations}],"discrepancies":[]}});
    assert_eq!(compare(&expected, &report, "", 0), Vec::<Value>::new());
    report["head"]["modules"][0]["methods"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(
        compare(&expected, &report, "", 0),
        vec![json!({
            "section":format!("method_declarations.{key}"),
            "expected":declarations,
            "actual":[{"name":"Итог","line_start":6},{"name":"Итог","line_start":2}]
        })]
    );
    for actual in [
        json!([{"name":"Итог","line_start":2}]),
        json!([{"name":"Итог","line_start":2},{"name":"Итог","line_start":6},{"name":"Итог","line_start":6}]),
        Value::Null,
    ] {
        report["head"]["modules"][0]["methods"] = actual.clone();
        if actual.is_null() {
            report["head"]["modules"] = json!([]);
        }
        assert_eq!(
            compare(&expected, &report, "", 0),
            vec![json!({
                "section":format!("method_declarations.{key}"),
                "expected":declarations,
                "actual":actual
            })]
        );
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn conditional_methods_analyze_and_diff_are_identical_with_warm_cache() {
    let Some(_) = std::env::var_os("BSL_LS_JAR") else {
        eprintln!("Skipped live conditional method check: BSL_LS_JAR is not set");
        return;
    };
    fn copy_fixture(source: &Path, target: &Path) {
        for entry in std::fs::read_dir(fs::extended(source)).unwrap() {
            let entry = entry.unwrap();
            let dest = target.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_fixture(&entry.path(), &dest);
            } else {
                fs::write_text(dest, &fs::read_text(entry.path()).unwrap()).unwrap();
            }
        }
    }
    for (command, fixture) in [
        ("analyze", "conditional-methods"),
        ("diff", "diff-conditional-methods"),
    ] {
        let repo = common::Repo::new();
        let base = if command == "diff" {
            copy_fixture(&root().join(fixture).join("base"), repo.dir.path());
            let base = repo.commit();
            copy_fixture(&root().join(fixture).join("head"), repo.dir.path());
            repo.commit();
            base
        } else {
            copy_fixture(&root().join(fixture).join("head"), repo.dir.path());
            repo.commit();
            String::new()
        };
        let cache = tempfile::tempdir().unwrap();
        let mut first_bytes = None;
        for (jobs, no_cache, warm) in [("1", false, false), ("4", true, false), ("4", false, true)] {
            let out = tempfile::tempdir().unwrap();
            let mut invocation = Command::new(env!("CARGO_BIN_EXE_bsl-architect"));
            invocation
                .arg(command)
                .arg("--repo")
                .arg(repo.dir.path())
                .arg("--out")
                .arg(out.path())
                .arg("--cache-dir")
                .arg(cache.path())
                .args(["--lsp-jobs", jobs, "--no-history"])
                .env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA");
            if command == "diff" {
                invocation.args(["--base", &base]);
            }
            if no_cache {
                invocation.arg("--no-cache");
            }
            let output = invocation.output().unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(0), "{stderr}");
            if warm {
                assert!(stderr.contains("head: cache"), "{stderr}");
                if command == "diff" {
                    assert!(stderr.contains("base: cache"), "{stderr}");
                }
            } else {
                assert!(!stderr.contains("head: cache"), "{stderr}");
                assert!(!stderr.contains("base: cache"), "{stderr}");
            }
            let bytes = std::fs::read(fs::extended(out.path().join("architecture.json"))).unwrap();
            if let Some(first) = &first_bytes {
                assert_eq!(first, &bytes);
            } else {
                first_bytes = Some(bytes.clone());
            }
            let report: Value = serde_json::from_slice(&bytes).unwrap();
            let expected = read(root().join(fixture).join("expected.json"));
            let comment = fs::read_text(out.path().join("mr-comment.md")).unwrap();
            assert_eq!(compare(&expected, &report, &comment, 0), Vec::<Value>::new());
        }
        let mut indices = 0;
        for entry in std::fs::read_dir(cache.path()).unwrap() {
            let directory = entry.unwrap().path();
            let generation = fs::read_text(directory.join("current")).unwrap();
            let record = read(directory.join(generation).join("lsp.json"));
            let index = &record["value"];
            assert_eq!(index["symbols"]["Рабочий:CommonModule.Расчёты"], json!(["Итог"]));
            let sites = index["references"]["Рабочий:CommonModule.Расчёты#Итог"]
                .as_array()
                .unwrap();
            assert_eq!(
                sites.iter().map(|s| (&s["file"], &s["line"])).collect::<Vec<_>>(),
                vec![
                    (&json!("Рабочий/src/CommonModules/Вызовы/Module.bsl"), &json!(2)),
                    (&json!("Рабочий/src/CommonModules/Вызовы/Module.bsl"), &json!(3))
                ]
            );
            indices += 1;
        }
        assert_eq!(indices, if command == "diff" { 2 } else { 1 });
    }
}

#[test]
fn api_compat_fixture_identifies_each_export_method() {
    let expected = read(root().join("diff-api-compat/expected.json"));
    let wanted = json!({"exit_code": 0, "findings": expected["findings"]});
    let full = json!({"findings": expected["findings"], "head": {"discrepancies": []}});
    assert_eq!(compare(&wanted, &full, "", 0), Vec::<Value>::new());
    let findings = full["findings"].as_array().unwrap();
    for (index, finding) in findings
        .iter()
        .enumerate()
        .filter(|(_, f)| f["rule"] == "export-changed")
    {
        let mut incomplete = full.clone();
        incomplete["findings"].as_array_mut().unwrap().remove(index);
        let errors = compare(&wanted, &incomplete, "", 0);
        assert_eq!(errors.len(), 1, "{}", finding["message"]);
        assert_eq!(errors[0]["section"], "findings");
        assert_eq!(errors[0]["expected_count"], 1);
        assert_eq!(errors[0]["actual_count"], 0);
    }
}

#[test]
#[ignore = "Requires a live BSL LS"]
fn architecture_settings_errors_exit_one_and_name_each_record() {
    // Requires Node.js without jsdom and BSL LS. Missing dependencies fail the check unless
    // BSLA_HTML_DOM_SKIP explicitly requests a visible skip.
    let Some(node) = dom::node_needing("architecture_settings_errors", &["BSL_LS_JAR"]) else {
        return;
    };
    let output = Command::new(node)
        .arg("--test")
        .arg(root().join("components-errors.test.cjs"))
        .env("BSLA_COMPONENTS_BIN", env!("CARGO_BIN_EXE_bsl-architect"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn component_fixture_comparison_requires_counts_order_and_complete_nested_pairs() {
    let graph = json!({
        "components": [{"key":"Рабочий:А","objects":2,"modules":3,"lines":30,"ce":1,"ca":0,"instability":1}],
        "edges": [{"from":"Рабочий:А","to":"Рабочий:Б","sites":2,
            "module_pairs":[["Рабочий:CommonModule.А","Рабочий:CommonModule.Б"]],
            "interface_methods":10,"used_methods":1,"interface_modules":2,"used_modules":1}],
        "mutual": [["Рабочий:А","Рабочий:Б"]],
        "cycles": [["Рабочий:А","Рабочий:Б","Рабочий:В"]],
        "contract_violations": [{"contract":"Запрет","from":"Рабочий:CommonModule.А",
            "to":"Рабочий:CommonModule.Б","sites":[{"file":"А.bsl","line":2}]}]
    });
    let expected = json!({"exit_code":0,"components_report":graph});
    let report = json!({"head":{"discrepancies":[]},"head_metrics":{"components":graph}});
    assert_eq!(compare(&expected, &report, "", 0), Vec::<Value>::new());
    for (pointer, changed) in [
        ("/components/0/modules", json!(2)),
        ("/edges/0/used_methods", json!(2)),
        ("/edges/0/module_pairs", json!([])),
        (
            "/edges/0/module_pairs/0",
            json!(["Рабочий:CommonModule.Б", "Рабочий:CommonModule.А"]),
        ),
        ("/mutual/0", json!(["Рабочий:Б", "Рабочий:А"])),
        ("/cycles/0", json!(["Рабочий:А", "Рабочий:Б"])),
        ("/contract_violations/0/sites/0/line", json!(3)),
    ] {
        let mut broken = report.clone();
        let actual = &mut broken["head_metrics"]["components"];
        *actual.pointer_mut(pointer).unwrap() = changed;
        let field = pointer.split('/').nth(1).unwrap();
        let actual = actual[field].clone();
        assert_eq!(
            compare(&expected, &broken, "", 0),
            [json!({
                "section":format!("components_report.{field}"),
                "expected":graph[field],"actual":actual
            })]
        );
    }
    for field in graph.as_object().unwrap().keys() {
        let mut broken = report.clone();
        broken["head_metrics"]["components"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert_eq!(
            compare(&expected, &broken, "", 0),
            [json!({
                "section":format!("components_report.{field}"),"expected":graph[field],"actual":null
            })]
        );
    }
}
