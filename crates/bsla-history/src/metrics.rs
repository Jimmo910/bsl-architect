//! Recompute path mappings and task numbers from the raw index.
use crate::{ChangeKind, Commit, History, calendar};
use bsla_core::{HistoryInfo, HistorySettings, ModuleHistory, ModuleKey, ProjectRole, Snapshot};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use unicode_normalization::UnicodeNormalization;

/// One regular commit mapped to current production modules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundCommit {
    pub sha: String,
    pub files: u32,
    pub modules: Vec<ModuleKey>,
    pub objects: Vec<String>,
}

type Paths = BTreeMap<String, BTreeSet<ModuleKey>>;

/// Trace paths backward through parents. Adding a file ends the previous file's history. Count deleted files only
/// toward commit size and skip excluded projects when mapping.
pub fn bind(history: &History, snapshot: &Snapshot) -> Vec<BoundCommit> {
    let commits: BTreeMap<_, _> = history
        .commits
        .iter()
        .chain(&history.bridges)
        .map(|c| (c.sha.as_str(), c))
        .collect();
    let mut children: BTreeMap<&str, usize> = commits.keys().map(|sha| (*sha, 0)).collect();
    for commit in commits.values() {
        for parent in &commit.parents {
            if let Some(count) = children.get_mut(parent.as_str()) {
                *count += 1;
            }
        }
    }
    let mut ready: BTreeSet<_> = children
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(sha, _)| *sha)
        .collect();
    let paths: Paths = snapshot
        .modules
        .iter()
        .filter(|m| m.role == ProjectRole::Production)
        .map(|m| (m.path.nfc().collect(), BTreeSet::from([m.key.clone()])))
        .collect();
    let mut states = BTreeMap::from([(history.head.as_str(), paths)]);
    let objects: BTreeMap<_, _> = snapshot
        .modules
        .iter()
        .map(|m| (m.key.clone(), format!("{}:{}", m.project, m.owner)))
        .collect();
    let mut bound = Vec::new();
    while let Some(sha) = ready.pop_first() {
        let commit = commits[sha];
        let paths = states.remove(sha).unwrap_or_default();
        if commit.parents.len() <= 1 && commit.time >= history.since && commit.time <= history.until {
            let modules: BTreeSet<_> = commit
                .files
                .iter()
                .filter(|f| f.kind != ChangeKind::Deleted && f.is_bsl())
                .filter_map(|file| paths.get(&file.path))
                .flatten()
                .cloned()
                .collect();
            bound.push(BoundCommit {
                sha: sha.into(),
                files: commit.files.iter().filter(|f| f.is_bsl()).count() as u32,
                objects: modules
                    .iter()
                    .filter_map(|m| objects.get(m))
                    .cloned()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
                modules: modules.into_iter().collect(),
            });
        }
        let mut paths = Some(paths);
        for (index, parent) in commit.parents.iter().enumerate() {
            if let Some(count) = children.get_mut(parent.as_str()) {
                let mut incoming = if index + 1 == commit.parents.len() {
                    paths.take().unwrap_or_default()
                } else {
                    paths.clone().unwrap_or_default()
                };
                rewind(
                    &mut incoming,
                    if commit.parents.len() > 1 {
                        commit.parent_changes.get(index).map(Vec::as_slice).unwrap_or(&[])
                    } else {
                        &commit.files
                    },
                );
                match states.entry(parent.as_str()) {
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(incoming);
                    }
                    std::collections::btree_map::Entry::Occupied(mut entry) => {
                        for (path, keys) in incoming {
                            entry.get_mut().entry(path).or_default().extend(keys);
                        }
                    }
                }
                *count -= 1;
                if *count == 0 {
                    ready.insert(parent.as_str());
                }
            }
        }
    }
    bound.sort_by(|a, b| a.sha.cmp(&b.sha));
    bound
}

fn rewind(paths: &mut Paths, files: &[crate::FileChange]) {
    let renames: Vec<_> = files
        .iter()
        .filter(|f| f.kind == ChangeKind::Renamed)
        .filter_map(|f| Some((f.previous_path.clone()?, paths.get(&f.path)?.clone())))
        .collect();
    for file in files {
        if matches!(
            file.kind,
            ChangeKind::Added | ChangeKind::Copied | ChangeKind::Renamed
        ) {
            paths.remove(&file.path);
        }
    }
    for (previous, keys) in renames {
        paths.entry(previous).or_default().extend(keys);
    }
}

/// First complete run of ASCII digits of the allowed length outside MR numbers, dates, versions and times.
pub fn task_number(text: &str, settings: &HistorySettings) -> Option<String> {
    let bytes = text.as_bytes();
    let separator = |byte: u8| matches!(byte, b'.' | b'-' | b'/' | b':');
    let mut at = 0;
    while at < bytes.len() {
        if !bytes[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        let start = at;
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            at += 1;
        }
        let length = (at - start) as u64;
        let compound_before = start > 0
            && separator(bytes[start - 1])
            && short_numeric_neighbor(text[..start - 1].chars().rev(), settings.task_digits_min);
        let compound_after = at < bytes.len()
            && separator(bytes[at])
            && short_numeric_neighbor(text[at + 1..].chars(), settings.task_digits_min);
        let merge_request = start > 0 && bytes[start - 1] == b'!';
        if length >= u64::from(settings.task_digits_min)
            && length <= u64::from(settings.task_digits_max)
            && !compound_before
            && !compound_after
            && !merge_request
        {
            return Some(text[start..at].to_owned());
        }
    }
    None
}

