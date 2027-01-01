#![forbid(unsafe_code)]
//! Raw Git index, calendar window, snapshot mapping and history metrics.
mod calendar;
mod git;
mod metrics;

use anyhow::{Context, Result};
use bsla_core::{fs, hash};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub use metrics::{BoundCommit, bind, metrics, metrics_bound, task_number, tasks};

const FORMAT: &str = "history-r2";

/// The raw index is independent of project selection, thresholds and model mapping.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct History {
    pub head: String,
    pub since: i64,
    pub until: i64,
    /// Order by SHA. The parent graph preserves topology regardless of dates.
    pub commits: Vec<Commit>,
    /// Connecting ancestors outside the window maintain paths but do not count toward metrics.
    pub bridges: Vec<Commit>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub parents: Vec<String>,
    /// Committer time in UTC Unix seconds.
    pub time: i64,
    pub author: String,
    pub subject: String,
    pub files: Vec<FileChange>,
    /// Merge changes relative to each parent in parents order.
    pub parent_changes: Vec<Vec<FileChange>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileChange {
    pub kind: ChangeKind,
    pub path: String,
    pub previous_path: Option<String>,
}

impl FileChange {
    /// Count a file toward commit size if either path has a BSL extension.
    pub fn is_bsl(&self) -> bool {
        self.path.ends_with(".bsl") || self.previous_path.as_ref().is_some_and(|p| p.ends_with(".bsl"))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
}

/// Track how the index was obtained for measurements and to detect repeated log calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadMode {
    Full,
    Cached,
    Incremental,
}

#[derive(Clone, Debug)]
pub struct ReadResult {
    pub history: History,
    pub mode: ReadMode,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    key: String,
    digest: String,
    history: History,
}

/// Read history for an immutable commit. None disables cache reads and writes. Source failures make history
/// unavailable without failing the main analysis.
pub fn read(root: &Path, revision: &str, months: u32, cache: Option<&Path>) -> Result<ReadResult> {
    let git = git::Git::new(root)?;
    git.available()?;
    let head = git.resolve(revision)?;
    let until = git.time(&head)?;
    let since = calendar::since(until, months)?;
    let direct_key = hash::sha256_hex(&[FORMAT, &head, &months.to_string()]);
    let direct_path = cache.map(|cache| cache.join("history/heads").join(format!("{direct_key}.json")));
    if let Some(old) = direct_path
        .as_ref()
        .and_then(|path| load(path, &direct_key))
        .filter(|old| old.history.head == head && old.history.since == since && old.history.until == until)
    {
        return Ok(ReadResult {
            history: old.history,
            mode: ReadMode::Cached,
        });
    }
    let path = cache
        .map(|cache| -> Result<_> {
            let roots = git.roots(&head)?;
            let key = hash::sha256_hex(&[FORMAT, &roots, &months.to_string()]);
            Ok((cache.join("history").join(format!("{key}.json")), key))
        })
        .transpose()?;
    let cached = path.as_ref().and_then(|(path, key)| load(path, key));
    let (mut commits, mode) =
        if let Some(old) = cached.filter(|old| since >= old.history.since && until >= old.history.until) {
            if old.history.head == head {
                return Ok(ReadResult {
                    history: old.history,
                    mode: ReadMode::Cached,
                });
            }
            if git.ancestor(&old.history.head, &head)? {
                let mut commits = old.history.commits;
                // Incorrectly future-dated commits may fall inside the next head's window.
                commits.extend(old.history.bridges);
                commits.extend(git.log(&head, Some(&old.history.head))?);
                (commits, ReadMode::Incremental)
            } else {
                (git.log(&head, None)?, ReadMode::Full)
            }
        } else {
            (git.log(&head, None)?, ReadMode::Full)
        };
    commits.sort_by(|a, b| a.sha.cmp(&b.sha));
    commits.dedup_by(|a, b| a.sha == b.sha);
    retain_connectors(&mut commits, since);
    let (commits, bridges): (Vec<_>, Vec<_>) = commits
        .into_iter()
        .partition(|commit| commit.time >= since && commit.time <= until);
    let history = History {
        head,
        since,
        until,
        commits,
        bridges,
    };
    if let Some((path, key)) = path {
        // Caching is optional. Keep the loaded history if a write fails.
        if store(&path, &key, &history).is_err() {
            eprintln!("History: could not cache the raw index");
        }
    }
    if let Some(path) = direct_path {
        if store(&path, &direct_key, &history).is_err() {
            eprintln!("History: could not cache the head reference");
        }
    }
    Ok(ReadResult { history, mode })
}

fn load(path: &Path, key: &str) -> Option<Record> {
    let record: Record = serde_json::from_str(&fs::read_text(path).ok()?).ok()?;
    let text = serde_json::to_string(&record.history).ok()?;
    (record.key == key && record.digest == hash::sha256_hex(&[&text])).then_some(record)
}

fn store(path: &Path, key: &str, history: &History) -> Result<()> {
    let directory = path.parent().context("History cache has no parent directory")?;
    std::fs::create_dir_all(fs::extended(directory))?;
    let text = serde_json::to_string(history)?;
    let record = Record {
        key: key.into(),
        digest: hash::sha256_hex(&[&text]),
        history: history.clone(),
    };
    let temporary = tempfile::NamedTempFile::new_in(fs::extended(directory))?;
    fs::write_text(temporary.path(), &serde_json::to_string(&record)?)?;
    temporary.as_file().sync_all()?;
    temporary
        .persist(fs::extended(path))
        .map_err(|error| error.error)?;
    Ok(())
}

fn retain_connectors(commits: &mut Vec<Commit>, since: i64) {
    // Keep commits in the window, future-dated ancestors and all their paths to the head. Older ancestors cannot
    // reenter as the lower bound advances.
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for commit in commits.iter() {
        for parent in &commit.parents {
            children.entry(parent).or_default().push(&commit.sha);
        }
    }
    let mut pending: Vec<_> = commits
        .iter()
        .filter(|c| c.time >= since)
        .map(|c| c.sha.as_str())
        .collect();
    let mut keep = BTreeSet::new();
    while let Some(sha) = pending.pop() {
        if keep.insert(sha) {
            pending.extend(children.get(sha).into_iter().flatten().copied());
        }
    }
    let keep: BTreeSet<String> = keep.into_iter().map(str::to_owned).collect();
    commits.retain(|c| keep.contains(&c.sha));
}
