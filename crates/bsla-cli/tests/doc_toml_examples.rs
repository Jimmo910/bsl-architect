//! Load every TOML example in the README, settings reference and guide with the analyzer's loader.
//!
//! Each block becomes a separate bsl-architect.toml file. Errors identify the document, line and key.
//! Blocks marked as built-in defaults must match Settings::default() and list every key in each
//! section they cover. Together the settings reference blocks must cover all nonempty sections.
#![allow(clippy::panic)]

use bsla_core::{Settings, fs};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const DEFAULTS_MARK: &str = "# Built-in defaults";

#[derive(Debug)]
struct Block {
    /// One-based document line where the block contents begin.
    first_line: usize,
    lines: Vec<String>,
}

impl Block {
    fn text(&self) -> String {
        self.lines.iter().map(|line| format!("{line}\n")).collect()
    }

    fn is_defaults(&self) -> bool {
        self.lines
            .first()
            .is_some_and(|line| line.starts_with(DEFAULTS_MARK))
    }

    /// Sections in document order, with header and key line numbers. An empty name denotes the root.
    fn sections(&self) -> Vec<(String, usize, BTreeMap<String, usize>)> {
        let mut result = vec![(String::new(), self.first_line, BTreeMap::new())];
        for (offset, line) in self.lines.iter().enumerate() {
            let number = self.first_line + offset;
            let trimmed = line.trim();
            if let Some(header) = header(trimmed) {
                result.push((header, number, BTreeMap::new()));
            } else if let Some(key) = assigned_key(trimmed)
                && let Some((_, _, keys)) = result.last_mut()
            {
                keys.entry(key).or_insert(number);
            }
        }
        result
    }
}

fn header(trimmed: &str) -> Option<String> {
    let inner = trimmed.strip_prefix('[')?.strip_suffix(']')?;
    Some(inner.trim_matches(['[', ']']).trim().to_string())
}

fn assigned_key(trimmed: &str) -> Option<String> {
    let end = trimmed
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .unwrap_or(trimmed.len());
    let (key, rest) = trimmed.split_at(end);
    (!key.is_empty() && rest.trim_start().starts_with('=')).then(|| key.to_string())
}

/// Extract TOML blocks and report the opening line of any unclosed fence, regardless of language.
fn toml_blocks(label: &str, document: &str) -> Result<Vec<Block>, String> {
    let mut blocks = vec![];
    let mut open: Option<(usize, usize, bool)> = None;
    let mut current = vec![];
    for (index, line) in document.lines().enumerate() {
        let number = index + 1;
        let trimmed = line.trim_start();
        let fence = trimmed.chars().take_while(|c| *c == '`').count();
        match open {
            None if fence >= 3 => {
                let info = trimmed[fence..].trim();
                open = Some((number, fence, info.eq_ignore_ascii_case("toml")));
                current.clear();
            }
            None => {}
            Some((start, width, is_toml)) => {
                if fence >= width && trimmed[fence..].trim().is_empty() {
                    if is_toml {
                        blocks.push(Block {
                            first_line: start + 1,
                            lines: std::mem::take(&mut current),
                        });
                    }
                    open = None;
                } else {
                    current.push(line.to_string());
                }
            }
        }
    }
    match open {
        Some((start, _, _)) => Err(format!("{label}, line {start}: unclosed code block")),
        None => Ok(blocks),
    }
}

/// Locate a loader error by assignment or section header. For TOML syntax errors, use the parser line.
fn located_line(block: &Block, key: &str, reason: &str) -> usize {
    if key.starts_with('<') {
        let line = reason
            .split("line ")
            .nth(1)
            .and_then(|tail| tail.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|digits| digits.parse::<usize>().ok());
        return line.map_or(block.first_line, |line| block.first_line + line - 1);
    }
    let path: String = key.split('[').next().unwrap_or(key).to_string();
    let field = path.rsplit('.').next().unwrap_or(&path).to_string();
    for (section, line, keys) in block.sections() {
        if section == path {
            return line;
        }
        let inside = (section.is_empty() && !path.contains('.')) || path.starts_with(&format!("{section}."));
        if inside && let Some(line) = keys.get(&field) {
            return *line;
        }
    }
    block.first_line
}

/// Isolate writes by test, document and line so parallel tests never share a file in target/tmp.
fn scratch(label: &str, line: usize) -> PathBuf {
    let test = std::thread::current().name().unwrap_or("main").to_string();
    let name: String = format!("{test}-{label}")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("doc-toml-examples")
        .join(format!("{name}-{line}"))
}

/// Collect default keys representable in TOML. Null means the key is absent.
fn default_sections() -> BTreeMap<String, Vec<(String, serde_json::Value)>> {
    let Ok(serde_json::Value::Object(root)) = serde_json::to_value(Settings::default()) else {
        panic!("Settings::default() does not serialize to an object");
    };
    root.into_iter()
        .filter_map(|(name, value)| {
            let serde_json::Value::Object(fields) = value else {
                return None;
            };
            let name = if name == "thresholds_test" {
                "thresholds.test".to_string()
            } else {
                name
            };
            let fields = fields.into_iter().filter(|(_, value)| !value.is_null()).collect();
            Some((name, fields))
        })
        .collect()
}

