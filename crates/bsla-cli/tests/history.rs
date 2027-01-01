#![allow(clippy::unwrap_used, clippy::panic)]
mod common;
#[path = "../../bsla-report/examples/sample_report.rs"]
#[allow(dead_code)]
mod samples;
use bsla_cli::{
    args::{Cli, Command},
    history::{collect, summary},
};
use bsla_core::{HistoryInfo, HistorySettings, fs};
use bsla_history::ReadMode;
use clap::Parser;

#[test]
fn disabled_history_and_missing_sha_do_not_access_git_or_cache() {
    let directory = tempfile::tempdir().unwrap();
    let mut snapshot = samples::project_report().head;
    snapshot.revision.sha = None;
    let settings = HistorySettings::default();
    for (settings, disabled, base_dir, reason) in [
        (settings.clone(), true, false, "History disabled by --no-history"),
        (
            HistorySettings {
                enabled: false,
                ..settings.clone()
            },
            false,
            false,
            "History disabled by history.enabled = false",
        ),
        (
            settings.clone(),
            false,
            true,
            "History unavailable when comparing directories (--base-dir)",
        ),
        (
            settings,
            false,
            false,
            "History unavailable: revision has no SHA (git missing or outside a repository)",
        ),
    ] {
        let cache = directory.path().join("не-создавать");
        let result = collect(
            directory.path(),
            &snapshot,
            &settings,
            disabled,
            base_dir,
            Some(&cache),
        );
        assert_eq!(result.raw, None);
        assert_eq!(result.info, None);
        assert_eq!(result.note.as_deref(), Some(reason));
        assert_eq!(result.read_mode, None);
        assert!(!cache.exists());
    }
    for command in ["analyze", "diff", "query"] {
        let mut args = vec!["bsl-architect", command, "--no-history"];
        if command == "query" {
            args.push("*");
        }
        let common = match Cli::try_parse_from(args).unwrap().command {
            Command::Analyze(c) => c,
            Command::Diff(c) => c.common,
            Command::Query(c) => c.common,
            _ => panic!("Expected analyze command"),
        };
        assert!(common.no_history);
    }
}

