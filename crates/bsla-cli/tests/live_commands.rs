#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Exercise cache integration, project filtering, queries and Git export.
mod common;
use bsla_core::fs;
use std::{path::Path, process::Command};

fn copy_tree(source: &Path, target: &Path) {
    for entry in std::fs::read_dir(fs::extended(source)).unwrap() {
        let entry = entry.unwrap();
        let target = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::write_text(target, &fs::read_text(entry.path()).unwrap()).unwrap();
        }
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn cache_dirty_head_project_filter_query_and_git_diff() {
    assert!(std::env::var_os("BSL_LS_JAR").is_some());
    let repo = common::Repo::new();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/test-project/head");
    copy_tree(&source, repo.dir.path());
    let sha = repo.commit();
    let files_before = repo.git.files(&sha).unwrap();
    let artifacts = tempfile::tempdir().unwrap();
    let invoke = |command: &str, extra: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .arg(command)
            .arg("--repo")
            .arg(repo.dir.path())
            .arg("--out")
            .arg(artifacts.path().join("out"))
            .arg("--cache-dir")
            .arg(artifacts.path().join("cache"))
            .args(extra)
            .env("TMPDIR", artifacts.path())
            .env("TMP", artifacts.path())
            .env("TEMP", artifacts.path())
            .env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA")
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report: serde_json::Value =
            serde_json::from_str(&fs::read_text(artifacts.path().join("out/architecture.json")).unwrap())
                .unwrap();
        (
            report,
            String::from_utf8(output.stderr).unwrap(),
            String::from_utf8(output.stdout).unwrap(),
        )
    };
    let (first, log, _) = invoke("analyze", &[]);
    assert!(!log.contains("head: cache"));
    assert_eq!(first["head"]["projects"].as_array().unwrap().len(), 2);
    let (second, log, _) = invoke("analyze", &[]);
    assert!(log.contains("head: cache"));
    assert_eq!(first, second);
    let (query, log, text) = invoke("query", &["Сервис", "--direction", "callers"]);
    assert!(log.contains("head: cache"));
    assert_eq!(query["mode"], "query");
    assert!(text.contains("Callers:\nСервис\n"));
    assert!(
        text.contains("yaxunit/src/CommonModules/Проверки/Module.bsl:2"),
        "{text}"
    );
    let (query, log, text) = invoke("query", &["Сервис", "--depth", "0", "--format", "json"]);
    assert!(log.contains("head: cache"));
    assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap(), query);
    assert_eq!(query["query"]["sites"], serde_json::json!([]));
    let (filtered, log, _) = invoke("analyze", &["--project", "раб*", "--keep-temp"]);
    assert!(!log.contains("head: cache"));
    assert_eq!(
        filtered["head"]["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Рабочий"]
    );
    assert!(log.contains("Kept temporary directory:"));
    // Keep the directory inside artifacts for its owner to clean up after the test.
    let kept = log
        .lines()
        .find_map(|line| line.strip_prefix("Kept temporary directory: "))
        .unwrap();
    assert!(Path::new(kept).is_dir());
    assert!(!kept.starts_with(r"\\?\"), "{kept}");
    assert!(
        std::fs::canonicalize(kept)
            .unwrap()
            .starts_with(std::fs::canonicalize(artifacts.path()).unwrap()),
        "{kept}"
    );
    let (diff, log, _) = invoke("diff", &["--base", &sha]);
    assert!(log.contains("head: cache"));
    assert!(log.contains("base: cache"));
    assert_eq!(diff["base"]["revision"]["sha"], sha);
    assert_eq!(diff["diff"]["modules_added"], serde_json::json!([]));
    assert_eq!(diff["diff"]["sites_added"], serde_json::json!([]));
    let (_, log, _) = invoke("analyze", &["--no-cache"]);
    assert!(!log.contains("head: cache"));
    let module = repo
        .dir
        .path()
        .join("Рабочий/src/CommonModules/Сервис/Module.bsl");
    let original = fs::read_text(&module).unwrap();
    fs::write_text(&module, &format!("{original}\n// Проверка изменённого дерева\n")).unwrap();
    let (dirty, log, _) = invoke("analyze", &[]);
    assert_eq!(dirty["head"]["revision"]["dirty"], true);
    assert!(!log.contains("head: cache"));
    fs::write_text(&module, &original).unwrap();
    let (restored, log, _) = invoke("analyze", &[]);
    assert_eq!(restored, first);
    assert!(log.contains("head: cache"));
    assert_eq!(repo.git.files(&sha).unwrap(), files_before);
    assert!(!repo.git.is_dirty(&repo.projects()).unwrap());
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn unchanged_crlf_worktree_against_lf_head_has_no_changes() {
    let repo = common::Repo::new();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/test-project/head");
    copy_tree(&source, repo.dir.path());
    common::git(repo.dir.path(), &["config", "core.autocrlf", "true"]);
    repo.write(".gitattributes", "*.bsl text eol=crlf\n");
    let path = "Рабочий/src/CommonModules/Сервис/Module.bsl";
    let text =
        "Функция Обработать() Экспорт\nТекст = \"ВЫБРАТЬ\n|1\";\nВозврат Строка(\nТекст);\nКонецФункции\n";
    repo.write(path, &text.replace('\n', "\r\n"));
    repo.commit();
    assert_eq!(
        common::git(repo.dir.path(), &["show", &format!("HEAD:{path}")]),
        text
    );
    assert_eq!(
        fs::read_text(repo.dir.path().join(path)).unwrap(),
        text.replace('\n', "\r\n")
    );
    assert_eq!(common::git(repo.dir.path(), &["status", "--porcelain"]), "");
    let artifacts = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
        .args(["diff", "--base", "HEAD", "--no-cache", "--repo"])
        .arg(repo.dir.path())
        .arg("--out")
        .arg(artifacts.path())
        .arg("--cache-dir")
        .arg(artifacts.path().join("cache"))
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_str(&fs::read_text(artifacts.path().join("architecture.json")).unwrap()).unwrap();
    assert_eq!(report["diff"]["modules_changed"], serde_json::json!([]));
    assert_eq!(report["diff"]["exports_changed"], serde_json::json!([]));
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn retained_unbound_call_prevents_callers_move_split_and_base_topics() {
    let repo = common::Repo::new();
    repo.write("Рабочий/src/Configuration/Configuration.mdo", r#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:Configuration xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="8a49087f-6093-4ca7-8330-9884f64b7a9f">
<name>Проверка</name><scriptVariant>Russian</scriptVariant>
<commonModules>CommonModule.Донор</commonModules>
<commonModules>CommonModule.Клиент</commonModules>
<commonModules>CommonModule.Назначение</commonModules>
<commonModules>CommonModule.Часть</commonModules>
</mdclass:Configuration>"#);
    for (name, uuid, text) in [
        (
            "Донор",
            "cef9e9de-9aaf-4eb1-8ef9-b93aadb0f0d2",
            "Процедура Удаляемый() Экспорт\nСообщить(1);\nКонецПроцедуры\nПроцедура Точный() Экспорт\nСообщить(2);\nКонецПроцедуры\n",
        ),
        (
            "Клиент",
            "cef9e9de-9aaf-4eb1-8ef9-b93aadb0f0d3",
            "Процедура Вызвать() Экспорт\nДонор.Удаляемый();\nКонецПроцедуры\n",
        ),
        ("Назначение", "cef9e9de-9aaf-4eb1-8ef9-b93aadb0f0d4", ""),
        ("Часть", "cef9e9de-9aaf-4eb1-8ef9-b93aadb0f0d5", ""),
    ] {
        repo.write(&format!("Рабочий/src/CommonModules/{name}/{name}.mdo"), &format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<mdclass:CommonModule xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="{uuid}"><name>{name}</name><server>true</server></mdclass:CommonModule>"#));
        repo.write(&format!("Рабочий/src/CommonModules/{name}/Module.bsl"), text);
    }
    repo.commit();
    for (name, text) in [
        ("Донор", ""),
        (
            "Клиент",
            "Процедура Вызвать() Экспорт\nДонор.Удаляемый();\nНазначение.СовсемДругоеИмя();\nКонецПроцедуры\n",
        ),
        (
            "Назначение",
            "Процедура СовсемДругоеИмя() Экспорт\nЕсли Истина Тогда\nВозврат;\nКонецЕсли;\nКонецПроцедуры\n",
        ),
        (
            "Часть",
            "Процедура Точный() Экспорт\nСообщить(2);\nКонецПроцедуры\n",
        ),
    ] {
        repo.write(&format!("Рабочий/src/CommonModules/{name}/Module.bsl"), text);
    }
    let artifacts = tempfile::tempdir().unwrap();
    // Losing the old call would yield two destinations, a split and base topics. Only one method moved
    // and the old call violates removed-call.
    for retained in [true, false] {
        if !retained {
            repo.write(
                "Рабочий/src/CommonModules/Клиент/Module.bsl",
                "Процедура Вызвать() Экспорт\nНазначение.СовсемДругоеИмя();\nКонецПроцедуры\n",
            );
        }
        let output = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .args([
                "diff",
                "--base",
                "HEAD",
                "--no-cache",
                "--mode",
                "block",
                "--repo",
            ])
            .arg(repo.dir.path())
            .arg("--out")
            .arg(artifacts.path())
            .arg("--cache-dir")
            .arg(artifacts.path().join("cache"))
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(if retained { 1 } else { 0 }),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report: serde_json::Value =
            serde_json::from_str(&fs::read_text(artifacts.path().join("architecture.json")).unwrap())
                .unwrap();
        let diff = &report["diff"];
        let moved = diff["methods_moved"].as_array().unwrap();
        assert_eq!(moved.len(), if retained { 1 } else { 2 });
        assert_eq!(
            moved.iter().filter(|m| m["basis"] == "callers").count(),
            usize::from(!retained)
        );
        assert_eq!(
            diff["modules_split"].as_array().unwrap().len(),
            usize::from(!retained)
        );
        assert_eq!(
            diff["removed_calls"],
            if retained {
                // The target is unambiguous because the method was deleted from an existing base module.
                serde_json::json!([{
                    "kind": "method", "module": "Донор", "method": "Удаляемый",
                    "target": "Рабочий:CommonModule.Донор",
                    "file": "Рабочий/src/CommonModules/Клиент/Module.bsl", "line": 2,
                    "from_module": "Рабочий:CommonModule.Клиент", "from_method": "Вызвать",
                }])
            } else {
                serde_json::json!([])
            }
        );
        let findings = report["findings"].as_array().unwrap();
        let removed: Vec<_> = findings.iter().filter(|f| f["rule"] == "removed-call").collect();
        assert_eq!(removed.len(), usize::from(retained));
        if retained {
            assert_eq!(removed[0]["level"], "block");
        }
        let donor = report["base_metrics"]["modules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["module"] == "Рабочий:CommonModule.Донор")
            .unwrap();
        assert_eq!(donor["topic_source"], if retained { "lcom4" } else { "split" });
        assert_eq!(donor["topic_count"], 2);
        let topics: Vec<_> = donor["topics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["source"].clone())
            .collect();
        assert_eq!(
            topics,
            if retained {
                serde_json::json!(["lcom4", "lcom4"])
            } else {
                serde_json::json!(["split", "split"])
            }
            .as_array()
            .unwrap()
            .clone()
        );
    }
}
