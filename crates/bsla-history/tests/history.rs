#![allow(clippy::unwrap_used, clippy::panic)]
use bsla_core::*;
use bsla_history::{ReadMode, metrics, read};
use std::{path::Path, process::Command};

struct Repo(tempfile::TempDir);
impl Repo {
    fn new() -> Self {
        let result = Self(tempfile::tempdir().unwrap());
        result.git(&["init", "--initial-branch=main", "--template="]);
        result.git(&["config", "core.autocrlf", "false"]);
        result
    }
    fn path(&self) -> &Path {
        self.0.path()
    }
    fn git(&self, args: &[&str]) -> String {
        git(self.path(), args)
    }
    fn write(&self, path: &str, text: &str) {
        fs::write_text(self.path().join(path), text).unwrap();
    }
    fn commit(&self, date: &str, subject: &str) -> String {
        self.git(&["add", "--all"]);
        let output = command(self.path())
            .args(["commit", "--allow-empty", "-m", subject])
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        self.git(&["rev-parse", "HEAD"]).trim().into()
    }
    fn merge(&self, branch: &str, date: &str, subject: &str) {
        let output = command(self.path())
            .args(["merge", "--no-ff", branch, "-m", subject])
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
fn command(path: &Path) -> Command {
    let mut command = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_str().is_some_and(|key| key.starts_with("GIT_")) {
            command.env_remove(key);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .args(["-C"])
        .arg(path)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=",
        ]);
    command
}
fn git(path: &Path, args: &[&str]) -> String {
    let output = command(path).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}
fn module(path: &str, owner: &str, part: Option<&str>) -> Module {
    Module {
        key: ModuleKey::new("Проект", owner, part),
        project: "Проект".into(),
        kind: ModuleKind::CommonModule,
        owner: owner.into(),
        part: part.map(str::to_owned),
        name: owner.into(),
        path: path.into(),
        lines: 3,
        ..Default::default()
    }
}
fn snapshot(modules: Vec<Module>) -> Snapshot {
    Snapshot {
        revision: Revision {
            label: "test".into(),
            ..Default::default()
        },
        modules,
        ..Default::default()
    }
}
const BODY: &str = "Процедура Обработать() Экспорт\nКонецПроцедуры\n";

#[test]
fn ordinary_renamed_deleted_files_and_two_module_object_filters() {
    let repo = Repo::new();
    repo.write("Старый.bsl", BODY);
    repo.write("Удалён.bsl", BODY);
    repo.commit("2025-01-31T12:00:00Z", "1111 начало");
    repo.git(&["mv", "Старый.bsl", "Новый.bsl"]);
    repo.commit("2025-02-01T12:00:00Z", "исправление 22222 в середине");
    repo.git(&["rm", "Удалён.bsl"]);
    repo.write("Новый.bsl", &format!("{BODY}// Правка\n"));
    repo.commit("2025-02-02T12:00:00Z", "1234567 слишком длинное число");
    repo.write("Объект.bsl", BODY);
    repo.commit("2025-02-03T12:00:00Z", "без номера");
    let history = read(repo.path(), "HEAD", 12, None).unwrap().history;
    assert_eq!(history.commits.len(), 4);
    let model = snapshot(vec![
        module("Новый.bsl", "Document.Заказ", Some("ManagerModule")),
        module("Объект.bsl", "Document.Заказ", Some("ObjectModule")),
    ]);
    let mut settings = HistorySettings {
        max_objects_per_commit: 1,
        ..HistorySettings::default()
    };
    let info = metrics(&history, &model, &settings);
    assert_eq!(
        (info.commits_total, info.commits_used, info.commits_with_task),
        (4, 4, 2)
    );
    assert_eq!(
        info.modules,
        [
            ModuleHistory {
                module: model.modules[0].key.clone(),
                commits: 3,
                tasks: 2,
                ..Default::default()
            },
            ModuleHistory {
                module: model.modules[1].key.clone(),
                commits: 1,
                tasks: 0,
                ..Default::default()
            },
        ]
    );
    settings.max_files_per_commit = 1;
    let info = metrics(&history, &model, &settings);
    // The first and third commits each include two BSL files, including the deleted one.
    assert_eq!(
        (info.commits_total, info.commits_used, info.commits_with_task),
        (4, 2, 1)
    );
    assert_eq!(
        info.modules
            .iter()
            .map(|m| (m.commits, m.tasks))
            .collect::<Vec<_>>(),
        [(1, 1), (1, 0)]
    );
}

#[test]
fn merge_branch_task_is_inherited_only_by_commits_it_brought() {
    let repo = Repo::new();
    repo.write("А.bsl", BODY);
    let root = repo.commit("2025-01-01T00:00:00Z", "без номера");
    repo.git(&["checkout", "-b", "feature/43210"]);
    repo.write("А.bsl", &format!("{BODY}// Первая\n"));
    let branch = repo.commit("2025-01-02T00:00:00Z", "без номера задачи");
    repo.write("А.bsl", &format!("{BODY}// Вторая\n"));
    let own = repo.commit("2025-01-03T00:00:00Z", "изменение 9876 отдельно");
    repo.git(&["checkout", "main"]);
    repo.write("Б.bsl", BODY);
    let main = repo.commit("2025-01-04T00:00:00Z", "тоже без номера");
    repo.merge(
        "feature/43210",
        "2025-01-05T00:00:00Z",
        "Merge branch 'feature/43210' into 'main'",
    );
    let history = read(repo.path(), "HEAD", 12, None).unwrap().history;
    let tasks = bsla_history::tasks(&history, &HistorySettings::default());
    assert_eq!(tasks.get(&branch).map(String::as_str), Some("43210"));
    assert_eq!(tasks.get(&own).map(String::as_str), Some("9876"));
    assert_eq!(tasks.get(&root), None);
    assert_eq!(tasks.get(&main), None);
    let model = snapshot(vec![
        module("А.bsl", "CommonModule.А", None),
        module("Б.bsl", "CommonModule.Б", None),
    ]);
    let info = metrics(&history, &model, &HistorySettings::default());
    assert_eq!(
        (info.commits_total, info.commits_used, info.commits_with_task),
        (4, 4, 2)
    );
    assert_eq!(
        info.modules
            .iter()
            .map(|m| (m.commits, m.tasks))
            .collect::<Vec<_>>(),
        [(3, 2), (1, 0)]
    );
    let settings = HistorySettings {
        max_objects_per_commit: 0,
        ..HistorySettings::default()
    };
    let info = metrics(&history, &model, &settings);
    assert_eq!((info.commits_total, info.commits_used), (4, 0));
}

#[test]
fn cache_incremental_matches_full_after_commit_rename_window_shift_and_rewind() {
    let repo = Repo::new();
    let cache = tempfile::tempdir().unwrap();
    repo.write("А.bsl", BODY);
    let first = repo.commit("2024-03-01T00:00:00Z", "1000 начальный");
    let initial = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    assert_eq!(initial.mode, ReadMode::Full);
    assert_eq!(
        read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap().mode,
        ReadMode::Cached
    );
    for (index, date) in [
        "2024-03-02T00:00:00Z",
        "2024-03-03T00:00:00Z",
        "2025-03-02T00:00:00Z",
    ]
    .iter()
    .enumerate()
    {
        if index == 1 {
            repo.git(&["mv", "А.bsl", "Я.bsl"]);
        }
        if index != 1 {
            repo.write(
                if index == 0 { "А.bsl" } else { "Я.bsl" },
                &format!("{BODY}// Правка {index}\n"),
            );
        }
        repo.commit(date, "2000 следующая");
        let full = read(repo.path(), "HEAD", 12, None).unwrap();
        let cached = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
        assert_eq!(cached.mode, ReadMode::Incremental);
        assert_eq!(
            serde_json::to_vec(&cached.history).unwrap(),
            serde_json::to_vec(&full.history).unwrap()
        );
        let model = snapshot(vec![module(
            if index == 0 { "А.bsl" } else { "Я.bsl" },
            "CommonModule.А",
            None,
        )]);
        assert_eq!(
            serde_json::to_vec(&metrics(&full.history, &model, &HistorySettings::default())).unwrap(),
            serde_json::to_vec(&metrics(&cached.history, &model, &HistorySettings::default())).unwrap()
        );
        // Excluding a project reuses the index and changes the bindings again.
        let excluded = metrics(&cached.history, &snapshot(vec![]), &HistorySettings::default());
        assert_eq!(
            (
                excluded.commits_total,
                excluded.commits_used,
                excluded.modules.len()
            ),
            (0, 0, 0)
        );
        assert_eq!(
            excluded,
            metrics(&full.history, &snapshot(vec![]), &HistorySettings::default())
        );
    }
    let last = read(repo.path(), "HEAD", 12, None).unwrap();
    assert_eq!(last.history.commits.len(), 3);
    repo.git(&["checkout", "-b", "other", &first]);
    repo.write("А.bsl", &format!("{BODY}// Другая\n"));
    repo.commit("2025-03-04T00:00:00Z", "3000 другая ветка");
    let cached = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    assert_eq!(cached.mode, ReadMode::Full);
    assert_eq!(
        cached.history,
        read(repo.path(), "HEAD", 12, None).unwrap().history
    );
}

#[test]
fn object_threshold_counts_objects_not_modules_and_keeps_total() {
    let repo = Repo::new();
    for path in ["М.bsl", "О.bsl", "Б.bsl", "readme.txt"] {
        repo.write(path, BODY);
    }
    repo.commit("2025-01-01T00:00:00Z", "1234 большая правка");
    let history = read(repo.path(), "HEAD", 12, None).unwrap().history;
    let model = snapshot(vec![
        module("М.bsl", "Document.А", Some("ManagerModule")),
        module("О.bsl", "Document.А", Some("ObjectModule")),
        module("Б.bsl", "Document.Б", Some("ObjectModule")),
    ]);
    let settings = HistorySettings {
        max_objects_per_commit: 1,
        ..HistorySettings::default()
    };
    let info = metrics(&history, &model, &settings);
    assert_eq!((info.commits_total, info.commits_used), (1, 0));
    let info = metrics(
        &history,
        &model,
        &HistorySettings {
            max_objects_per_commit: 2,
            max_files_per_commit: 3,
            ..settings
        },
    );
    assert_eq!((info.commits_total, info.commits_used), (1, 1));
    assert_eq!(
        info.modules
            .iter()
            .map(|m| (m.commits, m.tasks))
            .collect::<Vec<_>>(),
        [(1, 1), (1, 1), (1, 1)]
    );
}

#[test]
fn absent_git_shallow_repository_and_invalid_revision_are_unavailable() {
    let directory = tempfile::tempdir().unwrap();
    assert_eq!(
        read(directory.path(), "HEAD", 12, None).unwrap_err().to_string(),
        "Directory is not a Git repository"
    );
    let repo = Repo::new();
    repo.write("А.bsl", BODY);
    repo.commit("2024-01-01T00:00:00Z", "1000 первая");
    repo.write("А.bsl", &format!("{BODY}// Вторая\n"));
    repo.commit("2025-01-01T00:00:00Z", "2000 вторая");
    assert!(read(repo.path(), "--all", 12, None).is_err());
    let clone = directory.path().join("clone");
    let path = fs::plain(repo.path()).to_string_lossy().replace('\\', "/");
    let source = format!("file://{}{path}", if path.starts_with('/') { "" } else { "/" });
    git(
        directory.path(),
        &["clone", "--depth", "1", &source, clone.to_str().unwrap()],
    );
    assert_eq!(
        read(&clone, "HEAD", 12, None).unwrap_err().to_string(),
        "Incomplete Git history: shallow clone. Fetch the full history with git fetch --unshallow"
    );
}

#[test]
fn task_number_boundaries_and_configured_lengths() {
    let settings = HistorySettings::default();
    for (subject, expected) in [
        ("1234 начало", Some("1234")),
        ("середина 123456 текст", Some("123456")),
        ("1234567 потом 4321", Some("4321")),
        ("1234567", None),
        ("123", None),
        ("нет", None),
    ] {
        assert_eq!(bsla_history::task_number(subject, &settings).as_deref(), expected);
    }
    assert_eq!(
        bsla_history::task_number(
            "1234 и 7654321",
            &HistorySettings {
                task_digits_min: 7,
                task_digits_max: 7,
                ..settings
            }
        )
        .as_deref(),
        Some("7654321")
    );
}

#[test]
fn removed_path_is_not_attached_to_new_file_reusing_its_name() {
    let repo = Repo::new();
    repo.write("А.bsl", BODY);
    repo.commit("2025-01-01T00:00:00Z", "1000 старый");
    repo.git(&["rm", "А.bsl"]);
    repo.commit("2025-01-02T00:00:00Z", "2000 удаление");
    repo.write("А.bsl", BODY);
    repo.commit("2025-01-03T00:00:00Z", "3000 новый");
    let history = read(repo.path(), "HEAD", 12, None).unwrap().history;
    let info = metrics(
        &history,
        &snapshot(vec![module("А.bsl", "CommonModule.А", None)]),
        &HistorySettings::default(),
    );
    assert_eq!(
        (info.commits_total, info.commits_used, info.commits_with_task),
        (1, 1, 1)
    );
    assert_eq!((info.modules[0].commits, info.modules[0].tasks), (1, 1));
}

#[test]
fn nul_protocol_preserves_tabs_newlines_and_nfc_in_paths() {
    let repo = Repo::new();
    repo.git(&["config", "core.precomposeUnicode", "false"]);
    // Windows forbids control characters in filenames.
    let path = if cfg!(windows) {
        "Е\u{308}ж.bsl"
    } else {
        "Е\u{308}ж\tстрока\n.bsl"
    };
    repo.write(path, BODY);
    repo.commit("2025-01-01T00:00:00Z", "1234 путь");
    let history = read(repo.path(), "HEAD", 12, None).unwrap().history;
    let expected = if cfg!(windows) {
        "Ёж.bsl"
    } else {
        "Ёж\tстрока\n.bsl"
    };
    assert_eq!(history.commits[0].files[0].path, expected);
    assert_eq!(expected.chars().next(), Some('\u{0401}'));
    if !cfg!(windows) {
        assert_eq!(history.commits[0].files[0].path.matches('\t').count(), 1);
        assert_eq!(history.commits[0].files[0].path.matches('\n').count(), 1);
    }
    let info = metrics(
        &history,
        &snapshot(vec![module(expected, "CommonModule.Ёж", None)]),
        &HistorySettings::default(),
    );
    assert_eq!(
        (info.commits_used, info.modules[0].commits, info.modules[0].tasks),
        (1, 1, 1)
    );
}

#[test]
fn corrupt_cache_and_backward_commit_dates_fall_back_to_full_read() {
    let repo = Repo::new();
    let cache = tempfile::tempdir().unwrap();
    repo.write("А.bsl", BODY);
    repo.commit("2025-02-01T00:00:00Z", "1000 первая");
    read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    for directory in [cache.path().join("history"), cache.path().join("history/heads")] {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                fs::write_text(path, "{truncated").unwrap();
            }
        }
    }
    let result = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    assert_eq!(result.mode, ReadMode::Full);
    assert_eq!(
        result.history,
        read(repo.path(), "HEAD", 12, None).unwrap().history
    );
    repo.write("А.bsl", &format!("{BODY}// Назад\n"));
    repo.commit("2025-01-01T00:00:00Z", "2000 дата назад");
    let result = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    assert_eq!(result.mode, ReadMode::Full);
    assert_eq!(
        result.history,
        read(repo.path(), "HEAD", 12, None).unwrap().history
    );
}

