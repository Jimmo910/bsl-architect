//! Run isolated Git commands and parse NUL-delimited records.
use crate::{ChangeKind, Commit, FileChange};
use anyhow::{Context, Result, bail, ensure};
use bsla_core::fs;
use std::{
    path::Path,
    process::{Command, Output, Stdio},
};
use unicode_normalization::UnicodeNormalization;

pub(crate) struct Git<'a>(&'a Path);
impl<'a> Git<'a> {
    pub(crate) fn new(root: &'a Path) -> Result<Self> {
        // Let Git evaluate trust with administrator settings before isolating output.
        let output = base_command(root)
            .args(["rev-parse", "--is-inside-work-tree"])
            .output()
            .context("Git unavailable: check the installation and PATH")?;
        check_repository(&output)?;
        Ok(Self(root))
    }
    fn command(&self) -> Command {
        let mut command = base_command(self.0);
        command.env("GIT_CONFIG_NOSYSTEM", "1").env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        );
        // Carry trust over only for the verified directory without wildcards.
        command.arg("-c").arg(format!(
            "safe.directory={}",
            fs::plain(self.0.canonicalize().unwrap_or_else(|_| self.0.into())).display()
        ));
        command.args([
            "-c",
            "core.quotepath=off",
            "-c",
            "log.showSignature=false",
            "-c",
            "diff.external=",
            "--no-replace-objects",
        ]);
        command
    }
    fn output(&self, args: &[&str]) -> Result<Output> {
        self.command()
            .args(args)
            .output()
            .context("Git unavailable: check the installation and PATH")
    }
    fn text(&self, args: &[&str]) -> Result<String> {
        let output = self.output(args)?;
        ensure!(
            output.status.success(),
            "Git could not read the history or revision"
        );
        String::from_utf8(output.stdout).context("Git history contains invalid UTF-8")
    }
    pub(crate) fn available(&self) -> Result<()> {
        ensure!(
            self.text(&["rev-parse", "--is-shallow-repository"])?.trim() == "false",
            "Incomplete Git history: shallow clone. Fetch the full history with git fetch --unshallow"
        );
        Ok(())
    }
    pub(crate) fn resolve(&self, revision: &str) -> Result<String> {
        let sha = self.text(&[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{revision}^{{commit}}"),
        ])?;
        let sha = sha.trim();
        ensure!(is_sha(sha), "Git returned an invalid history SHA");
        Ok(sha.into())
    }
    pub(crate) fn time(&self, head: &str) -> Result<i64> {
        self.text(&["show", "-s", "--format=%ct", head])?
            .trim()
            .parse()
            .context("Invalid history head date")
    }
    pub(crate) fn roots(&self, head: &str) -> Result<String> {
        let text = self.text(&["rev-list", "--max-parents=0", head])?;
        let mut roots: Vec<_> = text.lines().collect();
        roots.sort();
        Ok(roots.join("\n"))
    }
    pub(crate) fn ancestor(&self, old: &str, head: &str) -> Result<bool> {
        Ok(self
            .output(&["merge-base", "--is-ancestor", old, head])?
            .status
            .success())
    }
    pub(crate) fn log(&self, head: &str, old: Option<&str>) -> Result<Vec<Commit>> {
        let range = old
            .map(|old| format!("{old}..{head}"))
            .unwrap_or_else(|| head.into());
        // Filter dates in Rust to preserve links through ancestors outside the window.
        let output = self.output(&[
            "log",
            "--topo-order",
            "--root",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-notes",
            "--encoding=UTF-8",
            FORMAT,
            "--name-status",
            "-z",
            "-M",
            "-l0",
            "--diff-merges=off",
            &range,
            "--",
        ])?;
        ensure!(output.status.success(), "Git could not read the history");
        let mut commits = parse(&output.stdout)?;
        let merges: Vec<_> = commits
            .iter()
            .filter(|c| c.parents.len() > 1)
            .flat_map(|c| c.parents.iter().map(move |p| format!("{} {p}\n", c.sha)))
            .collect();
        if !merges.is_empty() {
            // Batch all diffs including empty ones. Override diff-tree parents to get exactly one diff per record
            // with an unambiguous parent SHA in the header.
            let input = tempfile::NamedTempFile::new()?;
            fs::write_text(input.path(), &merges.concat())?;
            let output = self
                .command()
                .args([
                    "diff-tree",
                    "--stdin",
                    "-r",
                    "--root",
                    "--always",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--encoding=UTF-8",
                    FORMAT,
                    "--name-status",
                    "-z",
                    "-M",
                    "-l0",
                ])
                .stdin(Stdio::from(std::fs::File::open(fs::extended(input.path()))?))
                .output()?;
            ensure!(output.status.success(), "Git could not read merge parents");
            let differences = parse(&output.stdout)?;
            let mut differences = differences.into_iter();
            for commit in commits.iter_mut().filter(|c| c.parents.len() > 1) {
                for parent in &commit.parents {
                    let difference = differences.next().context("Missing merge parent diff")?;
                    ensure!(
                        difference.sha == commit.sha && difference.parents == [parent.clone()],
                        "Invalid merge parent"
                    );
                    commit.parent_changes.push(difference.files);
                }
            }
            ensure!(differences.next().is_none(), "Unexpected extra merge parent diff");
        }
        Ok(commits)
    }
}
const FORMAT: &str = "--format=%x00%H%x00%P%x00%ct%x00%an%x00%s%x00";
fn base_command(root: &Path) -> Command {
    let mut command = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_str().is_some_and(|key| {
            key.starts_with("GIT_")
                && !matches!(
                    key,
                    "GIT_CONFIG_GLOBAL" | "GIT_CONFIG_SYSTEM" | "GIT_CONFIG_NOSYSTEM"
                )
        }) {
            command.env_remove(key);
        }
    }
    command.env("LC_ALL", "C").args(["-C"]).arg(fs::extended(root));
    command
}
fn check_repository(output: &Output) -> Result<()> {
    if !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("dubious ownership") {
        bail!("Git does not trust the directory owner: safe.directory is required for this repository");
    }
    let inside = std::str::from_utf8(&output.stdout).unwrap_or("").trim();
    ensure!(
        output.status.success() && inside == "true",
        "Directory is not a Git repository"
    );
    Ok(())
}
fn is_sha(sha: &str) -> bool {
    matches!(sha.len(), 40 | 64) && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
}
fn field<'a>(fields: &mut impl Iterator<Item = &'a [u8]>) -> Result<&'a [u8]> {
    fields.next().context("Incomplete git log record")
}
fn text(bytes: &[u8]) -> Result<&str> {
    std::str::from_utf8(bytes).context("Invalid UTF-8 in Git history field")
}
fn path(bytes: &[u8]) -> Result<String> {
    Ok(text(bytes)?.nfc().collect())
}
fn parse(bytes: &[u8]) -> Result<Vec<Commit>> {
    let mut fields = bytes.split(|byte| *byte == 0).peekable();
    let mut commits = Vec::new();
    while fields.peek().is_some() {
        while fields.peek().is_some_and(|v| v.is_empty() || *v == b"\n") {
            fields.next();
        }
        let Some(sha) = fields.next() else { break };
        let sha = text(sha)?;
        ensure!(is_sha(sha), "Invalid SHA in git log");
        let parents = text(field(&mut fields)?)?
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        ensure!(
            parents.iter().all(|sha| is_sha(sha)),
            "Invalid parents in git log"
        );
        let time = text(field(&mut fields)?)?
            .parse()
            .context("Invalid date in git log")?;
        let author = text(field(&mut fields)?)?.into();
        let subject = text(field(&mut fields)?)?.into();
        let mut files = Vec::new();
        if fields.peek().is_some_and(|v| v.is_empty()) {
            fields.next();
        }
        while fields.peek().is_some_and(|value| !value.is_empty()) {
            let status = field(&mut fields)?;
            let status = status.strip_prefix(b"\n").unwrap_or(status);
            if status.is_empty() {
                break;
            }
            let first = field(&mut fields)?;
            let kind = match status.first() {
                Some(b'A') => ChangeKind::Added,
                Some(b'M') => ChangeKind::Modified,
                Some(b'D') => ChangeKind::Deleted,
                Some(b'R') => ChangeKind::Renamed,
                Some(b'C') => ChangeKind::Copied,
                Some(b'T') => ChangeKind::TypeChanged,
                _ => bail!("Unknown change type in git log"),
            };
            let (current, previous) = if matches!(kind, ChangeKind::Renamed | ChangeKind::Copied) {
                (field(&mut fields)?, Some(first))
            } else {
                (first, None)
            };
            let bsl = current.ends_with(b".bsl") || previous.is_some_and(|p| p.ends_with(b".bsl"));
            // Keep intermediate moves to preserve the chain. Skip decoding unrelated invalid names so they cannot
            // make history unavailable.
            if bsl
                || (kind != ChangeKind::Modified
                    && text(current).is_ok()
                    && previous.is_none_or(|p| text(p).is_ok()))
            {
                files.push(FileChange {
                    kind,
                    path: path(current)?,
                    previous_path: previous.map(path).transpose()?,
                });
            }
        }
        files.sort();
        commits.push(Commit {
            sha: sha.into(),
            parents,
            time,
            author,
            subject,
            files,
            parent_changes: Vec::new(),
        });
    }
    Ok(commits)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn ownership_is_checked_before_preserving_trust_in_isolated_commands() {
        let directory = tempfile::tempdir().unwrap();
        let root = fs::plain(directory.path().canonicalize().unwrap());
        let status = base_command(&root)
            .args(["init", "--template="])
            .status()
            .unwrap();
        assert!(status.success());
        let config = directory.path().join("administrator.gitconfig");
        fs::write_text(&config, "").unwrap();
        let probe = |trusted: bool| {
            let mut command = base_command(&root);
            command
                .env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", &config);
            if trusted {
                command
                    .arg("-c")
                    .arg(format!("safe.directory={}", root.display()));
            }
            command
                .args(["rev-parse", "--is-inside-work-tree"])
                .output()
                .unwrap()
        };
        assert_eq!(
            check_repository(&probe(false)).unwrap_err().to_string(),
            "Git does not trust the directory owner: safe.directory is required for this repository"
        );
        let config_path = serde_json::to_string(&root.to_string_lossy()).unwrap();
        fs::write_text(&config, &format!("[safe]\n directory = {config_path}\n")).unwrap();
        assert_eq!(check_repository(&probe(false)).map_err(|e| e.to_string()), Ok(()));
        // Pass verified trust for the exact directory even with configuration disabled.
        let output = Git(&root)
            .command()
            .env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")
            .args(["rev-parse", "--is-inside-work-tree"])
            .output()
            .unwrap();
        assert_eq!(check_repository(&output).map_err(|e| e.to_string()), Ok(()));
        let other = tempfile::tempdir().unwrap();
        let status = base_command(other.path())
            .args(["init", "--template="])
            .status()
            .unwrap();
        assert!(status.success());
        let output = Git(&root)
            .command()
            .arg("-C")
            .arg(other.path())
            .env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")
            .args(["rev-parse", "--is-inside-work-tree"])
            .output()
            .unwrap();
        assert_eq!(
            check_repository(&output).unwrap_err().to_string(),
            "Git does not trust the directory owner: safe.directory is required for this repository"
        );
    }
}
