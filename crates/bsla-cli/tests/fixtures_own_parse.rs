#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Check fixtures with the built-in parser without Java or BSL LS.
//!
//! Use the same settings, model and extraction steps as the CLI before it starts BSL LS. Compare the head
//! tree with each expected*.json file using the live test's rules for unparsed entries. Compare only the
//! keys listed in the fixture, collapse duplicates and require no entries for an empty array. The live
//! report covers only the head. Errors unique to BSL LS would appear as missing here and would need
//! separate handling. Both errors in unparsed-file come from the built-in parser.
use bsla_core::{UnparsedFile, fs};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

/// Combine extraction errors for model module files with model metadata errors as the CLI does.
fn own_unparsed(head: &Path) -> Result<Vec<UnparsedFile>, String> {
    let settings = bsla_rules::load(head, None)
        .map_err(|error| format!("settings: {error}"))?
        .settings;
    let model = bsla_model::load(head, &settings);
    let mut unparsed = bsla_bsl::extract(head, &model, &settings).unparsed;
    let sources: BTreeSet<&str> = model
        .objects
        .iter()
        .flat_map(|object| &object.module_files)
        .map(|file| file.path.as_str())
        .collect();
    unparsed.retain(|error| sources.contains(error.file.as_str()));
    unparsed.extend(model.unparsed.iter().cloned());
    unparsed.sort();
    unparsed.dedup();
    Ok(unparsed)
}

fn describe(entry: &UnparsedFile) -> String {
    format!(
        "file {}, line {}, reason \"{}\"",
        entry.file,
        entry.line.map_or_else(|| "-".to_owned(), |line| line.to_string()),
        entry.reason
    )
}

/// Report one line per difference between expected and actual unparsed entries.
fn unparsed_mismatches(expected: &Value, actual: &[UnparsedFile]) -> Vec<String> {
    let wanted = expected.as_array().cloned().unwrap_or_default();
    let keys: BTreeSet<&str> = wanted
        .iter()
        .filter_map(Value::as_object)
        .flat_map(|entry| entry.keys().map(String::as_str))
        .collect();
    let project = |entry: &UnparsedFile| {
        let full = json!({"file": entry.file, "line": entry.line, "reason": entry.reason});
        if keys.is_empty() {
            return full;
        }
        Value::Object(
            keys.iter()
                .map(|key| ((*key).to_owned(), full[*key].clone()))
                .collect(),
        )
    };
    let expected_set: BTreeSet<String> = wanted.iter().map(Value::to_string).collect();
    let actual_set: BTreeSet<String> = actual.iter().map(|entry| project(entry).to_string()).collect();
    let mut result = Vec::new();
    for entry in actual {
        if !expected_set.contains(&project(entry).to_string()) {
            result.push(format!("unexpected parser entry: {}", describe(entry)));
        }
    }
    for entry in &expected_set {
        if !actual_set.contains(entry) {
            result.push(format!("missing expected entry: {entry}"));
        }
    }
    result
}

fn fixture_directories() -> Vec<PathBuf> {
    let mut directories: Vec<_> = std::fs::read_dir(fs::extended(fixtures_root()))
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .map(|entry| entry.path())
        .collect();
    directories.sort();
    directories
}

fn expectation_files(directory: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(fs::extended(directory))
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            entry.file_type().unwrap().is_file() && name.starts_with("expected") && name.ends_with(".json")
        })
        .map(|entry| entry.path())
        .collect();
    files.sort();
    files
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn every_fixture_head_unparsed_matches_expectations_without_bsl_ls() {
    let mut checked = 0;
    let mut failures = Vec::new();
    for directory in fixture_directories() {
        let expectations = expectation_files(&directory);
        if expectations.is_empty() {
            continue;
        }
        let fixture = name_of(&directory);
        let actual = match own_unparsed(&directory.join("head")) {
            Ok(actual) => actual,
            Err(error) => {
                failures.push(format!("{fixture}: built-in parser failed on head: {error}"));
                continue;
            }
        };
        for file in expectations {
            let expected: Value = serde_json::from_str(&fs::read_text(&file).unwrap()).unwrap();
            // As in the live test, skip comparison when the section is absent.
            let Some(section) = expected.get("unparsed") else {
                continue;
            };
            checked += 1;
            failures.extend(
                unparsed_mismatches(section, &actual)
                    .into_iter()
                    .map(|message| format!("{fixture}/{}: {message}", name_of(&file))),
            );
        }
    }
    assert!(
        checked > 0,
        "No fixture expectations in fixtures/ contain an unparsed section"
    );
    assert_eq!(
        failures,
        Vec::<String>::new(),
        "Fixture parsing differs from the expected unparsed section"
    );
}

