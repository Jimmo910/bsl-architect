#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::panic)]
//! Check history accuracy with Git, EDT, BSL parsing, diff and CLI file selection.
mod common;
use bsla_core::*;
use std::{collections::BTreeMap, path::Path, process::Command};

fn commit(repo: &common::Repo, subject: &str) -> String {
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
            subject,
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
fn path(name: &str) -> String {
    format!("Рабочий/src/CommonModules/{name}/Module.bsl")
}
fn properties(repo: &common::Repo, name: &str, uuid: &str, server_call: bool) {
    repo.write(&format!("Рабочий/src/CommonModules/{name}/{name}.mdo"),
        &format!("<CommonModule uuid=\"{uuid}\"><name>{name}</name><server>true</server><serverCall>{server_call}</serverCall></CommonModule>"));
}
fn configuration(repo: &common::Repo, names: &[&str]) {
    repo.write(
        "Рабочий/src/Configuration/Configuration.mdo",
        &format!(
            "<Configuration uuid=\"config\"><name>Расширение</name>{}</Configuration>",
            names
                .iter()
                .map(|name| format!("<commonModules>CommonModule.{name}</commonModules>"))
                .collect::<String>()
        ),
    );
}
fn snapshot(root: &Path, sha: &str, settings: &Settings) -> Snapshot {
    let model = bsla_model::load(root, settings);
    assert_eq!(model.unparsed, vec![]);
    let own = bsla_bsl::extract(root, &model, settings);
    Snapshot {
        revision: Revision {
            sha: Some(sha.into()),
            ..Default::default()
        },
        projects: model.projects.clone(),
        modules: own.modules,
        edges: own.edges,
        unparsed: own.unparsed,
        object_belongings: model.object_belongings(),
        ..Default::default()
    }
}
struct Scenario {
    repo: common::Repo,
    base_root: tempfile::TempDir,
    base: Snapshot,
    settings: Settings,
}
impl Scenario {
    fn new() -> Self {
        Self::with_partner_bytes(None)
    }
    fn with_partner_bytes(bytes: Option<&[u8]>) -> Self {
        let repo = common::Repo::new();
        configuration(&repo, &["А", "Б", "Клиент"]);
        for name in ["А", "Б", "Клиент"] {
            properties(&repo, name, name, false);
            repo.write(
                &path(name),
                if name == "Клиент" {
                    "Процедура Работа() Экспорт\nА.Работа();\nБ.Работа();\nКонецПроцедуры\n"
                } else {
                    "Процедура Работа() Экспорт\nКонецПроцедуры\nРежим = 1;\n"
                },
            );
        }
        if let Some(bytes) = bytes {
            std::fs::write(fs::extended(repo.dir.path().join(path("А"))), bytes).unwrap();
        }
        let sha = commit(&repo, "10481 начало");
        let mut settings = Settings {
            history: HistorySettings {
                hotspot_min_commits: 1,
                hotspot_min_lines: 1,
                pain_min_commits: 1,
                pain_min_callers: 1,
                coupling_min_shared: 1,
                ..Default::default()
            },
            ..Default::default()
        };
        // Enable the change-coupling hint explicitly because it defaults to off.
        settings.rules.insert("change-coupling".into(), RuleLevel::Info);
        let base = snapshot(repo.dir.path(), &sha, &settings);
        if bytes.is_none() {
            assert_eq!(base.unparsed, vec![]);
        }
        let base_root = tempfile::tempdir().unwrap();
        for m in &base.modules {
            let destination = fs::extended(base_root.path().join(&m.path));
            std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
            std::fs::copy(fs::extended(repo.dir.path().join(&m.path)), destination).unwrap();
        }
        Self {
            repo,
            base_root,
            base,
            settings,
        }
    }
    fn compare(&self) -> (Report, std::collections::BTreeSet<ModuleKey>) {
        let head = snapshot(
            self.repo.dir.path(),
            &self.repo.git.head().unwrap(),
            &self.settings,
        );
        let bm = bsla_graph::metrics(&self.base, &self.settings, &BTreeMap::new());
        let hm = bsla_graph::metrics(&head, &self.settings, &BTreeMap::new());
        let diff = bsla_diff::diff(&self.base, &bm, &head, &hm, &[]);
        let changed = bsla_cli::history::changed_modules(
            self.repo.dir.path(),
            self.base_root.path(),
            &head,
            &self.base,
            &diff,
        );
        let mut data = bsla_cli::history::collect(
            self.repo.dir.path(),
            &self.base,
            &self.settings.history,
            false,
            false,
            None,
        );
        assert_eq!(data.note, None);
        let history = data.info.as_mut().unwrap();
        assert_eq!((history.commits_used, history.commits_with_task), (1, 1));
        bsla_graph::history::enrich(
            history,
            &self.base,
            &bm,
            data.bound
                .into_iter()
                .map(|c| (c.files, c.modules, c.objects.len())),
            &self.settings.history,
        );
        assert_eq!(history.pairs.len(), 3);
        let evaluation = bsla_rules::evaluate(&bsla_rules::RuleInput {
            head: &head,
            head_metrics: &hm,
            base: Some((&self.base, &bm)),
            diff: Some(&diff),
            settings: &self.settings,
            history: Some(history),
            history_changed_modules: Some(&changed),
        });
        (
            Report {
                mode: ReportMode::Diff,
                head,
                base: Some(self.base.clone()),
                diff: Some(diff),
                findings: evaluation.findings,
                history: data.info,
                ..Default::default()
            },
            changed.substantive,
        )
    }
    fn change_partner(&self) {
        self.repo.write(
            &path("Б"),
            "Процедура Работа() Экспорт\nКонецПроцедуры\nРежим = 2;\n",
        );
    }
    fn rename_hotspot(&self) {
        common::git(
            self.repo.dir.path(),
            &[
                "mv",
                "Рабочий/src/CommonModules/А",
                "Рабочий/src/CommonModules/НовоеИмя",
            ],
        );
        common::git(
            self.repo.dir.path(),
            &[
                "mv",
                "Рабочий/src/CommonModules/НовоеИмя/А.mdo",
                "Рабочий/src/CommonModules/НовоеИмя/НовоеИмя.mdo",
            ],
        );
        properties(&self.repo, "НовоеИмя", "А", false);
        configuration(&self.repo, &["НовоеИмя", "Б", "Клиент"]);
        self.change_partner();
        commit(&self.repo, "10482 переименование без правки BSL");
    }
    fn cli_diff(&self) -> Report {
        let artifacts = tempfile::tempdir().unwrap();
        self.repo.write("bsl-architect.toml", "[history]\nhotspot_min_commits = 1\nhotspot_min_lines = 1\npain_min_commits = 1\npain_min_callers = 1\ncoupling_min_shared = 1\n[rules]\nchange-coupling = \"info\"\n");
        let mut command = Command::new(env!("CARGO_BIN_EXE_bsl-architect"));
        command
            .args(["diff", "--base"])
            .arg(self.base.revision.sha.as_ref().unwrap())
            .arg("--repo")
            .arg(self.repo.dir.path())
            .arg("--out")
            .arg(artifacts.path().join("out"))
            .arg("--cache-dir")
            .arg(artifacts.path().join("cache"))
            .args(["--lsp-jobs", "1"])
            .env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA");
        if let Some(java) = std::env::var_os("BSLA_TEST_JAVA") {
            command.arg("--java").arg(java);
        }
        let output = command.output().unwrap();
        assert!(
            matches!(output.status.code(), Some(0 | 74)),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        bsla_report::parse_report(&fs::read_text(artifacts.path().join("out/architecture.json")).unwrap())
            .unwrap()
    }
}
fn key(name: &str) -> ModuleKey {
    ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None)
}
fn history_findings(report: &Report) -> Vec<(&str, ModuleKey)> {
    report
        .findings
        .iter()
        .filter(|f| ["hotspot", "pain-zone", "change-coupling"].contains(&f.rule.as_str()))
        .map(|f| (f.rule.as_str(), f.module.clone().unwrap()))
        .collect()
}
fn assert_partner_reminder(report: &Report, partner: &str) {
    assert_eq!(
        history_findings(report),
        vec![("change-coupling", key("Б")), ("hotspot", key("Б"))]
    );
    let finding = report
        .findings
        .iter()
        .find(|f| f.rule == "change-coupling")
        .unwrap();
    let label = bsla_core::label::LabelContext::new(&report.head, report.base.as_ref()).module(&key(partner));
    assert!(
        finding.message.contains(&format!(
            "{} (1 of 1 change)",
            bsla_core::label::inline_code(&label)
        )),
        "{}",
        finding.message
    );
    assert!(!finding.message.contains("CommonModule."));
}
#[test]
fn renamed_hotspot_is_not_changed_and_remains_a_partner_reminder() {
    let s = Scenario::new();
    s.rename_hotspot();
    let (report, changed) = s.compare();
    assert_eq!(changed, std::collections::BTreeSet::from([key("Б")]));
    assert_eq!(
        report
            .diff
            .as_ref()
            .unwrap()
            .modules_renamed
            .iter()
            .map(|r| (&r.from, &r.to))
            .collect::<Vec<_>>(),
        vec![(&key("А"), &key("НовоеИмя"))]
    );
    assert_partner_reminder(&report, "НовоеИмя");
}

#[test]
fn invalid_utf8_uses_bytes_for_file_changes_and_preserves_diagnostics() {
    for (head_bytes, changed_partner) in [
        (&b"\xff\r\n"[..], false),
        (&b"\xff\n"[..], false),
        (&b"\xff\r"[..], false),
        (&b"\xef\xbb\xbf\xff\n"[..], false),
        (&b"\xfe\r\n"[..], true),
    ] {
        let s = Scenario::with_partner_bytes(Some(b"\xff\r\n"));
        std::fs::write(fs::extended(s.repo.dir.path().join(path("А"))), head_bytes).unwrap();
        s.change_partner();
        commit(&s.repo, "10482 правка партнёра при невалидном UTF-8");
        let (report, changed) = s.compare();
        assert_eq!(
            changed,
            if changed_partner {
                std::collections::BTreeSet::from([key("А"), key("Б")])
            } else {
                std::collections::BTreeSet::from([key("Б")])
            }
        );
        for snapshot in [&report.head, report.base.as_ref().unwrap()] {
            assert_eq!(snapshot.unparsed.len(), 1);
            assert_eq!(snapshot.unparsed[0].file, path("А"));
            assert_eq!(snapshot.unparsed[0].reason, "Invalid UTF-8 text");
            assert_eq!(snapshot.modules.iter().filter(|m| m.key == key("А")).count(), 1);
        }
        if changed_partner {
            assert_eq!(
                history_findings(&report),
                vec![
                    ("change-coupling", key("А")),
                    ("change-coupling", key("Б")),
                    ("hotspot", key("Б")),
                ]
            );
            let reminder = report
                .findings
                .iter()
                .find(|f| f.rule == "change-coupling" && f.module == Some(key("Б")))
                .unwrap();
            assert!(!reminder.message.contains("`А` ("), "{}", reminder.message);
        } else {
            assert_partner_reminder(&report, "А");
        }
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn cli_renamed_hotspot_keeps_the_unchanged_partner_reminder() {
    if !live_available() {
        return;
    }
    let s = Scenario::new();
    s.rename_hotspot();
    let report = s.cli_diff();
    assert_eq!(
        report
            .diff
            .as_ref()
            .unwrap()
            .modules_renamed
            .iter()
            .map(|r| (&r.from, &r.to))
            .collect::<Vec<_>>(),
        vec![(&key("А"), &key("НовоеИмя"))]
    );
    assert_partner_reminder(&report, "НовоеИмя");
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn cli_metadata_only_change_keeps_the_unchanged_partner_reminder() {
    if !live_available() {
        return;
    }
    let s = Scenario::new();
    properties(&s.repo, "А", "А", true);
    s.change_partner();
    commit(&s.repo, "10482 только свойства и инициализация партнёра");
    let report = s.cli_diff();
    assert_eq!(report.diff.as_ref().unwrap().modules_changed, vec![key("А")]);
    assert_partner_reminder(&report, "А");
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn cli_invalid_utf8_keeps_diagnostics_and_the_unchanged_partner_reminder() {
    if !live_available() {
        return;
    }
    let s = Scenario::with_partner_bytes(Some(b"\xff"));
    s.change_partner();
    commit(&s.repo, "10482 правка партнёра при невалидном UTF-8");
    let report = s.cli_diff();
    for snapshot in [&report.head, report.base.as_ref().unwrap()] {
        assert_eq!(
            snapshot
                .unparsed
                .iter()
                .filter(|u| u.file == path("А") && u.reason == "Invalid UTF-8 text")
                .count(),
            1
        );
    }
    assert_partner_reminder(&report, "А");
}

fn live_available() -> bool {
    if std::env::var_os("BSL_LS_JAR").is_some() {
        true
    } else {
        eprintln!("Skipped: end-to-end CLI check requires BSL_LS_JAR");
        false
    }
}
#[test]
fn metadata_only_server_call_change_is_not_a_history_edit() {
    let s = Scenario::new();
    properties(&s.repo, "А", "А", true);
    s.change_partner();
    commit(&s.repo, "10482 только свойства и инициализация партнёра");
    let (report, changed) = s.compare();
    assert_eq!(changed, std::collections::BTreeSet::from([key("Б")]));
    assert_eq!(report.diff.as_ref().unwrap().modules_changed, vec![key("А")]);
    assert_partner_reminder(&report, "А");
}
#[test]
fn new_module_is_in_the_history_file_set_without_inheriting_base_hotspot() {
    let s = Scenario::new();
    configuration(&s.repo, &["А", "Б", "Клиент", "Новый"]);
    properties(&s.repo, "Новый", "новый-uuid", false);
    s.repo
        .write(&path("Новый"), "Процедура НовыйМетод() Экспорт\nКонецПроцедуры\n");
    commit(&s.repo, "10482 новый модуль");
    let (report, changed) = s.compare();
    assert_eq!(changed, std::collections::BTreeSet::from([key("Новый")]));
    assert_eq!(report.diff.as_ref().unwrap().modules_added, vec![key("Новый")]);
    assert_eq!(history_findings(&report), vec![]);
}

#[test]
fn task_summary_does_not_claim_filtered_commits_have_no_task_numbers() {
    let repo = common::Repo::new();
    for n in 0..51 {
        repo.write(&format!("М{n}.bsl"), "// Начало\n");
    }
    commit(&repo, "10481 обновление");
    repo.write("М0.bsl", "// Правка комментария\n");
    commit(&repo, "Правка комментария");
    let snapshot = Snapshot {
        modules: vec![Module {
            key: key("А"),
            project: "Рабочий".into(),
            owner: "CommonModule.А".into(),
            path: "М0.bsl".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let raw = bsla_history::read(repo.dir.path(), "HEAD", 12, None)
        .unwrap()
        .history;
    assert_eq!(
        raw.commits
            .iter()
            .filter(|c| c.subject.starts_with("10481"))
            .count(),
        1
    );
    let info = bsla_history::metrics_bound(
        &raw,
        &snapshot,
        &HistorySettings::default(),
        &bsla_history::bind(&raw, &snapshot),
    );
    assert_eq!(
        (info.commits_total, info.commits_used, info.commits_with_task),
        (2, 1, 0)
    );
    assert_eq!(
        info.modules
            .iter()
            .map(|m| (m.commits, m.tasks))
            .collect::<Vec<_>>(),
        vec![(1, 0)]
    );
    let report = Report {
        head: snapshot,
        history: Some(info),
        ..Default::default()
    };
    let comment = bsla_report::render_comment(
        &report,
        &bsla_report::CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    );
    assert!(
        comment.contains("None of the commits used for metrics have task numbers."),
        "{comment}"
    );
    assert!(!comment.contains("No task numbers in the commits in the window"));
    assert!(!comment.contains("None of the commits in the window have task numbers"));
    assert!(!comment.contains("Most distinct tasks"));
}

#[test]
fn same_bound_commit_limits_feed_counts_pairs_and_wide_share() {
    let repo = common::Repo::new();
    let modules: Vec<_> = (0..21)
        .map(|n| Module {
            key: key(&format!("М{n:02}")),
            project: "Рабочий".into(),
            owner: format!("CommonModule.М{n:02}"),
            path: format!("М{n:02}.bsl"),
            ..Default::default()
        })
        .collect();
    let body = "Процедура Работа()\nКонецПроцедуры\n";
    for m in &modules[..20] {
        repo.write(&m.path, body);
    }
    for n in 0..30 {
        repo.write(&format!("Исключён{n}.bsl"), body);
    }
    commit(&repo, "10481 ровно 50 файлов и 20 объектов");
    for m in &modules[..20] {
        repo.write(&m.path, &format!("{body}// Изменено\n"));
    }
    for n in 0..31 {
        repo.write(&format!("Исключён{n}.bsl"), &format!("{body}// Изменено\n"));
    }
    commit(&repo, "10482 уже 51 файл");
    for m in &modules {
        repo.write(&m.path, &format!("{body}// Ещё правка\n"));
    }
    commit(&repo, "15183 уже 21 объект");
    for m in &modules[..20] {
        repo.write(&m.path, &format!("{body}// Последняя правка\n"));
    }
    commit(&repo, "15184 ровно 20 объектов");
    let snapshot = Snapshot {
        modules,
        ..Default::default()
    };
    let raw = bsla_history::read(repo.dir.path(), "HEAD", 12, None)
        .unwrap()
        .history;
    let bound = bsla_history::bind(&raw, &snapshot);
    let mut dimensions: Vec<_> = bound.iter().map(|c| (c.files, c.objects.len())).collect();
    dimensions.sort();
    assert_eq!(dimensions, vec![(20, 20), (21, 21), (50, 20), (51, 20)]);
    let settings = HistorySettings {
        coupling_min_shared: 2,
        ..Default::default()
    };
    let mut info = bsla_history::metrics_bound(&raw, &snapshot, &settings, &bound);
    assert_eq!(
        (info.commits_total, info.commits_used, info.commits_with_task),
        (4, 2, 2)
    );
    assert_eq!(
        info.modules
            .iter()
            .map(|m| (m.commits, m.tasks))
            .collect::<Vec<_>>(),
        (0..21)
            .map(|n| if n < 20 { (2, 2) } else { (0, 0) })
            .collect::<Vec<_>>()
    );
    bsla_graph::history::enrich(
        &mut info,
        &snapshot,
        &GraphMetrics::default(),
        bound.into_iter().map(|c| (c.files, c.modules, c.objects.len())),
        &settings,
    );
    assert_eq!(info.pairs.len(), 20 * 19 / 2);
    assert_eq!(
        info.pairs
            .iter()
            .map(|p| (p.shared, p.degree))
            .collect::<Vec<_>>(),
        vec![(2, 1.0); 20 * 19 / 2]
    );
    assert_eq!(
        info.modules
            .iter()
            .map(|m| m.wide_commit_share)
            .collect::<Vec<_>>(),
        (0..21)
            .map(|n| if n < 20 { 1.0 } else { 0.0 })
            .collect::<Vec<_>>()
    );
}
