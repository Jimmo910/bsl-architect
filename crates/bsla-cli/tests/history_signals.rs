#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Exercise three rules with real history and a live language server.
mod common;
use bsla_core::{Report, fs};
use std::process::Command;

#[test]
fn file_comparison_ignores_checkout_line_endings_but_keeps_initialization_changes() {
    use bsla_core::*;
    let head_root = tempfile::tempdir().unwrap();
    let base_root = tempfile::tempdir().unwrap();
    let snapshot = Snapshot {
        modules: ["А", "Б"]
            .iter()
            .map(|name| Module {
                key: ModuleKey::new("Проект", &format!("CommonModule.{name}"), None),
                path: format!("{name}.bsl"),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let text = "Процедура Работа() Экспорт\nКонецПроцедуры\nРежим = 1;\n";
    for module in &snapshot.modules {
        fs::write_text(base_root.path().join(&module.path), text).unwrap();
        fs::write_text(head_root.path().join(&module.path), &text.replace('\n', "\r\n")).unwrap();
    }
    let changed = || {
        bsla_cli::history::changed_modules(
            head_root.path(),
            base_root.path(),
            &snapshot,
            &snapshot,
            &DiffResult::default(),
        )
        .substantive
    };
    assert_eq!(changed(), std::collections::BTreeSet::new());
    fs::write_text(
        head_root.path().join("Б.bsl"),
        &text.replace("Режим = 1", "Режим = 2").replace('\n', "\r"),
    )
    .unwrap();
    assert_eq!(
        changed(),
        std::collections::BTreeSet::from([snapshot.modules[1].key.clone()])
    );
}

fn commit(repo: &common::Repo, task: &str) -> String {
    common::git(repo.dir.path(), &["add", "--all"]);
    let output = Command::new("git")
        .arg("-C")
        .arg(repo.dir.path())
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "core.hooksPath=",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            task,
        ])
        .env("GIT_AUTHOR_DATE", "2026-10-01T10:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-10-01T10:00:00Z")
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
fn live_diff_emits_three_history_rules_and_service_status() {
    let Some(_) = std::env::var_os("BSL_LS_JAR") else {
        eprintln!("Skipped live history check: BSL_LS_JAR is not set");
        return;
    };
    let repo = common::Repo::new();
    let out = tempfile::tempdir().unwrap();
    repo.write("Рабочий/src/Configuration/Configuration.mdo","<Configuration uuid=\"config\"><name>Расширение</name><commonModules>CommonModule.А</commonModules><commonModules>CommonModule.Б</commonModules><commonModules>CommonModule.В</commonModules></Configuration>");
    for name in ["А", "Б", "В"] {
        repo.write(
            &format!("Рабочий/src/CommonModules/{name}/{name}.mdo"),
            &format!("<CommonModule uuid=\"{name}\"><name>{name}</name><server>true</server></CommonModule>"),
        );
    }
    let path = |name| format!("Рабочий/src/CommonModules/{name}/Module.bsl");
    let a = format!(
        "Процедура Работа() Экспорт\nВ.Работа();\nКонецПроцедуры\n{}",
        "// строка\n".repeat(20)
    );
    let c = "Процедура Работа() Экспорт\nА.Работа();\nКонецПроцедуры\n";
    repo.write(&path("А"), &a);
    repo.write(
        &path("Б"),
        "Процедура Работа() Экспорт\nКонецПроцедуры\nРежим = 1;\n",
    );
    repo.write(&path("В"), c);
    repo.write(
        "bsl-architect.toml",
        "[history]\nhotspot_min_commits=5\nhotspot_min_lines=10\npain_min_commits=5\npain_min_callers=1\n[rules]\nchange-coupling=\"info\"\n",
    );
    commit(&repo, "20000: начало");
    for n in 1..5 {
        repo.write(&path("А"), &format!("{a}// правка {n}\n"));
        repo.write(
            &path("Б"),
            &format!("Процедура Работа() Экспорт\nКонецПроцедуры\nРежим = 1;\n// правка {n}\n"),
        );
        commit(&repo, "20001: общая задача");
    }
    let mut base = String::new();
    for n in 1..5 {
        repo.write(&path("В"), &format!("{c}// правка {n}\n"));
        base = commit(&repo, "20002: отдельная задача");
    }
    repo.write(
        &path("А"),
        &a.replace("КонецПроцедуры", "Сообщить(1);\nКонецПроцедуры"),
    );
    repo.write(
        &path("В"),
        &c.replace("КонецПроцедуры", "Сообщить(1);\nКонецПроцедуры"),
    );
    commit(&repo, "20003: MR");
    let run = |history: bool| {
        let dest = out.path().join(if history { "history" } else { "without" });
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_bsl-architect"));
        cmd.args(["diff", "--base", &base, "--repo"])
            .arg(repo.dir.path())
            .arg("--out")
            .arg(&dest)
            .arg("--cache-dir")
            .arg(out.path().join("cache"))
            .args(["--lsp-jobs", "1"]);
        if let Ok(java) = std::env::var("BSLA_TEST_JAVA") {
            cmd.arg("--java").arg(java);
        }
        if !history {
            cmd.arg("--no-history");
        }
        let output = cmd.env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA").output().unwrap();
        assert!(
            matches!(output.status.code(), Some(0 | 74)),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report =
            bsla_report::parse_report(&fs::read_text(dest.join("architecture.json")).unwrap()).unwrap();
        (
            report,
            fs::read_text(dest.join("mr-comment.md")).unwrap(),
            output.status.code(),
        )
    };
    let (report, comment, code) = run(true);
    let selected = |r: &Report| {
        r.findings
            .iter()
            .filter(|f| ["hotspot", "pain-zone", "change-coupling"].contains(&f.rule.as_str()))
            .map(|f| (f.rule.clone(), f.module.as_ref().unwrap().owner().to_owned()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        selected(&report),
        vec![
            ("change-coupling".into(), "CommonModule.А".into()),
            ("hotspot".into(), "CommonModule.А".into()),
            ("pain-zone".into(), "CommonModule.В".into())
        ]
    );
    let h = report.history.as_ref().unwrap();
    assert_eq!(h.head, base);
    assert_eq!((h.commits_total, h.commits_used, h.commits_with_task), (9, 9, 9));
    assert_eq!(
        h.modules
            .iter()
            .find(|m| m.module.owner() == "CommonModule.А")
            .map(|m| (m.commits, m.tasks, m.hotspot, m.pain)),
        Some((5, 2, true, true))
    );
    assert_eq!((h.pairs.len(), h.pairs[0].shared, h.pairs[0].degree), (1, 5, 1.0));
    assert!(comment.contains("Commits: 9 total, 9 included, 9/9 with a task number (100.0%)"));
    assert!(comment.contains("5 changes in 12 months across 2 tasks"));
    let (without, comment_without, without_code) = run(false);
    assert_eq!(code, without_code);
    assert_eq!(selected(&without), vec![]);
    assert_eq!(without.history, None);
    assert!(comment_without.contains("History disabled by --no-history"));
    // Only the co-changed module's initialization changes. Line count and method hashes stay the same.
    let partner_path = repo.dir.path().join(path("Б"));
    fs::write_text(
        &partner_path,
        &fs::read_text(&partner_path)
            .unwrap()
            .replace("Режим = 1", "Режим = 2"),
    )
    .unwrap();
    commit(&repo, "20004: инициализация партнёра");
    let (both, _, _) = run(true);
    let b = both.head.modules.iter().find(|m| m.name == "Б").unwrap();
    let before = both
        .base
        .as_ref()
        .unwrap()
        .modules
        .iter()
        .find(|m| m.key == b.key)
        .unwrap();
    assert_eq!(b.lines, before.lines);
    assert_eq!(b.methods, before.methods);
    assert_eq!(
        both.findings
            .iter()
            .filter(|f| f.rule == "change-coupling")
            .count(),
        0
    );
}

#[test]
fn bound_git_history_drives_module_signals_and_task_coverage() {
    use bsla_core::*;
    let repo = common::Repo::new();
    let module = |owner: &str, part: Option<&str>, kind, lines, path: &str| Module {
        key: ModuleKey::new("Рабочий", owner, part),
        project: "Рабочий".into(),
        owner: owner.into(),
        name: owner.split_once('.').map_or(owner, |(_, name)| name).into(),
        part: part.map(str::to_owned),
        kind,
        lines,
        path: path.into(),
        ..Default::default()
    };
    let a = module("CommonModule.А", None, ModuleKind::CommonModule, 1000, "А.bsl");
    let b = module("CommonModule.Б", None, ModuleKind::CommonModule, 10, "Б.bsl");
    let manager = module(
        "Document.Заказ",
        Some("ManagerModule"),
        ModuleKind::ManagerModule,
        1000,
        "Менеджер.bsl",
    );
    let form = module(
        "Document.Заказ",
        Some("Form.Форма"),
        ModuleKind::FormModule,
        10,
        "Форма.bsl",
    );
    let mut snapshot = Snapshot {
        modules: vec![a.clone(), b.clone(), manager.clone(), form.clone()],
        ..Default::default()
    };
    let mut graph = GraphMetrics {
        modules: snapshot
            .modules
            .iter()
            .map(|m| ModuleMetrics {
                module: m.key.clone(),
                ca_files: 10,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    for m in &snapshot.modules {
        repo.write(&m.path, "Процедура Работа()\nКонецПроцедуры\n");
    }
    commit(&repo, "20000: создание");
    for n in 1..6 {
        for m in [&a, &b, &form] {
            repo.write(
                &m.path,
                &format!("Процедура Работа()\nКонецПроцедуры\n// Правка {n}\n"),
            );
        }
        commit(&repo, "20001: одна задача");
    }
    for n in 6..8 {
        repo.write(&a.path, &format!("// Отдельная правка {n}\n"));
        commit(&repo, "20002: отдельная задача");
        repo.write(&b.path, &format!("// Без номера {n}\n"));
        commit(&repo, "Правка без номера");
    }
    let mut raw = bsla_history::read(repo.dir.path(), "HEAD", 12, None)
        .unwrap()
        .history;
    let settings = HistorySettings {
        hotspot_min_commits: 6,
        hotspot_min_lines: 1000,
        pain_min_commits: 6,
        pain_min_callers: 10,
        wide_commit_objects: 3,
        ..Default::default()
    };
    let calculate = |raw: &bsla_history::History, snapshot: &Snapshot, graph: &GraphMetrics| {
        let bound = bsla_history::bind(raw, snapshot);
        let mut info = bsla_history::metrics_bound(raw, snapshot, &settings, &bound);
        assert_eq!(info, bsla_history::metrics(raw, snapshot, &settings));
        bsla_graph::history::enrich(
            &mut info,
            snapshot,
            graph,
            bound.into_iter().map(|c| (c.files, c.modules, c.objects.len())),
            &settings,
        );
        info
    };
    let info = calculate(&raw, &snapshot, &graph);
    assert_eq!(
        (info.commits_total, info.commits_used, info.commits_with_task),
        (10, 10, 8)
    );
    // Five commits for 20001 count as one task. Two unnumbered commits count as none.
    let values: std::collections::BTreeMap<_, _> = info
        .modules
        .iter()
        .map(|m| {
            (
                m.module.clone(),
                (m.commits, m.tasks, m.wide_commit_share, m.hotspot, m.pain),
            )
        })
        .collect();
    assert_eq!(values[&a.key], (8, 3, 0.75, true, true));
    assert_eq!(values[&b.key], (8, 2, 0.75, false, true));
    assert_eq!(values[&manager.key], (1, 1, 1.0, false, false));
    assert_eq!(values[&form.key], (6, 2, 1.0, false, true));
    // Use only the supplied bindings for frequencies. Binding again would give 10.
    let root_commit = bsla_history::bind(&raw, &snapshot)
        .into_iter()
        .find(|c| c.modules.contains(&manager.key))
        .unwrap();
    let selected = bsla_history::metrics_bound(&raw, &snapshot, &settings, &[root_commit]);
    assert_eq!(
        (
            selected.commits_total,
            selected.commits_used,
            selected.commits_with_task
        ),
        (1, 1, 1)
    );
    assert_eq!(
        selected
            .modules
            .iter()
            .map(|m| (&m.module, m.commits, m.tasks))
            .collect::<Vec<_>>(),
        vec![
            (&a.key, 1, 1),
            (&b.key, 1, 1),
            (&form.key, 1, 1),
            (&manager.key, 1, 1)
        ]
    );
    assert_eq!(
        info.pairs,
        vec![
            ChangePair {
                a: a.key.clone(),
                b: form.key.clone(),
                shared: 6,
                degree: 0.8571,
                ..Default::default()
            },
            ChangePair {
                a: b.key.clone(),
                b: form.key.clone(),
                shared: 6,
                degree: 0.8571,
                ..Default::default()
            },
            ChangePair {
                a: a.key.clone(),
                b: b.key.clone(),
                shared: 6,
                degree: 0.75,
                ..Default::default()
            },
        ]
    );
    raw.commits.reverse();
    raw.bridges.reverse();
    for c in &mut raw.commits {
        c.files.reverse();
    }
    snapshot.modules.reverse();
    graph.modules.reverse();
    assert_eq!(calculate(&raw, &snapshot, &graph), info);
}