#[test]
fn old_commits_outside_window_and_test_modules_do_not_count() {
    let repo = Repo::new();
    repo.write("А.bsl", BODY);
    repo.commit("2023-12-31T23:59:59Z", "1000 старый");
    repo.write("А.bsl", &format!("{BODY}// Граница\n"));
    repo.commit("2024-01-01T00:00:00Z", "2000 граница");
    repo.write("Тест.bsl", BODY);
    repo.commit("2025-01-01T00:00:00Z", "3000 тесты");
    let history = read(repo.path(), "HEAD", 12, None).unwrap().history;
    assert_eq!(history.commits.len(), 2);
    let mut test = module("Тест.bsl", "CommonModule.Тест", None);
    test.role = ProjectRole::Test;
    let info = metrics(
        &history,
        &snapshot(vec![module("А.bsl", "CommonModule.А", None), test]),
        &HistorySettings::default(),
    );
    assert_eq!((info.commits_total, info.commits_used), (1, 1));
    assert_eq!(
        info.modules,
        [ModuleHistory {
            module: ModuleKey::new("Проект", "CommonModule.А", None),
            commits: 1,
            tasks: 1,
            ..Default::default()
        }]
    );
    assert_eq!(
        (info.since.as_str(), info.until.as_str()),
        ("2024-01-01", "2025-01-01")
    );
}

