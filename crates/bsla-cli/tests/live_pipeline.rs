#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Exercise the pipeline with a live server and temporary Git repositories.
mod common;
use bsla_core::fs;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/common-module-call/head/Рабочий")
}
fn copy_tree(source: &Path, target: &Path) {
    for entry in std::fs::read_dir(fs::extended(source)).unwrap() {
        let entry = entry.unwrap();
        let path = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &path);
        } else {
            fs::write_text(path, &fs::read_text(entry.path()).unwrap()).unwrap();
        }
    }
}
fn invoke_raw(root: &Path, artifacts: &Path, command: &str, args: &[&str]) -> (Vec<u8>, String) {
    let out = tempfile::tempdir_in(artifacts).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
        .arg(command)
        .arg("--repo")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .arg("--cache-dir")
        .arg(artifacts.join("cache"))
        .args(args)
        .env("TMPDIR", artifacts)
        .env("TMP", artifacts)
        .env("TEMP", artifacts)
        .env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA")
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(matches!(output.status.code(), Some(0 | 74)), "{stderr}");
    let bytes = std::fs::read(fs::extended(out.path().join("architecture.json"))).unwrap();
    (bytes, stderr)
}
fn invoke(root: &Path, artifacts: &Path, command: &str, args: &[&str]) -> (Value, String) {
    let (bytes, stderr) = invoke_raw(root, artifacts, command, args);
    (serde_json::from_slice(&bytes).unwrap(), stderr)
}
fn modules(report: &Value, side: &str) -> Vec<String> {
    report[side]["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["key"].as_str().unwrap().to_owned())
        .collect()
}
fn init(root: &Path) {
    std::fs::create_dir_all(root).unwrap();
    common::git(root, &["init", "--initial-branch=main", "--template="]);
}
fn commit(root: &Path) -> String {
    common::git(root, &["add", "--all"]);
    common::git(
        root,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "core.hooksPath=",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-m",
            "Тест",
        ],
    );
    common::git(root, &["rev-parse", "HEAD"]).trim().into()
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn deleted_project_bypasses_warm_and_cold_cache_without_poisoning_commit() {
    for warm in [true, false] {
        let repo = common::Repo::new();
        copy_tree(&fixture(), &repo.dir.path().join("А"));
        copy_tree(&fixture(), &repo.dir.path().join("Б"));
        repo.commit();
        let artifacts = tempfile::tempdir().unwrap();
        if warm {
            invoke(repo.dir.path(), artifacts.path(), "analyze", &[]);
        }
        // Move outside the working tree to simulate deletion while keeping the files.
        std::fs::rename(repo.dir.path().join("Б"), artifacts.path().join("Б")).unwrap();
        let (dirty, log) = invoke(repo.dir.path(), artifacts.path(), "analyze", &[]);
        assert_eq!(dirty["head"]["revision"]["dirty"], true);
        assert_eq!(
            modules(&dirty, "head"),
            ["А:CommonModule.Вызовы", "А:CommonModule.Сервис"]
        );
        assert!(!log.contains("head: cache"), "{log}");
        std::fs::rename(artifacts.path().join("Б"), repo.dir.path().join("Б")).unwrap();
        let (clean, log) = invoke(repo.dir.path(), artifacts.path(), "analyze", &[]);
        assert_eq!(clean["head"]["revision"]["dirty"], false);
        assert_eq!(
            modules(&clean, "head"),
            [
                "А:CommonModule.Вызовы",
                "А:CommonModule.Сервис",
                "Б:CommonModule.Вызовы",
                "Б:CommonModule.Сервис"
            ]
        );
        assert_eq!(log.contains("head: cache"), warm);
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn root_project_keeps_test_role_in_export_and_role_partitions_cache() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("yaxunit");
    init(&root);
    copy_tree(&fixture(), &root);
    commit(&root);
    let artifacts = tempfile::tempdir().unwrap();
    let (diff, _) = invoke(&root, artifacts.path(), "diff", &["--base", "HEAD", "--no-cache"]);
    assert_eq!(diff["head"]["projects"][0]["role"], "test");
    assert_eq!(diff["base"]["projects"], diff["head"]["projects"]);
    assert_eq!(diff["base"]["modules"], diff["head"]["modules"]);
    invoke(&root, artifacts.path(), "analyze", &[]);
    let production = home.path().join("Рабочий");
    std::fs::rename(&root, &production).unwrap();
    let (report, log) = invoke(&production, artifacts.path(), "analyze", &[]);
    assert_eq!(report["head"]["projects"][0]["role"], "production");
    assert_eq!(report["head"]["modules"][0]["role"], "production");
    assert!(!log.contains("head: cache"));
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn first_and_last_project_and_project_mask_are_valid_diff_sides() {
    let repo = common::Repo::new();
    let empty = repo.commit();
    copy_tree(&fixture(), &repo.dir.path().join("Новый"));
    let project = repo.commit();
    let artifacts = tempfile::tempdir().unwrap();
    let (added, _) = invoke(
        repo.dir.path(),
        artifacts.path(),
        "diff",
        &["--base", &empty, "--project", "Новый"],
    );
    let keys = json!(["Новый:CommonModule.Вызовы", "Новый:CommonModule.Сервис"]);
    assert_eq!(added["diff"]["modules_added"], keys);
    assert_eq!(added["base"]["projects"], json!([]));
    std::fs::rename(repo.dir.path().join("Новый"), artifacts.path().join("Новый")).unwrap();
    repo.commit();
    let (removed, _) = invoke(
        repo.dir.path(),
        artifacts.path(),
        "diff",
        &["--base", &project, "--project", "Новый"],
    );
    assert_eq!(removed["diff"]["modules_removed"], keys);
    assert_eq!(removed["head"]["projects"], json!([]));
    let out = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
        .args(["diff", "--base", &empty, "--project", "Опечатка"])
        .arg("--repo")
        .arg(repo.dir.path())
        .arg("--out")
        .arg(artifacts.path().join("invalid"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("in either revision")
    );
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn each_revision_reads_its_own_extraction_settings_from_git_and_directory() {
    let repo = common::Repo::new();
    copy_tree(&fixture(), &repo.dir.path().join("Рабочий"));
    repo.write(
        "Рабочий/src/CommonModules/Вызовы/Module.bsl",
        "Процедура Запуск() Экспорт\n Имя = \"Сервис.Обработать\";\nКонецПроцедуры\n",
    );
    repo.write("bsl-architect.toml", "[by_name]\nany_literal = false\n");
    let base = repo.commit();
    let base_dir = tempfile::tempdir().unwrap();
    copy_tree(&repo.dir.path().join("Рабочий"), &base_dir.path().join("Рабочий"));
    fs::write_text(
        base_dir.path().join("bsl-architect.toml"),
        "[by_name]\nany_literal = false\n",
    )
    .unwrap();
    let artifacts = tempfile::tempdir().unwrap();
    // Cache the base settings first, then change only the head settings.
    invoke(repo.dir.path(), artifacts.path(), "analyze", &[]);
    repo.write("bsl-architect.toml", "[by_name]\nany_literal = true\n");
    repo.commit();
    for args in [
        vec!["--base", base.as_str()],
        vec!["--base-dir", base_dir.path().to_str().unwrap()],
    ] {
        let (report, _) = invoke(repo.dir.path(), artifacts.path(), "diff", &args);
        assert_eq!(report["base"]["edges"], json!([]));
        let sites = report["diff"]["sites_added"].as_array().unwrap();
        assert_eq!(sites.len(), 1);
        assert_eq!(sites[0]["kind"], "by_name");
        assert_eq!(sites[0]["form"], "name_literal");
        assert_eq!(sites[0]["to"]["internal"]["method"], "Обработать");
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn exclusions_and_single_production_workspace_isolate_archived_metadata() {
    let root = tempfile::tempdir().unwrap();
    copy_tree(&fixture(), &root.path().join("Рабочий"));
    copy_tree(&fixture(), &root.path().join("Архив"));
    fs::write_text(
        root.path().join("bsl-architect.toml"),
        "[projects]\nexclude = [\"аРхИв/**\"]\n",
    )
    .unwrap();
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/test-project/head/yaxunit");
    copy_tree(&tests, &root.path().join("yaxunit"));
    fs::write_text(
        root.path().join("yaxunit/src/CommonModules/Проверки/Module.bsl"),
        "Процедура Запуск()\n    Сервис.Обработать();\nКонецПроцедуры\n",
    )
    .unwrap();
    let artifacts = tempfile::tempdir().unwrap();
    let (report, log) = invoke(root.path(), artifacts.path(), "analyze", &["--keep-temp"]);
    assert_eq!(
        modules(&report, "head"),
        [
            "yaxunit:CommonModule.Проверки",
            "Рабочий:CommonModule.Вызовы",
            "Рабочий:CommonModule.Сервис"
        ]
    );
    let kept = log
        .lines()
        .find_map(|s| s.strip_prefix("Kept temporary directory: "))
        .unwrap();
    for run in ["production", "tests"] {
        let config: Value = serde_json::from_str(
            &fs::read_text(
                Path::new(kept)
                    .join("server/head")
                    .join(run)
                    .join(".bsl-language-server.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let excludes = config["excludePaths"].as_array().unwrap();
        if run == "production" {
            assert_eq!(excludes, &Vec::<Value>::new());
            continue;
        }
        assert!(excludes.contains(&json!("Архив")), "{config}");
        assert!(
            excludes.contains(&json!("Архив/src/CommonModules/Сервис/Module.bsl")),
            "{config}"
        );
    }
    let edges = report["head"]["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 3);
    for edge in edges {
        assert_eq!(edge["to"]["internal"]["module"], "Рабочий:CommonModule.Сервис");
    }
    // Workspace isolation prevents conflicting production references.
    for edge in edges
        .iter()
        .filter(|e| e["from_module"] == "Рабочий:CommonModule.Вызовы")
    {
        assert_eq!(edge["source"], "both");
    }
    // The test run skips the conflicting target and the production run cannot see yaxunit. Exactly one
    // built-in edge lacks LSP confirmation.
    let actual: Vec<_> = report["head"]["discrepancies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["file"].clone(),
                d["line"].clone(),
                d["kind"].clone(),
                d["explained"].clone(),
            )
        })
        .collect();
    let explained = vec![(
        json!("yaxunit/src/CommonModules/Проверки/Module.bsl"),
        json!(2),
        json!("own_only"),
        json!("test-collision"),
    )];
    assert_eq!(actual, explained);
    assert_eq!(report["summary"]["discrepancies_unexplained"], 0);
    eprintln!("Excluded project collision: {actual:?}");
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn nested_project_metadata_and_diagnostics_do_not_belong_to_selected_root() {
    let root = tempfile::tempdir().unwrap();
    copy_tree(&fixture(), root.path());
    let nested = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/metadata-refs/head/Рабочий");
    copy_tree(&nested, &root.path().join("yaxunit"));
    fs::write_text(
        root.path().join("yaxunit/src/Configuration/Configuration.mdo"),
        "<сломано",
    )
    .unwrap();
    let artifacts = tempfile::tempdir().unwrap();
    let (report, _) = invoke(root.path(), artifacts.path(), "analyze", &["--project", "."]);
    assert_eq!(report["head"]["unparsed"], json!([]));
    assert_eq!(
        modules(&report, "head"),
        [".:CommonModule.Вызовы", ".:CommonModule.Сервис"]
    );
    assert_eq!(report["head"]["edges"].as_array().unwrap().len(), 2);
    copy_tree(&nested, &root.path().join("yaxunit"));
    let event = root
        .path()
        .join("yaxunit/src/EventSubscriptions/Подписка/Подписка.mdo");
    let text = fs::read_text(&event).unwrap();
    assert!(text.contains("<handler>CommonModule.Сервис.Событие</handler>"));
    fs::write_text(
        &event,
        &text.replace("CommonModule.Сервис.Событие", "CommonModule.Сервис.Обработать"),
    )
    .unwrap();
    let (report, _) = invoke(root.path(), artifacts.path(), "analyze", &["--project", "."]);
    assert_eq!(report["head"]["edges"].as_array().unwrap().len(), 2);
    assert_eq!(report["head"]["unparsed"], json!([]));
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn malformed_configuration_stays_a_file_finding_and_summary_counts_files() {
    let root = tempfile::tempdir().unwrap();
    copy_tree(&fixture(), &root.path().join("Рабочий"));
    fs::write_text(
        root.path().join("Рабочий/src/Configuration/Configuration.mdo"),
        "<сломано",
    )
    .unwrap();
    let artifacts = tempfile::tempdir().unwrap();
    let (report, _) = invoke(root.path(), artifacts.path(), "analyze", &[]);
    assert_eq!(report["head"]["projects"], json!([]));
    let diagnostics = report["head"]["unparsed"].as_array().unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|u| u["file"] == "Рабочий/src/Configuration/Configuration.mdo")
    );
    assert!(
        report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["rule"] == "unparsed-file")
    );
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/unparsed-file/head");
    let (report, _) = invoke(&source, artifacts.path(), "analyze", &[]);
    assert_eq!(report["head"]["unparsed"].as_array().unwrap().len(), 2);
    assert_eq!(report["head"]["unparsed"][0]["line"], 5);
    assert_eq!(report["head"]["unparsed"][1]["line"], 6);
    assert_eq!(report["summary"]["unparsed"], 1);
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn analyze_and_diff_without_out_write_the_complete_default_artifacts() {
    let root = tempfile::tempdir().unwrap();
    copy_tree(&fixture(), &root.path().join("Рабочий"));
    for command in ["analyze", "diff"] {
        let artifacts = tempfile::tempdir().unwrap();
        let mut process = Command::new(env!("CARGO_BIN_EXE_bsl-architect"));
        process
            .arg(command)
            .arg("--repo")
            .arg(root.path())
            .arg("--no-cache")
            .current_dir(artifacts.path());
        if command == "diff" {
            process.arg("--base-dir").arg(root.path());
        }
        let output = process.output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        for file in [
            "architecture.json",
            "architecture.html",
            "mr-comment.md",
            "timings.json",
        ] {
            assert!(
                artifacts.path().join("bsl-architect-out").join(file).is_file(),
                "{file}"
            );
        }
        let report: Value = serde_json::from_str(
            &fs::read_text(artifacts.path().join("bsl-architect-out/architecture.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(report["summary"]["edges"], 2);
        assert_eq!(report["head"]["edges"][0]["line"], 2);
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn adopted_module_collision_keeps_production_edges_both_for_one_and_four_jobs() {
    let root = tempfile::tempdir().unwrap();
    copy_tree(&fixture(), &root.path().join("Рабочий"));
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/test-project/head/yaxunit");
    copy_tree(&tests, &root.path().join("yaxunit"));
    for project in ["Рабочий", "yaxunit"] {
        let module = root.path().join(project).join("src/CommonModules/Сервис");
        copy_tree(&fixture().join("src/CommonModules/Сервис"), &module);
        let mdo = module.join("Сервис.mdo");
        let text = fs::read_text(&mdo).unwrap().replace(
            "<name>Сервис</name>",
            "<name>Сервис</name><objectBelonging>Adopted</objectBelonging>",
        );
        assert!(text.contains("<objectBelonging>Adopted</objectBelonging>"));
        fs::write_text(&mdo, &text).unwrap();
    }
    fs::write_text(
        root.path().join("yaxunit/src/CommonModules/Проверки/Module.bsl"),
        "Процедура Проверить()\n Сервис.Обработать();\nКонецПроцедуры\n",
    )
    .unwrap();
    let artifacts = tempfile::tempdir().unwrap();
    let mut first = None;
    for jobs in ["1", "4"] {
        let (bytes, _) = invoke_raw(
            root.path(),
            artifacts.path(),
            "diff",
            &[
                "--base-dir",
                root.path().to_str().unwrap(),
                "--no-cache",
                "--lsp-jobs",
                jobs,
            ],
        );
        let report: Value = serde_json::from_slice(&bytes).unwrap();
        for side in ["head", "base"] {
            let edges = report[side]["edges"].as_array().unwrap();
            assert_eq!(edges.len(), 3);
            let production: Vec<_> = edges
                .iter()
                .filter(|e| e["from_module"] == "Рабочий:CommonModule.Вызовы")
                .collect();
            assert_eq!(production.len(), 2);
            for (edge, line) in production.iter().zip([2, 7]) {
                assert_eq!(edge["source"], "both");
                assert_eq!(edge["line"], line);
                assert_eq!(edge["to"]["internal"]["module"], "Рабочий:CommonModule.Сервис");
            }
            assert_eq!(
                report[side]["discrepancies"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|d| d["explained"].is_null())
                    .count(),
                0
            );
        }
        if let Some(first) = &first {
            assert_eq!(&bytes, first);
        } else {
            first = Some(bytes);
        }
    }
}

#[cfg(unix)]
#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn pipeline_panic_returns_one_with_last_line_reason_and_no_server_process() {
    use std::os::unix::fs::PermissionsExt;
    let artifacts = tempfile::tempdir().unwrap();
    let wrapper = artifacts.path().join("java-wrapper");
    let pids = artifacts.path().join("server-pids");
    fs::write_text(&wrapper, "#!/bin/sh\ncase \"$*\" in *lsp) printf '%s\\n' \"$$\" >> \"$BSLA_TEST_PIDS\" ;; esac\nexec java \"$@\"\n").unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
        .args(["query", "*", "--no-cache", "--lsp-jobs", "4", "--java"])
        .arg(&wrapper)
        .arg("--repo")
        .arg(fixture())
        .env("BSLA_TEST_PIDS", &pids)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Printing query results to closed stdout panics inside the pipeline.
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr
            .lines()
            .last()
            .unwrap()
            .starts_with("Exit code: 1 - analyzer panic:"),
        "{stderr}"
    );
    let pids = fs::read_text(pids).unwrap();
    assert_eq!(pids.lines().count(), 1);
    for pid in pids.lines() {
        assert!(
            !Command::new("/bin/kill")
                .args(["-0", pid])
                .output()
                .unwrap()
                .status
                .success(),
            "Server {pid} survived the panic"
        );
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn four_lsp_runs_preserve_json_bytes_and_record_each_run_duration() {
    let root = tempfile::tempdir().unwrap();
    copy_tree(&fixture(), &root.path().join("Рабочий"));
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/test-project/head/yaxunit");
    copy_tree(&tests, &root.path().join("yaxunit"));
    // A second production project without modules exercises the shared root.
    let config = fs::read_text(fixture().join("src/Configuration/Configuration.mdo"))
        .unwrap()
        .replace("<commonModules>CommonModule.Вызовы</commonModules>", "")
        .replace("<commonModules>CommonModule.Сервис</commonModules>", "")
        .replace("МиниРасширение", "ДругоеРасширение")
        .replace(
            "8a49087f-6093-4ca7-8330-9884f64b7a9f",
            "da49087f-6093-4ca7-8330-9884f64b7a9f",
        );
    fs::write_text(
        root.path().join("Другой/src/Configuration/Configuration.mdo"),
        &config,
    )
    .unwrap();
    let mut first = None;
    for jobs in ["1", "4"] {
        let out = tempfile::tempdir().unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .args(["diff", "--no-cache", "--lsp-jobs", jobs, "--repo"])
            .arg(root.path())
            .arg("--base-dir")
            .arg(root.path())
            .arg("--out")
            .arg(out.path())
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let bytes = std::fs::read(fs::extended(out.path().join("architecture.json"))).unwrap();
        let report: Value = serde_json::from_slice(&bytes).unwrap();
        for side in ["head", "base"] {
            assert_eq!(report[side]["projects"].as_array().unwrap().len(), 3);
            let edges = report[side]["edges"].as_array().unwrap();
            assert_eq!(edges.len(), 5);
            for edge in edges {
                assert_eq!(edge["source"], "both");
                assert_eq!(edge["to"]["internal"]["module"], "Рабочий:CommonModule.Сервис");
            }
            assert_eq!(report[side]["discrepancies"], json!([]));
        }
        let timings: Value =
            serde_json::from_str(&fs::read_text(out.path().join("timings.json")).unwrap()).unwrap();
        let total = timings["total"].as_f64().unwrap();
        for side in ["head", "base"] {
            for run in ["production", "tests"] {
                let duration = timings[format!("{side}.lsp.{run}")].as_f64().unwrap();
                assert!(duration > 0.0 && duration <= total);
            }
        }
        if let Some(first) = &first {
            assert_eq!(&bytes, first);
        } else {
            first = Some(bytes);
        }
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn query_views_blocking_project_without_rules_findings_or_mr_comment() {
    let repo = common::Repo::new();
    copy_tree(&fixture(), &repo.dir.path().join("Рабочий"));
    repo.write(
        "bsl-architect.toml",
        "[thresholds]\nmodule_lines = 1\n[rules]\nmodule-size = \"block\"\n",
    );
    repo.commit();
    let artifacts = tempfile::tempdir().unwrap();
    // Analyzing the same project triggers the blocking rule.
    let analyze = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
        .args(["analyze", "--mode", "block", "--repo"])
        .arg(repo.dir.path())
        .arg("--out")
        .arg(artifacts.path().join("analyze"))
        .output()
        .unwrap();
    assert_eq!(analyze.status.code(), Some(1));
    let checked: Value =
        serde_json::from_str(&fs::read_text(artifacts.path().join("analyze/architecture.json")).unwrap())
            .unwrap();
    assert!(
        checked["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["rule"] == "module-size" && f["level"] == "block")
    );
    for (i, mask) in ["Сервис", "НетТакогоМодуля"].iter().enumerate() {
        let out = artifacts.path().join(format!("query{i}"));
        let output = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .args(["query", mask, "--format", "json", "--mode", "block", "--repo"])
            .arg(repo.dir.path())
            .arg("--out")
            .arg(&out)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let log = String::from_utf8(output.stderr).unwrap();
        assert!(!log.contains("Findings:"), "{log}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["findings"], json!([]));
        assert_eq!(report["summary"]["exit_code"], 0);
        assert_eq!(
            report["query"]["roots"].as_array().unwrap().len(),
            if i == 0 { 1 } else { 0 }
        );
        assert!(!out.join("mr-comment.md").exists());
        assert_eq!(
            serde_json::from_str::<Value>(&fs::read_text(out.join("architecture.json")).unwrap()).unwrap(),
            report
        );
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn split_topics_and_similarity_survive_warm_cache_while_report_sketches_are_empty() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-split-module");
    let repo = common::Repo::new();
    copy_tree(&root.join("base/Рабочий"), &repo.dir.path().join("Рабочий"));
    let base = repo.commit();
    let artifacts = tempfile::tempdir().unwrap();
    std::fs::rename(
        repo.dir.path().join("Рабочий"),
        artifacts.path().join("old-project"),
    )
    .unwrap();
    copy_tree(&root.join("head/Рабочий"), &repo.dir.path().join("Рабочий"));
    repo.commit();
    let (uncached, _) = invoke_raw(
        repo.dir.path(),
        artifacts.path(),
        "diff",
        &["--base", &base, "--no-cache"],
    );
    let (cold, log) = invoke_raw(repo.dir.path(), artifacts.path(), "diff", &["--base", &base]);
    assert!(!log.contains("head: cache") && !log.contains("base: cache"));
    let (warm, log) = invoke_raw(repo.dir.path(), artifacts.path(), "diff", &["--base", &base]);
    assert!(
        log.contains("head: cache") && log.contains("base: cache"),
        "{log}"
    );
    assert_eq!(uncached, cold);
    assert_eq!(cold, warm);
    let report: Value = serde_json::from_slice(&warm).unwrap();
    let moved: Vec<_> = report["diff"]["methods_moved"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["basis"] == "similarity")
        .map(|m| (m["method"].clone(), m["to_method"].clone()))
        .collect();
    assert_eq!(moved, [(json!("Последний"), json!("Хвост"))]);
    for side in ["base", "head"] {
        for method in report[side]["modules"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|m| m["methods"].as_array().unwrap())
        {
            assert_eq!(method["body_sketch"], json!([]));
        }
    }
    for name in ["Арифметика", "Коллекции", "Текст"] {
        let metric = report["head_metrics"]["modules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["module"] == format!("Рабочий:CommonModule.{name}"))
            .unwrap();
        assert_eq!(metric["topic_source"], "split");
        assert_eq!(metric["topic_count"], 1);
        assert_eq!(
            metric["topics"],
            json!([{"name": name, "source": "split", "methods": match name { "Арифметика" => vec!["Разность", "Сумма"], "Коллекции" => vec!["Первый", "Хвост"], _ => vec!["ДлинаКода", "СтрокаКода"] }}])
        );
        assert_eq!(metric["lcom4"], 2);
    }
    assert_eq!(
        report["base_metrics"]["modules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["module"] == "Рабочий:CommonModule.Донор")
            .unwrap()["topic_count"],
        3
    );
    assert_eq!(
        report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["rule"] == "topics")
            .count(),
        0
    );
    let (analyze, _) = invoke(repo.dir.path(), artifacts.path(), "analyze", &[]);
    let arithmetic = analyze["head_metrics"]["modules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["module"] == "Рабочий:CommonModule.Арифметика")
        .unwrap();
    assert_eq!(arithmetic["topic_source"], "lcom4");
    assert_eq!(arithmetic["topic_count"], 2);
    // Both cache entries retain the original sketches even after the report is cleared.
    let mut cached_revisions = 0;
    for entry in std::fs::read_dir(artifacts.path().join("cache")).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == "history" {
            continue;
        }
        let generation = fs::read_text(entry.path().join("current")).unwrap();
        let own: Value =
            serde_json::from_str(&fs::read_text(entry.path().join(generation).join("own.json")).unwrap())
                .unwrap();
        let sketches: usize = own["value"]["modules"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|m| m["methods"].as_array().unwrap())
            .map(|m| m["body_sketch"].as_array().unwrap().len())
            .sum();
        assert!(sketches >= 6, "{own}");
        cached_revisions += 1;
    }
    assert_eq!(cached_revisions, 2);
    let history_records: Vec<Value> = std::fs::read_dir(artifacts.path().join("cache/history"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
        .map(|path| serde_json::from_str(&fs::read_text(path).unwrap()).unwrap())
        .collect();
    assert_eq!(history_records.len(), 1);
    assert_eq!(
        history_records[0]["history"]["head"],
        analyze["head"]["revision"]["sha"]
    );
}