fn copy_tree(source: &Path, target: &Path) {
    for entry in std::fs::read_dir(fs::extended(source)).unwrap() {
        let entry = entry.unwrap();
        let destination = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &destination);
        } else {
            fs::write_text(&destination, &fs::read_text(entry.path()).unwrap()).unwrap();
        }
    }
}

fn replace_in_bsl_files(directory: &Path, from: &str, to: &str) -> usize {
    let mut changed = 0;
    for entry in std::fs::read_dir(fs::extended(directory)).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            changed += replace_in_bsl_files(&path, from, to);
        } else if path.extension().is_some_and(|extension| extension == "bsl") {
            let text = fs::read_text(&path).unwrap();
            if text.contains(from) {
                fs::write_text(&path, &text.replace(from, to)).unwrap();
                changed += 1;
            }
        }
    }
    changed
}

#[test]
fn guard_reports_reserved_word_method_name_in_adopted_callers_fixture() {
    // Use a reserved BSL statement as a method name in a fixture copy. Leave the working tree untouched.
    let fixture = fixtures_root().join("quality-adopted-callers");
    let temp = tempfile::tempdir().unwrap();
    let head = temp.path().join("head");
    copy_tree(&fixture.join("head"), &head);
    assert_eq!(
        own_unparsed(&head),
        Ok(vec![]),
        "The corrected fixture parses without errors"
    );
    assert_eq!(replace_in_bsl_files(&head, "Запустить", "Выполнить"), 5);
    let unparsed = own_unparsed(&head).unwrap();
    let mut expected: Vec<_> = [
        ("П_ЗаплатыА", 2),
        ("П_ЗаплатыБ", 2),
        ("П_ЗаплатыВ", 2),
        ("Первый", 5),
        ("Второй", 5),
    ]
    .into_iter()
    .flat_map(|(module, end)| {
        let file = format!("Рабочий/src/CommonModules/{module}/Module.bsl");
        [
            (file.clone(), 1, "Expected a method name"),
            (file, end, "Method end without a declaration"),
        ]
    })
    .map(|(file, line, reason)| UnparsedFile {
        file,
        line: Some(line),
        reason: reason.to_owned(),
    })
    .collect();
    expected.sort();
    assert_eq!(unparsed, expected);
    let section: Value =
        serde_json::from_str(&fs::read_text(fixture.join("expected.json")).unwrap()).unwrap();
    let messages = unparsed_mismatches(&section["unparsed"], &unparsed);
    assert_eq!(
        messages,
        unparsed
            .iter()
            .map(|entry| format!("unexpected parser entry: {}", describe(entry)))
            .collect::<Vec<_>>()
    );
    assert!(
        messages.contains(
            &"unexpected parser entry: file Рабочий/src/CommonModules/Первый/Module.bsl, line 1, reason \"Expected a method name\"".to_owned()
        )
    );
}

fn entry(file: &str, line: Option<u32>, reason: &str) -> UnparsedFile {
    UnparsedFile {
        file: file.into(),
        line,
        reason: reason.into(),
    }
}

#[test]
fn mismatches_follow_live_comparison_keys_set_semantics_and_name_the_record() {
    let broken = entry("А/Module.bsl", Some(5), "reason");
    // An empty array rejects every entry. The message identifies the file, line and reason.
    assert_eq!(
        unparsed_mismatches(&json!([]), std::slice::from_ref(&broken)),
        ["unexpected parser entry: file А/Module.bsl, line 5, reason \"reason\""]
    );
    assert_eq!(unparsed_mismatches(&json!([]), &[]), Vec::<String>::new());
    // Compare only expected keys. Ignore reasons if the expected entries omit them.
    let wanted = json!([{"file": "А/Module.bsl", "line": 5}]);
    assert_eq!(
        unparsed_mismatches(&wanted, std::slice::from_ref(&broken)),
        Vec::<String>::new()
    );
    // Collapse duplicates as in the live test.
    assert_eq!(
        unparsed_mismatches(
            &wanted,
            &[broken.clone(), entry("А/Module.bsl", Some(5), "other")]
        ),
        Vec::<String>::new()
    );
    // A different line produces one unexpected entry and one missing entry.
    assert_eq!(
        unparsed_mismatches(&wanted, &[entry("А/Module.bsl", Some(6), "reason")]),
        [
            "unexpected parser entry: file А/Module.bsl, line 6, reason \"reason\"".to_owned(),
            "missing expected entry: {\"file\":\"А/Module.bsl\",\"line\":5}".to_owned()
        ]
    );
    // The parser did not produce an expected entry.
    assert_eq!(
        unparsed_mismatches(&wanted, &[]),
        ["missing expected entry: {\"file\":\"А/Module.bsl\",\"line\":5}"]
    );
}
