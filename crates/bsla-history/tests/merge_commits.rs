#![forbid(unsafe_code)]

use anyhow::{Result, ensure};
use bsla_core::{HistorySettings, Module, ModuleKey, Snapshot};
use bsla_history::{ChangeKind, FileChange, metrics, read};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn git(root: &Path, args: &[&str], input: &str) -> Result<String> {
    let mut command = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_str().is_some_and(|key| key.starts_with("GIT_")) {
            command.env_remove(key);
        }
    }
    let mut child = command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_AUTHOR_DATE", "2026-10-01T12:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-10-01T12:00:00Z")
        .args(["-C"])
        .arg(root)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=",
        ])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    ensure!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

fn tree(root: &Path, a: u32, b: u32) -> Result<String> {
    let mut entries = String::new();
    for (name, value) in [("А", a), ("Б", b)] {
        let body = format!("Процедура Метод() Экспорт\nЗначение = {value};\nКонецПроцедуры\n");
        let blob = git(root, &["hash-object", "-w", "--stdin"], &body)?;
        entries.push_str(&format!("100644 blob {}\t{name}.bsl\n", blob.trim()));
    }
    Ok(git(root, &["mktree"], &entries)?.trim().into())
}

fn commit(root: &Path, tree: &str, parents: &[&str], subject: &str) -> Result<String> {
    let mut args = vec!["commit-tree", tree];
    for parent in parents {
        args.extend(["-p", parent]);
    }
    args.extend(["-m", subject]);
    Ok(git(root, &args, "")?.trim().into())
}

struct MergeRepository {
    directory: tempfile::TempDir,
    base: String,
    left: String,
    right: String,
    merge: String,
}

fn merge_repository() -> Result<MergeRepository> {
    let repo = tempfile::tempdir()?;
    let root = repo.path();
    git(root, &["init", "--template="], "")?;
    // Build a root (1,1), two children (2,1) and (1,2) and a merge (3,3). Both merged values differ from
    // both parents.
    let base = commit(root, &tree(root, 1, 1)?, &[], "10434 начало")?;
    let left = commit(root, &tree(root, 2, 1)?, &[&base], "15235 правка А")?;
    let right = commit(root, &tree(root, 1, 2)?, &[&base], "15236 правка Б")?;
    let merge = commit(
        root,
        &tree(root, 3, 3)?,
        &[&left, &right],
        "15237 слияние с правкой",
    )?;
    for parent in [&left, &right] {
        assert_eq!(
            git(
                root,
                &[
                    "diff-tree",
                    "-r",
                    "--no-commit-id",
                    "--name-only",
                    "-z",
                    parent,
                    &merge
                ],
                ""
            )?,
            "А.bsl\0Б.bsl\0"
        );
    }
    Ok(MergeRepository {
        directory: repo,
        base,
        left,
        right,
        merge,
    })
}

#[test]
fn merge_own_module_edits_are_excluded_from_report_counts() -> Result<()> {
    let repo = merge_repository()?;
    let history = read(repo.directory.path(), &repo.merge, 12, None)?.history;
    let snapshot = Snapshot {
        modules: ["А", "Б"]
            .map(|name| Module {
                key: ModuleKey::new("П", &format!("CommonModule.{name}"), None),
                project: "П".into(),
                owner: format!("CommonModule.{name}"),
                path: format!("{name}.bsl"),
                ..Default::default()
            })
            .into(),
        ..Default::default()
    };
    // All three ordinary commits fall within the window and below the thresholds. Each module has two
    // edits and two tasks from the root and its branch. Counting the merge would yield four commits and
    // three edits and tasks per module.
    let info = metrics(&history, &snapshot, &HistorySettings::default());
    assert_eq!(
        (info.commits_total, info.commits_used, info.commits_with_task),
        (3, 3, 3)
    );
    assert_eq!(
        info.modules
            .iter()
            .map(|m| (&m.module, m.commits, m.tasks))
            .collect::<Vec<_>>(),
        snapshot
            .modules
            .iter()
            .map(|m| (&m.key, 2, 2))
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn merge_source_keeps_files_empty_and_exact_changes_for_each_parent() -> Result<()> {
    let repo = merge_repository()?;
    let history = read(repo.directory.path(), &repo.merge, 12, None)?.history;
    assert_eq!(history.commits.len(), 4);
    let record = |sha: &str| {
        history
            .commits
            .iter()
            .find(|commit| commit.sha == sha)
            .ok_or_else(|| anyhow::anyhow!("Raw index lost commit {sha}"))
    };
    let changes = |kind: ChangeKind, paths: &[&str]| {
        paths
            .iter()
            .map(|path| FileChange {
                kind: kind.clone(),
                path: (*path).into(),
                previous_path: None,
            })
            .collect::<Vec<_>>()
    };
    // Ordinary commits store files. The merge stores only differences from each parent, both of which
    // contain both modules.
    assert_eq!(
        record(&repo.base)?.files,
        changes(ChangeKind::Added, &["А.bsl", "Б.bsl"])
    );
    assert_eq!(
        record(&repo.left)?.files,
        changes(ChangeKind::Modified, &["А.bsl"])
    );
    assert_eq!(
        record(&repo.right)?.files,
        changes(ChangeKind::Modified, &["Б.bsl"])
    );
    for sha in [&repo.base, &repo.left, &repo.right] {
        assert_eq!(record(sha)?.parent_changes, Vec::<Vec<FileChange>>::new());
    }
    let merge = record(&repo.merge)?;
    assert_eq!(merge.parents, [repo.left.as_str(), repo.right.as_str()]);
    assert_eq!(merge.files, []);
    let expected = changes(ChangeKind::Modified, &["А.bsl", "Б.bsl"]);
    assert_eq!(merge.parent_changes, [expected.clone(), expected]);
    Ok(())
}
