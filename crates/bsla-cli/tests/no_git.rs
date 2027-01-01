#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! An unknown revision warning still allows directory analysis.
mod common;

use bsla_core::fs;
use std::{path::Path, process::Command};

fn copy_tree(source: &Path, target: &Path) {
    for entry in std::fs::read_dir(fs::extended(source)).unwrap() {
        let entry = entry.unwrap();
        let destination = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &destination);
        } else {
            fs::write_text(destination, &fs::read_text(entry.path()).unwrap()).unwrap();
        }
    }
}

#[test]
#[ignore = "Requires BSL_LS_JAR and an absolute Java path in BSLA_TEST_JAVA"]
fn directory_modes_keep_exit_code_and_revision_when_git_is_unavailable() {
    let Some(java) = std::env::var_os("BSLA_TEST_JAVA") else {
        eprintln!("Skipped Git-free check: BSLA_TEST_JAVA is not set");
        return;
    };
    let Some(_) = std::env::var_os("BSL_LS_JAR") else {
        eprintln!("Skipped Git-free check: BSL_LS_JAR is not set");
        return;
    };
    assert!(Path::new(&java).is_absolute());
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/test-project/head");
    let repo = common::Repo::new();
    copy_tree(&source, repo.dir.path());
    let sha = repo.commit();
    let directory = tempfile::tempdir().unwrap();
    copy_tree(&source, directory.path());
    let artifacts = tempfile::tempdir().unwrap();
    let empty_path = artifacts.path().join("empty-path");
    std::fs::create_dir(fs::extended(&empty_path)).unwrap();
    let warning = "Git unavailable or directory outside a repository: unknown revision";
    for (root, no_git, expected_sha, warnings) in [
        (directory.path(), false, None, 1),
        (repo.dir.path(), true, None, 1),
        (repo.dir.path(), false, Some(sha.as_str()), 0),
    ] {
        for mode in ["analyze", "query", "diff"] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_bsl-architect"));
            command
                .arg(mode)
                .arg("--repo")
                .arg(root)
                .arg("--out")
                .arg(artifacts.path().join("report"))
                .arg("--java")
                .arg(&java)
                .args(["--no-cache", "--lsp-jobs", "1"])
                .env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA");
            if mode == "query" {
                command.arg("Сервис");
            }
            if mode == "diff" {
                command.arg("--base-dir").arg(directory.path());
            }
            if no_git {
                command.env("PATH", &empty_path);
            }
            let output = command.output().unwrap();
            let log = String::from_utf8(output.stderr).unwrap();
            assert_eq!(output.status.code(), Some(0), "{mode}: {log}");
            assert_eq!(log.matches(warning).count(), warnings, "{mode}: {log}");
            let report: serde_json::Value = serde_json::from_str(
                &fs::read_text(artifacts.path().join("report/architecture.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(report["head"]["revision"]["sha"], serde_json::json!(expected_sha));
            assert_eq!(report["head"]["revision"]["dirty"], expected_sha.is_none());
            assert_eq!(report["summary"]["exit_code"], 0);
        }
    }
}
