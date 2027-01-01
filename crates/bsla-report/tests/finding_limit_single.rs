#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Use `FINDING_TEXT_LIMIT` from `bsla-core` so findings and comments
//! always use the same truncation limit.
use std::path::{Path, PathBuf};

/// Tests in `src` use the literal limit as an independent expectation.
fn is_test_source(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name == "tests.rs" || name.ends_with("_tests.rs") || path.components().any(|c| c.as_os_str() == "tests")
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && !is_test_source(&path) {
            out.push(path);
        }
    }
}

/// Find code lines containing 600 as a whole number, ignoring comments.
fn literal_lines(text: &str) -> Vec<usize> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            let code = line.split("//").next().unwrap_or("");
            code.match_indices("600").any(|(at, _)| {
                let before = code[..at].chars().next_back();
                let after = code[at + 3..].chars().next();
                let alnum = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                // Allow an underscore before a type suffix, as in `600_usize`.
                !alnum(before) && before != Some('_') && !alnum(after)
            })
        })
        .map(|(index, _)| index + 1)
        .collect()
}

#[test]
fn the_finding_text_limit_is_not_written_as_a_number_in_the_report_crate() {
    let mut files = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    assert!(files.len() > 10, "report sources not found: {}", files.len());
    let found: Vec<String> = files
        .iter()
        .flat_map(|file| {
            let text = std::fs::read_to_string(file).unwrap();
            literal_lines(&text)
                .into_iter()
                .map(|line| format!("{}:{line}", file.display()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn literal_scan_takes_whole_numbers_in_code_only() {
    assert_eq!(
        literal_lines("let a = 600;\nlet b = 6000;\nlet c = x600;\nlet d = _600;\n"),
        vec![1]
    );
    assert_eq!(literal_lines("f(600_usize);\n"), vec![1]);
    assert_eq!(
        literal_lines("// 600 characters\nlet d = 1; // 600\n"),
        Vec::<usize>::new()
    );
}