#[test]
fn cached_future_dated_ancestor_enters_later_window_identically_to_full_read() {
    let repo = Repo::new();
    let cache = tempfile::tempdir().unwrap();
    repo.write("А.bsl", BODY);
    repo.commit("2025-03-01T00:00:00Z", "1000 будущий предок");
    repo.write("А.bsl", &format!("{BODY}// Дата назад\n"));
    repo.commit("2025-02-01T00:00:00Z", "2000 голова");
    let initial = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    assert_eq!(initial.history.commits.len(), 1);
    repo.write("А.bsl", &format!("{BODY}// Дата вперёд\n"));
    repo.commit("2025-04-01T00:00:00Z", "3000 следующая голова");
    let cached = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    assert_eq!(cached.mode, ReadMode::Incremental);
    assert_eq!(cached.history.commits.len(), 3);
    assert_eq!(
        cached.history,
        read(repo.path(), "HEAD", 12, None).unwrap().history
    );
}

#[test]
fn only_first_parent_merges_supply_branch_tasks_and_cached_merge_matches_full() {
    let repo = Repo::new();
    let cache = tempfile::tempdir().unwrap();
    repo.write("readme.txt", "начало");
    repo.commit("2025-01-01T00:00:00Z", "без номера");
    repo.git(&["checkout", "-b", "feature/1111"]);
    repo.write("А.bsl", BODY);
    let a = repo.commit("2025-01-02T00:00:00Z", "первая правка");
    repo.git(&["checkout", "main"]);
    repo.merge(
        "feature/1111",
        "2025-01-03T00:00:00Z",
        "Merge branch 'feature/1111' into 'main'",
    );
    read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    repo.git(&["checkout", "-b", "feature/2222"]);
    repo.write("Б.bsl", BODY);
    let b = repo.commit("2025-01-04T00:00:00Z", "вторая правка");
    repo.git(&["checkout", "-b", "nested/3333"]);
    repo.write("В.bsl", BODY);
    let c = repo.commit("2025-01-05T00:00:00Z", "вложенная правка");
    repo.git(&["checkout", "feature/2222"]);
    repo.merge(
        "nested/3333",
        "2025-01-06T00:00:00Z",
        "Merge branch 'nested/3333' into 'feature/2222'",
    );
    repo.git(&["checkout", "main"]);
    repo.merge(
        "feature/2222",
        "2025-01-07T00:00:00Z",
        "Merge branch 'feature/2222' into 'main'",
    );
    let cached = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    assert_eq!(cached.mode, ReadMode::Incremental);
    assert_eq!(
        cached.history,
        read(repo.path(), "HEAD", 12, None).unwrap().history
    );
    let tasks = bsla_history::tasks(&cached.history, &HistorySettings::default());
    assert_eq!(tasks.get(&a).map(String::as_str), Some("1111"));
    assert_eq!(tasks.get(&b).map(String::as_str), Some("2222"));
    assert_eq!(tasks.get(&c).map(String::as_str), Some("2222"));
    let model = snapshot(vec![
        module("А.bsl", "CommonModule.А", None),
        module("Б.bsl", "CommonModule.Б", None),
        module("В.bsl", "CommonModule.В", None),
    ]);
    let info = metrics(&cached.history, &model, &HistorySettings::default());
    assert_eq!(
        (info.commits_total, info.commits_used, info.commits_with_task),
        (3, 3, 3)
    );
    assert_eq!(
        info.modules
            .iter()
            .map(|m| (m.commits, m.tasks))
            .collect::<Vec<_>>(),
        [(1, 1), (1, 1), (1, 1)]
    );
    assert!(
        serde_json::to_string(&cached.history)
            .unwrap()
            .contains("\"author\":\"Test\"")
    );
    assert!(!serde_json::to_string(&info).unwrap().contains("author"));
}

