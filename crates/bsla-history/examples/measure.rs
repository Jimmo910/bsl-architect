#![forbid(unsafe_code)]
//! Measure the history source reproducibly from a saved snapshot without running LSP.
use anyhow::{Context, Result};
use bsla_core::{HistorySettings, Snapshot, fs};
use std::{collections::BTreeSet, path::Path, time::Instant};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(args.get(1).context("Repository directory required")?);
    let report = Path::new(args.get(2).context("architecture.json required")?);
    let cache = Path::new(args.get(3).context("Cache directory required")?);
    let json: serde_json::Value = serde_json::from_str(&fs::read_text(report)?)?;
    bsla_core::validate_schema_version(json.get("schema_version").and_then(serde_json::Value::as_str))
        .map_err(anyhow::Error::msg)?;
    let snapshot: Snapshot = serde_json::from_value(json["head"].clone())?;
    let revision = snapshot
        .revision
        .sha
        .as_deref()
        .context("Snapshot has no revision SHA")?;
    println!("Snapshot revision: {revision}");
    let settings = HistorySettings::default();
    for (label, cache) in [
        ("uncached", None),
        ("initial cache write", Some(cache)),
        ("cache hit", Some(cache)),
    ] {
        let started = Instant::now();
        let result = read_snapshot(root, &snapshot, settings.months, cache)?;
        let seconds = started.elapsed().as_secs_f64();
        let history = result.history;
        let started = Instant::now();
        let info = bsla_history::metrics(&history, &snapshot, &settings);
        let metrics_seconds = started.elapsed().as_secs_f64();
        let tasks = bsla_history::tasks(&history, &settings);
        let bound = bsla_history::bind(&history, &snapshot);
        let used: BTreeSet<_> = bound
            .iter()
            .filter(|c| !c.modules.is_empty() && settings.includes_commit(c.files, c.objects.len()))
            .map(|c| c.sha.as_str())
            .collect();
        let subject_tasks = history
            .commits
            .iter()
            .filter(|c| {
                used.contains(c.sha.as_str()) && bsla_history::task_number(&c.subject, &settings).is_some()
            })
            .count();
        let branch_tasks = used.iter().filter(|sha| tasks.contains_key(**sha)).count() - subject_tasks;
        let objects_only = bound
            .iter()
            .filter(|c| !c.modules.is_empty() && c.objects.len() <= 20)
            .count();
        let large_files = bound
            .iter()
            .filter(|c| !c.modules.is_empty() && c.files > 50)
            .count();
        let large_objects = bound
            .iter()
            .filter(|c| !c.modules.is_empty() && c.objects.len() > 20)
            .count();
        let with_bsl = history
            .commits
            .iter()
            .filter(|c| c.parents.len() <= 1 && c.files.iter().any(|f| f.is_bsl()))
            .count();
        let used_subject_share = if info.commits_used == 0 {
            0.0
        } else {
            subject_tasks as f64 * 100.0 / f64::from(info.commits_used)
        };
        println!(
            "Regular commits with BSL: {with_bsl}. Included commits with task numbers from subjects alone: {used_subject_share:.2}%"
        );
        println!(
            "{label}: {:?}. Read: {seconds:.6} s. Metrics: {metrics_seconds:.6} s. Entries: {}. Merges: {}. 20-object filter alone: {objects_only}. Over 50 files: {large_files}. Over 20 objects: {large_objects}. Tasks from subjects: {subject_tasks}, from branches: {branch_tasks}",
            result.mode,
            history.commits.len(),
            history.commits.iter().filter(|c| c.parents.len() > 1).count()
        );
        println!("{}", serde_json::to_string(&info)?);
    }
    Ok(())
}

fn read_snapshot(
    root: &Path,
    snapshot: &Snapshot,
    months: u32,
    cache: Option<&Path>,
) -> Result<bsla_history::ReadResult> {
    let revision = snapshot
        .revision
        .sha
        .as_deref()
        .context("Snapshot has no revision SHA")?;
    bsla_history::read(root, revision, months, cache)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::process::Command;

    #[test]
    fn measurement_reads_saved_revision_even_after_head_changes() {
        let repo = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let output = Command::new("git")
                .arg("-C")
                .arg(repo.path())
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
                .env("GIT_AUTHOR_DATE", "2025-01-01T00:00:00Z")
                .env("GIT_COMMITTER_DATE", "2025-01-01T00:00:00Z")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap()
        };
        git(&["init", "--initial-branch=main", "--template="]);
        git(&["commit", "--allow-empty", "-m", "1000 saved revision"]);
        let sha = git(&["rev-parse", "HEAD"]).trim().to_owned();
        git(&["commit", "--allow-empty", "-m", "2000 new head"]);
        let mut snapshot = Snapshot {
            revision: bsla_core::Revision {
                sha: Some(sha.clone()),
                label: "saved".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let history = read_snapshot(repo.path(), &snapshot, 12, None).unwrap().history;
        assert_eq!(history.head, sha);
        assert_eq!(history.commits.len(), 1);
        assert_eq!(history.commits[0].subject, "1000 saved revision");
        snapshot.revision.sha = None;
        assert_eq!(
            read_snapshot(repo.path(), &snapshot, 12, None)
                .unwrap_err()
                .to_string(),
            "Snapshot has no revision SHA"
        );
    }
}
