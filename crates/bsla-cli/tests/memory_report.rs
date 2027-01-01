#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

use bsla_core::fs;
use std::{path::Path, process::Command};

fn assert_artifact_pair(first: &Path, second: &Path, artifact: &str) {
    let first = std::fs::read(fs::extended(first)).unwrap();
    let second = std::fs::read(fs::extended(second)).unwrap();
    assert_eq!(first, second, "{artifact}");
    for bytes in [&first, &second] {
        assert!(
            !bytes.windows(b"memory.".len()).any(|part| part == b"memory."),
            "{artifact}: internal memory keys in main report"
        );
    }
}

#[test]
#[should_panic(expected = "architecture.json")]
fn artifact_comparison_rejects_a_bom_added_to_only_one_report() {
    let temporary = tempfile::tempdir().unwrap();
    let first = temporary.path().join("first.json");
    let second = temporary.path().join("second.json");
    fs::write_text(&first, "{}\n").unwrap();
    // Write raw bytes because write_text strips the BOM.
    std::fs::write(fs::extended(&second), b"\xef\xbb\xbf{}\n").unwrap();
    assert_artifact_pair(&first, &second, "architecture.json");
}

#[test]
#[should_panic(expected = "internal memory keys in main report")]
fn artifact_comparison_rejects_an_unknown_memory_key_in_identical_reports() {
    let temporary = tempfile::tempdir().unwrap();
    let first = temporary.path().join("first.json");
    let second = temporary.path().join("second.json");
    for file in [&first, &second] {
        fs::write_text(file, "{\"memory.enabled\":true}\n").unwrap();
    }
    assert_artifact_pair(&first, &second, "architecture.json");
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn memory_measurement_is_confined_to_timings_and_reports_are_byte_identical() {
    let Some(jar) = std::env::var_os("BSL_LS_JAR").filter(|s| !s.is_empty()) else {
        eprintln!("Skipped: BSL_LS_JAR is not set");
        return;
    };
    // The CLI always measures memory. Run twice without caching on identical input.
    let temporary = tempfile::tempdir().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/method-facts/head");
    let mut timings = Vec::new();
    for pass in ["first", "second"] {
        let out = temporary.path().join(pass);
        let mut command = Command::new(env!("CARGO_BIN_EXE_bsl-architect"));
        command
            .arg("analyze")
            .arg("--repo")
            .arg(&fixture)
            .arg("--out")
            .arg(&out)
            .arg("--bsl-ls-jar")
            .arg(&jar)
            .args(["--no-cache", "--no-history"])
            .env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA");
        if let Some(java) = std::env::var_os("BSLA_TEST_JAVA").filter(|s| !s.is_empty()) {
            command.arg("--java").arg(java);
        }
        let output = command.output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = fs::read_text(out.join("timings.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        for key in [
            "memory.analyzer_peak_mb",
            "memory.lsp_peak_mb",
            "memory.total_peak_mb",
            "memory.samples",
        ] {
            assert!(value[key].as_f64().is_some_and(|v| v > 0.0), "{key}: {text}");
        }
        assert_eq!(
            String::from_utf8_lossy(&output.stderr)
                .matches("Peak memory:")
                .count(),
            1
        );
        timings.push(text);
    }
    for artifact in ["architecture.json", "architecture.html", "mr-comment.md"] {
        assert_artifact_pair(
            &temporary.path().join("first").join(artifact),
            &temporary.path().join("second").join(artifact),
            artifact,
        );
    }
    assert_ne!(timings[0], timings[1]);
}