#[test]
fn merge_rename_rewinds_each_parent_independently() {
    let repo = Repo::new();
    let cache = tempfile::tempdir().unwrap();
    repo.write("А.bsl", BODY);
    repo.commit("2025-01-01T00:00:00Z", "1000 создание");
    repo.git(&["checkout", "-b", "feature/2000"]);
    repo.git(&["mv", "А.bsl", "Б.bsl"]);
    repo.commit("2025-01-02T00:00:00Z", "2000 перенос");
    repo.git(&["checkout", "main"]);
    repo.write("А.bsl", &format!("{BODY}// Правка main\n"));
    repo.commit("2025-01-03T00:00:00Z", "3000 правка");
    read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    repo.merge(
        "feature/2000",
        "2025-01-04T00:00:00Z",
        "Merge branch 'feature/2000'",
    );
    let full = read(repo.path(), "HEAD", 12, None).unwrap().history;
    assert_eq!(
        read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap().history,
        full
    );
    let info = metrics(
        &full,
        &snapshot(vec![module("Б.bsl", "CommonModule.Б", None)]),
        &HistorySettings::default(),
    );
    assert_eq!(
        (
            info.commits_total,
            info.commits_used,
            info.modules[0].commits,
            info.modules[0].tasks
        ),
        (3, 3, 3, 3)
    );
}