/// An adjacent short number forms a compound number if no letter appears on its other side.
fn short_numeric_neighbor(symbols: impl Iterator<Item = char>, minimum: u32) -> bool {
    let mut length = 0_u64;
    let mut other_side = None;
    for symbol in symbols {
        if !symbol.is_ascii_digit() {
            other_side = Some(symbol);
            break;
        }
        length += 1;
    }
    length > 0
        && length < u64::from(minimum)
        && !other_side.is_some_and(|symbol| symbol != '_' && bsla_core::name::identifier_start(symbol))
}

fn distances<'a>(
    start: &'a str,
    commits: &BTreeMap<&'a str, &'a Commit>,
    excluded: &BTreeSet<&str>,
) -> BTreeMap<&'a str, usize> {
    let mut found = BTreeMap::new();
    let mut queue = VecDeque::from([(start, 0)]);
    while let Some((sha, distance)) = queue.pop_front() {
        if excluded.contains(sha) || found.contains_key(sha) {
            continue;
        }
        if let Some(commit) = commits.get(sha) {
            found.insert(sha, distance);
            queue.extend(
                commit
                    .parents
                    .iter()
                    .map(|parent| (parent.as_str(), distance + 1)),
            );
        }
    }
    found
}

/// Prefer the subject, then the nearest merge on the head's first-parent chain. Compute reachability within the
/// window graph without additional Git calls.
pub fn tasks(history: &History, settings: &HistorySettings) -> BTreeMap<String, String> {
    let commits: BTreeMap<_, _> = history
        .commits
        .iter()
        .chain(&history.bridges)
        .map(|c| (c.sha.as_str(), c))
        .collect();
    let mut inherited: BTreeMap<&str, (usize, &str, String)> = BTreeMap::new();
    let mut next = Some(history.head.as_str());
    while let Some(commit) = next.and_then(|sha| commits.get(sha)) {
        next = commit.parents.first().map(String::as_str);
        if commit.parents.len() < 2 {
            continue;
        }
        let branch = commit
            .subject
            .strip_prefix("Merge branch '")
            .and_then(|s| s.split_once('\'').map(|(name, _)| name));
        let Some(task) = branch.and_then(|branch| task_number(branch, settings)) else {
            continue;
        };
        let excluded: BTreeSet<_> = distances(&commit.parents[0], &commits, &BTreeSet::new())
            .into_keys()
            .collect();
        for parent in &commit.parents[1..2] {
            for (sha, distance) in distances(parent, &commits, &excluded) {
                let candidate = (distance + 1, commit.sha.as_str(), task.clone());
                if inherited.get(sha).is_none_or(|old| candidate < *old) {
                    inherited.insert(sha, candidate);
                }
            }
        }
    }
    history
        .commits
        .iter()
        .filter_map(|commit| {
            task_number(&commit.subject, settings)
                .or_else(|| {
                    inherited
                        .get(commit.sha.as_str())
                        .map(|(_, _, task)| task.clone())
                })
                .map(|task| (commit.sha.clone(), task))
        })
        .collect()
}

/// Commits and distinct tasks per production module.
pub fn metrics(history: &History, snapshot: &Snapshot, settings: &HistorySettings) -> HistoryInfo {
    metrics_bound(history, snapshot, settings, &bind(history, snapshot))
}

/// Compute frequencies from mapped commits. All metrics share one bind result.
pub fn metrics_bound(
    history: &History,
    snapshot: &Snapshot,
    settings: &HistorySettings,
    bound: &[BoundCommit],
) -> HistoryInfo {
    let tasks = tasks(history, settings);
    let mut counts: BTreeMap<_, (u32, BTreeSet<&str>)> = snapshot
        .modules
        .iter()
        .filter(|m| m.role == ProjectRole::Production)
        .map(|m| (m.key.clone(), (0, BTreeSet::new())))
        .collect();
    let mut result = HistoryInfo {
        head: history.head.clone(),
        since: calendar::date(history.since),
        until: calendar::date(history.until),
        commits_total: 0,
        commits_used: 0,
        commits_with_task: 0,
        modules: Vec::new(),
        ..Default::default()
    };
    for commit in bound {
        if commit.modules.is_empty() {
            continue;
        }
        result.commits_total += 1;
        if !settings.includes_commit(commit.files, commit.objects.len()) {
            continue;
        }
        result.commits_used += 1;
        let task = tasks.get(&commit.sha);
        result.commits_with_task += u32::from(task.is_some());
        for module in &commit.modules {
            if let Some((commits, seen)) = counts.get_mut(module) {
                *commits += 1;
                if let Some(task) = task {
                    seen.insert(task);
                }
            }
        }
    }
    result.modules = counts
        .into_iter()
        .map(|(module, (commits, tasks))| ModuleHistory {
            module,
            commits,
            tasks: tasks.len() as u32,
            ..Default::default()
        })
        .collect();
    result
}
