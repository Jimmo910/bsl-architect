#![forbid(unsafe_code)]

use bsla_core::*;
use bsla_history::{ChangeKind, Commit, FileChange, History, bind, metrics};

fn commit(sha: &str, parents: &[&str], files: Vec<FileChange>) -> Commit {
    // The raw index retains the merge. Bindings and metrics use only ordinary commits.
    Commit {
        sha: sha.into(),
        parents: parents.iter().map(|s| (*s).into()).collect(),
        time: 10,
        author: "Проверка".into(),
        subject: "10434 правка".into(),
        files,
        parent_changes: vec![],
    }
}

#[test]
fn binding_contains_ordinary_commits_and_excludes_empty_merge_records() {
    let change = |kind| FileChange {
        kind,
        path: "Модуль.bsl".into(),
        previous_path: None,
    };
    let history = History {
        head: "merge".into(),
        since: 0,
        until: 20,
        commits: vec![
            commit("base", &[], vec![change(ChangeKind::Added)]),
            commit("feature", &["base"], vec![change(ChangeKind::Modified)]),
            commit("merge", &["base", "feature"], vec![]),
        ],
        bridges: vec![],
    };
    let key = ModuleKey::new("П", "CommonModule.Работа", None);
    let snapshot = Snapshot {
        modules: vec![Module {
            key: key.clone(),
            project: "П".into(),
            owner: "CommonModule.Работа".into(),
            path: "Модуль.bsl".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let bound = bind(&history, &snapshot);
    assert_eq!(
        bound
            .iter()
            .map(|c| (&*c.sha, c.files, c.modules.as_slice()))
            .collect::<Vec<_>>(),
        [
            ("base", 1, std::slice::from_ref(&key)),
            ("feature", 1, std::slice::from_ref(&key))
        ]
    );
    let info = metrics(&history, &snapshot, &HistorySettings::default());
    assert_eq!(
        (info.commits_total, info.commits_used, info.commits_with_task),
        (2, 2, 2)
    );
    assert_eq!(
        info.modules
            .iter()
            .map(|m| (&m.module, m.commits, m.tasks))
            .collect::<Vec<_>>(),
        [(&key, 2, 1)]
    );
}