#[test]
fn future_and_old_intermediate_commits_preserve_paths_without_counting() {
    for intermediate in ["2025-03-01T00:00:00Z", "2023-01-01T00:00:00Z"] {
        let repo = Repo::new();
        let cache = tempfile::tempdir().unwrap();
        repo.write("А.bsl", BODY);
        repo.commit("2025-01-10T00:00:00Z", "1000 создание");
        repo.git(&["mv", "А.bsl", "Б.bsl"]);
        repo.commit(intermediate, "2000 перенос за окном");
        repo.write("Б.bsl", &format!("{BODY}// Правка\n"));
        repo.commit("2025-02-01T00:00:00Z", "3000 голова");
        let history = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap().history;
        assert_eq!(history.commits.len(), 2);
        assert_eq!(history.bridges.len(), 1);
        let info = metrics(
            &history,
            &snapshot(vec![module("Б.bsl", "CommonModule.Б", None)]),
            &HistorySettings::default(),
        );
        assert_eq!(
            (info.commits_total, info.modules[0].commits, info.modules[0].tasks),
            (2, 2, 2)
        );
        repo.write("Б.bsl", &format!("{BODY}// Ещё правка\n"));
        repo.commit("2025-04-01T00:00:00Z", "4000 новая голова");
        assert_eq!(
            read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap().history,
            read(repo.path(), "HEAD", 12, None).unwrap().history
        );
    }
}

#[test]
fn long_windows_include_epoch_and_pre_epoch_boundaries_and_root_configuration() {
    let repo = Repo::new();
    let cache = tempfile::tempdir().unwrap();
    repo.write("А.bsl", BODY);
    repo.commit("2026-01-01T00:00:00Z", "2000 начало");
    let model = snapshot(vec![module("А.bsl", "CommonModule.А", None)]);
    for months in [672, 720] {
        let before = read(repo.path(), "HEAD", months, Some(cache.path()))
            .unwrap()
            .history;
        repo.git(&["config", "log.showRoot", "false"]);
        let after = read(repo.path(), "HEAD", months, None).unwrap().history;
        assert_eq!(before, after);
        let info = metrics(&after, &model, &HistorySettings::default());
        assert_eq!(
            (info.commits_total, info.commits_used, info.modules[0].commits),
            (1, 1, 1)
        );
    }
}

#[test]
fn non_bsl_rename_chain_preserves_creation_and_only_bsl_changes_count() {
    let repo = Repo::new();
    let cache = tempfile::tempdir().unwrap();
    repo.write("А.bsl", BODY);
    repo.commit("2025-01-01T00:00:00Z", "2000 создание");
    for (index, (old, new)) in [("А.bsl", "X.tmp"), ("X.tmp", "Y.tmp"), ("Y.tmp", "Б.bsl")]
        .iter()
        .enumerate()
    {
        repo.git(&["mv", old, new]);
        repo.commit(&format!("2025-01-0{}T00:00:00Z", index + 2), "2000 перенос");
        read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    }
    let history = read(repo.path(), "HEAD", 12, None).unwrap().history;
    assert_eq!(
        history,
        read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap().history
    );
    let bound = bsla_history::bind(&history, &snapshot(vec![module("Б.bsl", "CommonModule.Б", None)]));
    assert_eq!(bound.iter().map(|c| c.files).sum::<u32>(), 3);
    let info = metrics(
        &history,
        &snapshot(vec![module("Б.bsl", "CommonModule.Б", None)]),
        &HistorySettings::default(),
    );
    // An intermediate move links revisions without counting as a BSL edit.
    assert_eq!(
        (info.commits_total, info.modules[0].commits, info.modules[0].tasks),
        (3, 3, 1)
    );
}