fn is_empty_value(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Array(items) => items.is_empty(),
        serde_json::Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

/// Return all errors and the sections covered by default blocks.
fn check_document(label: &str, document: &str) -> (Vec<String>, BTreeSet<String>) {
    let blocks = match toml_blocks(label, document) {
        Ok(blocks) => blocks,
        Err(error) => return (vec![error], BTreeSet::new()),
    };
    let defaults = default_sections();
    let mut errors = vec![];
    let mut covered = BTreeSet::new();
    for block in &blocks {
        let directory = scratch(label, block.first_line);
        if let Err(error) = fs::write_text(directory.join("bsl-architect.toml"), &block.text()) {
            errors.push(format!("{label}, line {}: {error:#}", block.first_line));
            continue;
        }
        let loaded = match bsla_rules::load(&directory, None) {
            Ok(loaded) => loaded,
            Err(error) => {
                let line = located_line(block, &error.key, &error.reason);
                errors.push(format!(
                    "{label}, line {line}: key {}: {}",
                    error.key, error.reason
                ));
                continue;
            }
        };
        if !block.is_defaults() {
            continue;
        }
        for deviation in &loaded.deviations {
            let line = located_line(block, &deviation.key, "");
            errors.push(format!(
                "{label}, line {line}: key {}: value {} instead of default {}",
                deviation.key, deviation.value, deviation.default
            ));
        }
        for (section, line, keys) in block.sections() {
            let Some(fields) = defaults.get(&section) else {
                continue;
            };
            covered.insert(section.clone());
            for (field, _) in fields {
                if !keys.contains_key(field) {
                    errors.push(format!(
                        "{label}, line {line}: default section [{section}] omits key {field}"
                    ));
                }
            }
        }
    }
    (errors, covered)
}

fn document(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(relative);
    fs::read_text(&path).unwrap_or_else(|error| panic!("{relative}: {error:#}"))
}

#[test]
fn every_toml_block_in_the_readme_settings_reference_and_guide_loads_with_the_analyzer_settings_loader() {
    let mut errors = vec![];
    for label in ["README.md", "docs/SETTINGS.md", "docs/GUIDE.md"] {
        errors.extend(check_document(label, &document(label)).0);
    }
    assert_eq!(errors, Vec::<String>::new());
}

#[test]
fn settings_reference_default_blocks_name_every_key_of_every_nonempty_default_section() {
    let (errors, covered) = check_document("docs/SETTINGS.md", &document("docs/SETTINGS.md"));
    assert_eq!(errors, Vec::<String>::new());
    // Empty sections such as architecture have no entries by default.
    let required: BTreeSet<String> = default_sections()
        .into_iter()
        .filter(|(_, fields)| fields.iter().any(|(_, value)| !is_empty_value(value)))
        .map(|(name, _)| name)
        .collect();
    let missing: Vec<_> = required.difference(&covered).cloned().collect();
    assert_eq!(missing, Vec::<String>::new());
    // Require explicit coverage of these sections even if their defaults change.
    for section in [
        "thresholds",
        "thresholds.test",
        "history",
        "boundaries",
        "usage",
        "components",
        "lsp",
        "rules",
    ] {
        assert!(
            covered.contains(section),
            "docs/SETTINGS.md: missing defaults block for section [{section}]"
        );
    }
}

#[test]
fn unknown_key_and_wrong_value_name_the_document_line_and_the_key() {
    let document = "Example.\n\n```toml\n[components]\nmin_objects = 4\nunknown_key = 1\n```\n\nAnother example.\n\n```toml\n[history]\nmonths = \"twelve\"\n```\n";
    let (errors, _) = check_document("synthetic-keys.md", document);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert_eq!(
        errors[0],
        "synthetic-keys.md, line 6: key components.unknown_key: unknown key"
    );
    assert!(
        errors[1].starts_with("synthetic-keys.md, line 13: key history.months: "),
        "{}",
        errors[1]
    );
}

#[test]
fn key_fragment_without_its_section_and_broken_toml_are_rejected_with_their_lines() {
    let document = "```toml\n# fragment without a section\nsuggest_min_objects = 5\n```\n\n```toml\n[components]\nmin_objects = 4\n[usage\n```\n";
    let (errors, _) = check_document("synthetic-fragment.md", document);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(
        errors[0].starts_with("synthetic-fragment.md, line 3: key suggest_min_objects: "),
        "{}",
        errors[0]
    );
    assert!(
        errors[1].starts_with("synthetic-fragment.md, line 9: key <TOML>: "),
        "{}",
        errors[1]
    );
}

#[test]
fn defaults_block_with_changed_or_missing_key_is_rejected() {
    let document = "```toml\n# Built-in defaults: example\n[usage]\nmin_exports = 9\nmin_callers = 3\nexclude = []\n```\n\n```toml\n# Built-in defaults: incomplete section\n[usage]\nmin_exports = 8\nmin_callers = 3\n```\n";
    let (errors, covered) = check_document("synthetic-defaults.md", document);
    assert_eq!(
        errors,
        vec![
            "synthetic-defaults.md, line 4: key usage.min_exports: value 9 instead of default 8".to_string(),
            "synthetic-defaults.md, line 11: default section [usage] omits key exclude".to_string(),
        ]
    );
    assert_eq!(covered, BTreeSet::from(["usage".to_string()]));
}

#[test]
fn unclosed_code_block_is_an_error_and_other_languages_are_not_loaded() {
    let (errors, _) = check_document(
        "synthetic-open.md",
        "```sh\nls\n```\n\n```toml\n[usage]\nmin_exports = 8\n",
    );
    assert_eq!(
        errors,
        vec!["synthetic-open.md, line 5: unclosed code block".to_string()]
    );
    let (errors, _) = check_document("synthetic-sh.md", "```sh\nunknown_key = 1\n```\n");
    assert_eq!(errors, Vec::<String>::new());
}