#[test]
fn collect_uses_given_revision_and_keeps_raw_index_for_later_stages() {
    let repo = common::Repo::new();
    let mut snapshot = samples::project_report().head;
    let path = snapshot.modules[0].path.clone();
    repo.write(&path, "Процедура Обработать() Экспорт\nКонецПроцедуры\n");
    let base = commit(&repo, "2025-01-01T00:00:00Z");
    repo.write(
        &path,
        "Процедура Обработать() Экспорт\n Сообщить(1);\nКонецПроцедуры\n",
    );
    commit(&repo, "2025-01-02T00:00:00Z");
    snapshot.revision.sha = Some(base.clone());
    let cache = tempfile::tempdir().unwrap();
    let result = collect(
        repo.dir.path(),
        &snapshot,
        &HistorySettings::default(),
        false,
        false,
        Some(cache.path()),
    );
    assert_eq!(result.note, None);
    assert_eq!(result.read_mode, Some(ReadMode::Full));
    assert_eq!(result.raw.as_ref().unwrap().head, base);
    assert_eq!(result.raw.as_ref().unwrap().commits.len(), 1);
    let info = result.info.unwrap();
    assert_eq!(
        (info.head.as_str(), info.commits_total, info.commits_used),
        (base.as_str(), 1, 1)
    );
    assert_eq!(
        info.modules
            .iter()
            .find(|m| m.module == snapshot.modules[0].key)
            .unwrap()
            .commits,
        1
    );
    let cached = collect(
        repo.dir.path(),
        &snapshot,
        &HistorySettings::default(),
        false,
        false,
        Some(cache.path()),
    );
    assert_eq!(cached.read_mode, Some(ReadMode::Cached));
    assert_eq!(cached.info, Some(info));
    // None implements --no-cache. Skip both reading existing entries and writing new ones.
    let before = std::fs::read_dir(cache.path().join("history"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.is_file())
        .unwrap();
    let text = fs::read_text(before).unwrap();
    let uncached = collect(
        repo.dir.path(),
        &snapshot,
        &HistorySettings::default(),
        false,
        false,
        None,
    );
    assert_eq!(uncached.read_mode, Some(ReadMode::Full));
    let after = std::fs::read_dir(cache.path().join("history"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.is_file())
        .unwrap();
    assert_eq!(fs::read_text(after).unwrap(), text);
}

#[test]
fn history_summary_explains_window_counts_task_share_and_absence() {
    let mut info = HistoryInfo {
        head: "a".repeat(40),
        since: "2025-01-01".into(),
        until: "2026-01-01".into(),
        commits_total: 10,
        commits_used: 8,
        commits_with_task: 6,
        modules: vec![],
        ..Default::default()
    };
    assert_eq!(
        summary(Some(&info), None),
        "History: 2025-01-01 to 2026-01-01. Commits: 10 total, 8 included, 6/8 with a task number (75.0%)."
    );
    info.commits_used = 0;
    info.commits_with_task = 0;
    assert_eq!(
        summary(Some(&info), None),
        "History: 2025-01-01 to 2026-01-01. Commits: 10 total, 0 included, 0/0 with a task number (—)."
    );
    assert_eq!(summary(None, Some("shallow clone")), "History: shallow clone.");
}

fn commit(repo: &common::Repo, date: &str) -> String {
    common::git(repo.dir.path(), &["add", "--all"]);
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(repo.dir.path())
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=",
            "commit",
            "-m",
            "Test revision",
        ])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    common::git(repo.dir.path(), &["rev-parse", "HEAD"]).trim().into()
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn live_pipeline_uses_base_history_and_no_history_preserves_exit_status() {
    let repo = common::Repo::new();
    repo.write("Рабочий/src/Configuration/Configuration.mdo", "<Configuration uuid=\"config\"><name>Расширение</name><commonModules>CommonModule.Сервис</commonModules></Configuration>");
    repo.write(
        "Рабочий/src/CommonModules/Сервис/Сервис.mdo",
        "<CommonModule uuid=\"module\"><name>Сервис</name><server>true</server></CommonModule>",
    );
    let module = "Рабочий/src/CommonModules/Сервис/Module.bsl";
    repo.write(module, "Процедура Обработать() Экспорт\nКонецПроцедуры\n");
    let artifacts = tempfile::tempdir().unwrap();
    let run = |command: &str, extra: &[&str]| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .arg(command)
            .arg("--repo")
            .arg(repo.dir.path())
            .arg("--out")
            .arg(artifacts.path().join("out"))
            .arg("--cache-dir")
            .arg(artifacts.path().join("cache"))
            .arg("--lsp-jobs")
            .arg("1")
            .args(extra)
            .env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA")
            .output()
            .unwrap();
        assert!(
            matches!(output.status.code(), Some(0 | 74)),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let json = fs::read_text(artifacts.path().join("out/architecture.json")).unwrap();
        (
            json,
            String::from_utf8(output.stderr).unwrap(),
            output.status.code(),
        )
    };
    let (empty, log, _) = run("analyze", &[]);
    let empty: serde_json::Value = serde_json::from_str(&empty).unwrap();
    assert_eq!(empty["head"]["revision"]["sha"], serde_json::Value::Null);
    assert_eq!(empty["history"], serde_json::Value::Null);
    assert_eq!(
        empty["history_note"],
        "History unavailable: revision has no SHA (git missing or outside a repository)"
    );
    assert!(
        log.contains("History unavailable: revision has no SHA (git missing or outside a repository)."),
        "{log}"
    );
    let base = commit(&repo, "2025-01-01T00:00:00Z");
    let (first, log, code) = run("analyze", &[]);

    assert!(
        log.contains(
            "History: 2024-01-01 to 2025-01-01. Commits: 1 total, 1 included, 0/1 with a task number (0.0%)"
        ),
        "{log}"
    );
    let (second, _, _) = run("analyze", &[]);
    assert_history_json(&first, &base, 1, &[("Рабочий:CommonModule.Сервис", 1, 0)]);
    assert_eq!(first, second);
    let (disabled, log, disabled_code) = run("analyze", &["--no-history"]);
    let disabled: serde_json::Value = serde_json::from_str(&disabled).unwrap();
    assert_eq!(disabled["history"], serde_json::Value::Null);
    assert_eq!(disabled["history_note"], "History disabled by --no-history");
    assert_eq!(code, disabled_code);
    assert!(log.contains("History disabled by --no-history."), "{log}");
    repo.write(
        module,
        "Процедура Обработать() Экспорт\n Сообщить(1);\nКонецПроцедуры\n",
    );
    let head = commit(&repo, "2025-02-01T00:00:00Z");
    let (incremental, log, _) = run("analyze", &[]);
    assert_history_json(&incremental, &head, 2, &[("Рабочий:CommonModule.Сервис", 2, 0)]);
    assert_eq!(incremental, run("analyze", &["--no-cache"]).0);
    assert!(
        log.contains("History: 2024-02-01 to 2025-02-01. Commits: 2 total, 2 included,"),
        "{log}"
    );
    let (diff, log, _) = run("diff", &["--base", &base]);
    let value: serde_json::Value = serde_json::from_str(&diff).unwrap();
    assert_eq!(value["head"]["revision"]["sha"], head);
    assert_eq!(value["base"]["revision"]["sha"], base);
    assert_history_json(&diff, &base, 1, &[("Рабочий:CommonModule.Сервис", 1, 0)]);
    assert!(
        log.contains("History: 2024-01-01 to 2025-01-01. Commits: 1 total, 1 included,"),
        "{log}"
    );
    common::git(
        repo.dir.path(),
        &[
            "mv",
            "Рабочий/src/CommonModules/Сервис",
            "Рабочий/src/CommonModules/НовыйСервис",
        ],
    );
    common::git(
        repo.dir.path(),
        &[
            "mv",
            "Рабочий/src/CommonModules/НовыйСервис/Сервис.mdo",
            "Рабочий/src/CommonModules/НовыйСервис/НовыйСервис.mdo",
        ],
    );
    repo.write("Рабочий/src/Configuration/Configuration.mdo", "<Configuration uuid=\"config\"><name>Расширение</name><commonModules>CommonModule.НовыйСервис</commonModules></Configuration>");
    repo.write(
        "Рабочий/src/CommonModules/НовыйСервис/НовыйСервис.mdo",
        "<CommonModule uuid=\"module\"><name>НовыйСервис</name><server>true</server></CommonModule>",
    );
    let renamed = commit(&repo, "2025-03-01T00:00:00Z");
    let incremental = run("analyze", &[]).0;
    assert_history_json(
        &incremental,
        &renamed,
        3,
        &[("Рабочий:CommonModule.НовыйСервис", 3, 0)],
    );
    assert_eq!(incremental, run("analyze", &["--no-cache"]).0);
    repo.write(
        "Рабочий/src/CommonModules/НовыйСервис/Module.bsl",
        "Процедура Обработать() Экспорт\n Сообщить(2);\nКонецПроцедуры\n",
    );
    let shifted = commit(&repo, "2026-03-02T00:00:00Z");
    let incremental = run("analyze", &[]).0;
    assert_history_json(
        &incremental,
        &shifted,
        1,
        &[("Рабочий:CommonModule.НовыйСервис", 1, 0)],
    );
    let value: serde_json::Value = serde_json::from_str(&incremental).unwrap();
    assert_eq!(value["history"]["since"], "2025-03-02");
    assert_eq!(value["history"]["until"], "2026-03-02");
    assert_eq!(incremental, run("analyze", &["--no-cache"]).0);
}

fn assert_history_json(json: &str, sha: &str, commits: u32, modules: &[(&str, u32, u32)]) {
    let value: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(value["history"]["head"], sha);
    assert_eq!(value["history"]["commits_total"], commits);
    assert_eq!(value["history"]["commits_used"], commits);
    assert_eq!(value["history"]["commits_with_task"], 0);
    assert_eq!(value["history_note"], serde_json::Value::Null);
    let expected: Vec<_> = modules
        .iter()
        .map(|(module, commits, tasks)| bsla_core::ModuleHistory {
            module: bsla_core::ModuleKey((*module).into()),
            commits: *commits,
            tasks: *tasks,
            ..Default::default()
        })
        .collect();
    assert_eq!(value["history"]["modules"], serde_json::json!(expected));
    assert_eq!(value["history"]["pairs"], serde_json::json!([]));
    let schema: serde_json::Value = serde_json::from_str(bsla_report::schema()).unwrap();
    assert_eq!(
        jsonschema::validator_for(&schema)
            .unwrap()
            .iter_errors(&value)
            .map(|e| e.to_string())
            .collect::<Vec<_>>(),
        Vec::<String>::new()
    );
}

#[test]
fn legacy_schema_1_0_report_is_rejected_before_history_deserialization() {
    let mut value = serde_json::to_value(samples::project_report()).unwrap();
    assert_eq!(value["schema_version"], "1.1.0");
    value["schema_version"] = serde_json::json!("1.0.0");
    value["settings"]["effective"]
        .as_object_mut()
        .unwrap()
        .remove("history");
    value.as_object_mut().unwrap().remove("history");
    value.as_object_mut().unwrap().remove("history_note");
    // Report a version error before missing fields or an invalid snapshot type.
    value["head"] = serde_json::json!(false);
    let schema: serde_json::Value = serde_json::from_str(bsla_report::schema()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(!validator.is_valid(&value));
    assert_eq!(
        bsla_report::parse_report(&value.to_string()).unwrap_err(),
        "Unsupported report schema version: found 1.0.0, expected 1.1.0"
    );
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn live_project_exclusion_rebinds_history_after_populating_both_caches() {
    let repo = common::Repo::new();
    let artifacts = tempfile::tempdir().unwrap();
    // Use two extensions to exercise history. The analyzer rejects two main configurations in one BSL LS
    // workspace before starting the server.
    for (project, name) in [("Рабочий", "Сервис"), ("Второй", "Помощник")] {
        repo.write(&format!("{project}/src/Configuration/Configuration.mdo"), &format!("<Configuration uuid=\"config-{project}\"><name>{project}</name><configurationExtensionPurpose>AddOn</configurationExtensionPurpose><commonModules>CommonModule.{name}</commonModules></Configuration>"));
        repo.write(&format!("{project}/src/CommonModules/{name}/{name}.mdo"), &format!("<CommonModule uuid=\"module-{project}\"><name>{name}</name><server>true</server></CommonModule>"));
        repo.write(
            &format!("{project}/src/CommonModules/{name}/Module.bsl"),
            "Процедура Обработать() Экспорт\nКонецПроцедуры\n",
        );
    }
    commit(&repo, "2025-01-01T00:00:00Z");
    repo.write(
        "Рабочий/src/CommonModules/Сервис/Module.bsl",
        "Процедура Обработать() Экспорт\n Сообщить(1);\nКонецПроцедуры\n",
    );
    let head = commit(&repo, "2025-01-02T00:00:00Z");
    let run = |extra: &[&str]| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .arg("analyze")
            .arg("--repo")
            .arg(repo.dir.path())
            .arg("--out")
            .arg(artifacts.path().join("out"))
            .arg("--cache-dir")
            .arg(artifacts.path().join("cache"))
            .args(["--lsp-jobs", "1"])
            .args(extra)
            .output()
            .unwrap();
        assert!(
            matches!(output.status.code(), Some(0 | 74)),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        fs::read_text(artifacts.path().join("out/architecture.json")).unwrap()
    };
    let both = run(&[]);
    assert_history_json(
        &both,
        &head,
        2,
        &[
            ("Второй:CommonModule.Помощник", 1, 0),
            ("Рабочий:CommonModule.Сервис", 2, 0),
        ],
    );
    assert_eq!(both, run(&[]));
    repo.write(
        "bsl-architect.toml",
        "[projects]\nexclude = [\"Второй\", \"Второй/**\"]\n",
    );
    let cached = run(&[]);
    assert_history_json(&cached, &head, 2, &[("Рабочий:CommonModule.Сервис", 2, 0)]);
    let value: serde_json::Value = serde_json::from_str(&cached).unwrap();
    assert_eq!(
        value["settings"]["effective"]["projects"]["exclude"],
        serde_json::json!(["Второй", "Второй/**"])
    );
    assert_eq!(
        value["head"]["modules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["key"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Рабочий:CommonModule.Сервис"]
    );
    assert_eq!(cached, run(&["--no-cache"]));
}

#[test]
fn history_schema_requires_current_fields_and_checks_new_values() {
    let mut report = samples::project_report();
    report.history = Some(HistoryInfo {
        head: "a".repeat(40),
        since: "2024-01-01".into(),
        until: "2025-01-01".into(),
        commits_total: 2,
        commits_used: 2,
        commits_with_task: 2,
        modules: vec![bsla_core::ModuleHistory {
            module: bsla_core::ModuleKey("Проект:CommonModule.Сервис".into()),
            commits: 2,
            tasks: 1,
            ..Default::default()
        }],
        ..Default::default()
    });
    let value = serde_json::to_value(&report).unwrap();
    let schema: serde_json::Value = serde_json::from_str(bsla_report::schema()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert_eq!(
        validator
            .iter_errors(&value)
            .map(|e| e.to_string())
            .collect::<Vec<_>>(),
        Vec::<String>::new()
    );
    assert_eq!(
        serde_json::from_value::<bsla_core::Report>(value.clone())
            .unwrap()
            .history,
        report.history
    );
    for (pointer, invalid) in [
        ("/history/commits_total", serde_json::json!(-1)),
        ("/history/modules/0/tasks", serde_json::json!("1")),
        ("/history/since", serde_json::json!("2025-1-01")),
        ("/history_note", serde_json::json!(false)),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(pointer).unwrap() = invalid;
        assert!(!validator.is_valid(&changed), "Accepted invalid field {pointer}");
    }
    for pointer in ["/history", "/history_note", "/settings/effective/history"] {
        let mut changed = value.clone();
        let (parent, field) = pointer.rsplit_once('/').unwrap();
        changed
            .pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(!validator.is_valid(&changed), "Accepted missing field {pointer}");
    }
    let mut legacy = value;
    legacy.as_object_mut().unwrap().remove("history");
    legacy.as_object_mut().unwrap().remove("history_note");
    legacy["settings"]["effective"]
        .as_object_mut()
        .unwrap()
        .remove("history");
    assert!(!validator.is_valid(&legacy));
    let error = bsla_report::parse_report(&legacy.to_string()).unwrap_err();
    assert!(error.contains("missing field `history`"), "{error}");
    assert!(
        serde_json::from_value::<bsla_core::Report>(legacy)
            .unwrap_err()
            .to_string()
            .contains("history")
    );
}