#[cfg(unix)]
#[test]
fn unrelated_non_utf8_paths_do_not_disable_valid_bsl_history() {
    use std::io::Write;
    use std::process::Stdio;
    let repo = Repo::new();
    repo.write("А.bsl", BODY);
    let parent = repo.commit("2025-01-01T00:00:00Z", "2000 создание");
    let mut entries = command(repo.path())
        .args(["ls-tree", "-z", "HEAD"])
        .output()
        .unwrap()
        .stdout;
    let blob = repo.git(&["rev-parse", "HEAD:А.bsl"]);
    entries.extend_from_slice(format!("100644 blob {}\tbad", blob.trim()).as_bytes());
    entries.extend_from_slice(b"\xff.txt\0");
    let mut child = command(repo.path())
        .args(["mktree", "-z"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&entries).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let tree = String::from_utf8(output.stdout).unwrap();
    let output = command(repo.path())
        .args([
            "commit-tree",
            tree.trim(),
            "-p",
            &parent,
            "-m",
            "посторонний файл",
        ])
        .env("GIT_AUTHOR_DATE", "2025-01-02T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2025-01-02T00:00:00Z")
        .output()
        .unwrap();
    assert!(output.status.success());
    let commit = String::from_utf8(output.stdout).unwrap();
    repo.git(&["update-ref", "HEAD", commit.trim()]);
    let history = read(repo.path(), "HEAD", 12, None).unwrap().history;
    let info = metrics(
        &history,
        &snapshot(vec![module("А.bsl", "CommonModule.А", None)]),
        &HistorySettings::default(),
    );
    assert_eq!(
        (info.commits_total, info.modules[0].commits, info.modules[0].tasks),
        (1, 1, 1)
    );
}

#[cfg(unix)]
#[test]
fn literal_backslash_is_distinct_from_git_directory_separator() {
    let repo = Repo::new();
    repo.write("П/Модуль.bsl", BODY);
    repo.commit("2025-01-01T00:00:00Z", "1000 настоящий модуль");
    repo.write("П\\Модуль.bsl", BODY);
    repo.commit("2025-01-02T00:00:00Z", "2000 другой файл");
    repo.write("П\\Модуль.bsl", &format!("{BODY}// Правка другого файла\n"));
    repo.commit("2025-01-03T00:00:00Z", "3000 чужая правка");
    let history = read(repo.path(), "HEAD", 12, None).unwrap().history;
    assert_eq!(
        history
            .commits
            .iter()
            .flat_map(|c| &c.files)
            .filter(|f| f.path == "П\\Модуль.bsl")
            .count(),
        2
    );
    let info = metrics(
        &history,
        &snapshot(vec![module("П/Модуль.bsl", "CommonModule.Модуль", None)]),
        &HistorySettings::default(),
    );
    assert_eq!(
        (info.commits_total, info.modules[0].commits, info.modules[0].tasks),
        (1, 1, 1)
    );
}

#[test]
fn octopus_merge_inherits_task_only_from_second_parent() {
    let repo = Repo::new();
    repo.write("readme.txt", "начало");
    repo.commit("2025-01-01T00:00:00Z", "начало");
    repo.git(&["checkout", "-b", "feature/1234"]);
    repo.write("А.bsl", BODY);
    let feature = repo.commit("2025-01-02T00:00:00Z", "изменение");
    repo.git(&["checkout", "main"]);
    repo.git(&["checkout", "-b", "cleanup"]);
    repo.write("Б.bsl", BODY);
    let cleanup = repo.commit("2025-01-03T00:00:00Z", "очистка");
    repo.git(&["checkout", "main"]);
    let output = command(repo.path())
        .args([
            "merge",
            "--no-ff",
            "feature/1234",
            "cleanup",
            "-m",
            "Merge branch 'feature/1234'",
        ])
        .env("GIT_AUTHOR_DATE", "2025-01-04T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2025-01-04T00:00:00Z")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let history = read(repo.path(), "HEAD", 12, None).unwrap().history;
    let tasks = bsla_history::tasks(&history, &HistorySettings::default());
    assert_eq!(tasks.get(&feature).map(String::as_str), Some("1234"));
    assert_eq!(tasks.get(&cleanup), None);
}

#[test]
fn repeated_task_numbers_count_once_per_module() {
    let repo = Repo::new();
    repo.write("А.bsl", BODY);
    repo.commit("2025-01-01T00:00:00Z", "2000 создание");
    repo.write("А.bsl", &format!("{BODY}// Правка\n"));
    repo.commit("2025-01-02T00:00:00Z", "2000 продолжение");
    let info = metrics(
        &read(repo.path(), "HEAD", 12, None).unwrap().history,
        &snapshot(vec![module("А.bsl", "CommonModule.А", None)]),
        &HistorySettings::default(),
    );
    assert_eq!((info.modules[0].commits, info.modules[0].tasks), (2, 1));
}

#[cfg(unix)]
#[test]
fn cached_head_does_not_walk_git_graph_again() {
    use std::os::unix::fs::PermissionsExt;
    if let Some(root) = std::env::var_os("BSLA_HISTORY_TRACE_ROOT") {
        let cache = Path::new(&root).join("cache");
        assert_eq!(
            read(Path::new(&root), "HEAD", 12, Some(&cache)).unwrap().mode,
            ReadMode::Full
        );
        assert_eq!(
            read(Path::new(&root), "HEAD", 12, Some(&cache)).unwrap().mode,
            ReadMode::Cached
        );
        return;
    }
    let repo = Repo::new();
    repo.write("А.bsl", BODY);
    repo.commit("2025-01-01T00:00:00Z", "2000 начало");
    let wrapper = tempfile::tempdir().unwrap();
    let trace = wrapper.path().join("trace");
    let executable = wrapper.path().join("git");
    let real_git = Command::new("which").arg("git").output().unwrap();
    assert!(real_git.status.success());
    let real_git = String::from_utf8(real_git.stdout).unwrap();
    fs::write_text(&executable, "#!/bin/sh\nprintf '%s\n' \"$*\" >> \"$BSLA_HISTORY_GIT_TRACE\"\nexec \"$BSLA_HISTORY_REAL_GIT\" \"$@\"\n").unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "cached_head_does_not_walk_git_graph_again",
            "--nocapture",
        ])
        .env("BSLA_HISTORY_TRACE_ROOT", repo.path())
        .env("BSLA_HISTORY_REAL_GIT", real_git.trim())
        .env("BSLA_HISTORY_GIT_TRACE", &trace)
        .env(
            "PATH",
            format!("{}:{}", wrapper.path().display(), std::env::var("PATH").unwrap()),
        )
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let calls = fs::read_text(&trace).unwrap();
    assert_eq!(
        calls.lines().filter(|line| line.contains(" log ")).count(),
        1,
        "{calls}"
    );
    assert_eq!(
        calls.lines().filter(|line| line.contains(" rev-list ")).count(),
        1,
        "{calls}"
    );
    assert_eq!(
        calls.lines().filter(|line| line.contains(" merge-base ")).count(),
        0,
        "{calls}"
    );
}

#[test]
fn task_numbers_exclude_dates_versions_and_times_but_keep_task_delimiters() {
    let settings = HistorySettings::default();
    for (text, expected) in [
        ("05.12.2026 правки", None),
        ("Обновление до 8.3.24.1548", None),
        ("2026-12-05 10481 правка", Some("10481")),
        ("10481-правка", Some("10481")),
        ("feature/10481", Some("10481")),
        ("#10481", Some("10481")),
        ("[10481]", Some("10481")),
        ("Задача 10481: ...", Some("10481")),
        ("12:30 сборка", None),
        ("12:3000 сборка 43210", Some("43210")),
        ("2026/12/05 правки", None),
        ("v1548.24 правки 54321", Some("54321")),
        // Adjacent numbers meeting the minimum length do not form a compound number.
        ("19951/20164/20416 правки #54321", Some("19951")),
        ("10481:43210", Some("10481")),
        ("1234567 #10481", Some("10481")),
        ("😀10481: исправлено", Some("10481")),
        ("сборка ２０２６", None),
    ] {
        assert_eq!(
            bsla_history::task_number(text, &settings).as_deref(),
            expected,
            "{text}"
        );
    }
    let settings = HistorySettings {
        task_digits_min: 2,
        task_digits_max: 2,
        ..Default::default()
    };
    assert_eq!(
        bsla_history::task_number("12:30 #42", &settings).as_deref(),
        // With a minimum of two digits both numbers qualify. Use the first.
        Some("12")
    );
}

#[test]
fn task_numbers_follow_subject_table() {
    let settings = HistorySettings::default();
    // Check how merge subjects affect task attribution.
    for (text, expected) in [
        ("10481 Исправление расчёта скидки", Some("10481")),
        ("Исправление расчёта скидки 10481", Some("10481")),
        ("Исправление расчёта скидки (10481)", Some("10481")),
        ("#10481 правка формы", Some("10481")),
        ("Задача 10481: правка", Some("10481")),
        ("Задача №10481", Some("10481")),
        ("task-10481 правка", Some("10481")),
        ("т24 10481 правка", Some("10481")),
        ("Т24-10481 правка", Some("10481")), // A letter precedes the short number.
        ("Правки от 05.12.2026", None),
        ("05.12.2026 18:57 правка 10481", Some("10481")),
        ("Задача 10481 от 05.12.2026", Some("10481")),
        ("2026-12-05 10481 правка", Some("10481")),
        ("Обновление до 3.1.27.14", None),
        ("Обновление до 8.3.24.1548", None),
        ("Релиз v1.1.92", None),
        ("Слияние MR !1046", None), // An adjacent ! excludes the MR number.
        ("Merge branch 'alice/10481-fix' into 'main'", Some("10481")),
        ("10481, 10482 правки", Some("10481")),
        ("10481/10482 правки", Some("10481")), // The neighboring number meets the minimum length.
        ("19951/20164/20416: правки в MR 1621", Some("19951")),
        ("переимпортировал на EDT 2026.2", None), // Short number on the right.
        ("Версия 2026", Some("2026")),            // A standalone year qualifies.
        ("1234567 #10481", Some("10481")),        // Never truncate a long number.
        ("10481:", Some("10481")),
        ("сборка ２０２６", None), // Require ASCII digits.
        ("задача 10481 (!1046)", Some("10481")),
        ("!1046 10481", Some("10481")),
        ("10481-2 вторая часть", None), // Short neighbor without a letter.
        ("2026-12-05T18:57 10481", Some("10481")),
        ("v10481", Some("10481")), // A letter next to the candidate itself is allowed.
        ("1234567", None),
    ] {
        assert_eq!(
            bsla_history::task_number(text, &settings).as_deref(),
            expected,
            "{text}"
        );
    }
}

#[test]
fn task_number_short_neighbors_respect_length_and_unicode_letters() {
    let settings = HistorySettings::default();
    for separator in ['.', '-', '/', ':'] {
        for (left, right, expected) in [
            ("123", "10481", None),
            ("10481", "123", None),
            ("1234", "10481", Some("1234")), // Exactly task_digits_min digits.
            ("10481", "1234", Some("10481")),
            ("1234567", "10481", Some("10481")), // An overlong neighbor does not count as short.
            ("10481", "1234567", Some("10481")),
            ("Т24", "10481", Some("10481")),
            ("é24", "10481", Some("10481")),
            ("中24", "10481", Some("10481")),
            ("10481", "24Б", Some("10481")),
            ("10481", "24é", Some("10481")),
            ("10481", "24中", Some("10481")),
            ("꟝24", "10481", None), // Unicode 17 does not classify this character as a letter.
            ("10481", "24꟝", None),
            ("_24", "10481", None),  // An underscore on either side is not a letter.
            ("😀24", "10481", None), // An emoji is not a letter.
            ("10481", "24_", None),  // An underscore is not a letter.
        ] {
            let text = format!("{left}{separator}{right}");
            assert_eq!(
                bsla_history::task_number(&text, &settings).as_deref(),
                expected,
                "{text}"
            );
        }
    }
    let settings = HistorySettings {
        task_digits_min: 5,
        task_digits_max: 6,
        ..settings
    };
    for (text, expected) in [
        ("1234/10481", None), // Four digits fall short of the minimum of five.
        ("10481/1234", None),
        ("Б1234/10481", Some("10481")),
        ("10481/1234Б", Some("10481")),
        ("!10481 #10482", Some("10482")),
        ("! 10481", Some("10481")),  // Only an adjacent ! excludes the number.
        ("MR 10481", Some("10481")), // MR has no special handling.
    ] {
        assert_eq!(
            bsla_history::task_number(text, &settings).as_deref(),
            expected,
            "{text}"
        );
    }
}

#[test]
fn raw_cache_reparses_numbers_and_merge_branches() {
    let repo = Repo::new();
    let cache = tempfile::tempdir().unwrap();
    repo.write("А.bsl", BODY);
    let root = repo.commit("2026-10-01T00:00:00Z", "!1046");
    repo.git(&["checkout", "-b", "feature/10481"]);
    let inherited = repo.commit("2026-10-02T00:00:00Z", "!1046 правка");
    let own = repo.commit("2026-10-03T00:00:00Z", "Т24-10482 правка");
    repo.git(&["checkout", "main"]);
    repo.merge("feature/10481", "2026-10-04T00:00:00Z", "слияние");
    let fresh = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    let cached = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    assert_eq!(fresh.mode, ReadMode::Full);
    assert_eq!(cached.mode, ReadMode::Cached);
    assert_eq!(cached.history, fresh.history);
    // Reuse the raw graph and vary only the name in the merge subject.
    for (branch, expected) in [
        ("Т24-10481", Some("10481")),
        ("10481/15190", Some("10481")),
        ("!1046/10481", Some("10481")),
        ("!1046", None),
        ("2026.2", None),
        ("10481-2", None),
        ("v10481", Some("10481")),
    ] {
        let mut history = cached.history.clone();
        let head = history.head.clone();
        let merge = history.commits.iter_mut().find(|c| c.sha == head).unwrap();
        merge.subject = format!("Merge branch '{branch}' into 'main'");
        let numbers = bsla_history::tasks(&history, &HistorySettings::default());
        assert_eq!(numbers.get(&root), None, "{branch}");
        assert_eq!(numbers.get(&inherited).map(String::as_str), expected, "{branch}");
        assert_eq!(numbers.get(&own).map(String::as_str), Some("10482"), "{branch}");
    }
}

#[test]
fn raw_cache_reparses_date_subjects_and_merge_branch_fallback() {
    let repo = Repo::new();
    let cache = tempfile::tempdir().unwrap();
    repo.write("А.bsl", BODY);
    let first = repo.commit("2026-10-01T00:00:00Z", "05.12.2026 правки");
    repo.git(&["checkout", "-b", "feature/10481"]);
    repo.write("А.bsl", &format!("{BODY}// Изменение\n"));
    let child = repo.commit("2026-10-02T00:00:00Z", "Обновление до 8.3.24.1548");
    repo.git(&["checkout", "main"]);
    repo.merge(
        "feature/10481",
        "2026-10-03T00:00:00Z",
        "Merge branch 'feature/10481' into 'main'",
    );
    let fresh = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    assert_eq!(fresh.mode, ReadMode::Full);
    let cached = read(repo.path(), "HEAD", 12, Some(cache.path())).unwrap();
    assert_eq!(cached.mode, ReadMode::Cached);
    assert_eq!(cached.history, fresh.history);
    let numbers = bsla_history::tasks(&cached.history, &HistorySettings::default());
    assert_eq!(numbers.get(&first), None);
    assert_eq!(numbers.get(&child).map(String::as_str), Some("10481"));
    let info = metrics(
        &cached.history,
        &snapshot(vec![module("А.bsl", "CommonModule.А", None)]),
        &HistorySettings::default(),
    );
    assert_eq!((info.commits_used, info.commits_with_task), (2, 1));
    assert_eq!((info.modules[0].commits, info.modules[0].tasks), (2, 1));
}
