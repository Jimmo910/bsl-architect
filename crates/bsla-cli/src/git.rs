//! Read revisions and working tree status through the system Git executable.

use anyhow::{Context, Result, bail, ensure};
use bsla_core::fs;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Git tree entry with an NFC-normalized path for analysis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitFile {
    pub path: String,
    pub mode: String,
    pub object_type: String,
    pub object_id: String,
    pub(crate) raw_path: String,
}

/// Repository, including a linked Git worktree.
#[derive(Clone, Debug)]
pub struct Repository {
    root: PathBuf,
}

impl Repository {
    /// Find the root from any directory in the working tree.
    pub fn discover(directory: impl AsRef<Path>) -> Result<Self> {
        let output = clean_command()
            .arg("-C")
            .arg(fs::extended(directory))
            .args(["rev-parse", "--show-toplevel"])
            .output()
            .context("Could not start git: check the installation and PATH")?;
        let root = checked_text(output, "directory is not a Git working tree")?;
        let root = root.strip_suffix('\n').unwrap_or(&root);
        let root = root.strip_suffix('\r').unwrap_or(root);
        ensure!(!root.is_empty(), "Git returned an empty repository root");
        Ok(Self { root: root.into() })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn command(&self) -> Command {
        let mut command = clean_command();
        command.arg("-C").arg(fs::extended(&self.root));
        command.arg("--literal-pathspecs");
        command
    }

    fn text(&self, arguments: &[&str]) -> Result<String> {
        String::from_utf8(self.bytes(arguments)?).context("Git returned invalid UTF-8 data")
    }

    fn bytes(&self, arguments: &[&str]) -> Result<Vec<u8>> {
        let output = self
            .command()
            .args(arguments)
            .output()
            .context("Could not start git: check the installation and PATH")?;
        checked_bytes(output, "git command failed")
    }

    /// Resolve only commits and prevent Git from treating the revision as an option.
    pub fn resolve(&self, revision: &str) -> Result<String> {
        let expression = format!("{revision}^{{commit}}");
        let sha = self.text(&["rev-parse", "--verify", "--end-of-options", &expression])?;
        let sha = sha.trim_end();
        ensure!(is_sha(sha), "Git returned an invalid revision SHA");
        Ok(sha.into())
    }

    pub fn head(&self) -> Result<String> {
        self.resolve("HEAD")
    }

    pub fn merge_base(&self, left: &str, right: &str) -> Result<String> {
        let left = self.resolve(left)?;
        let right = self.resolve(right)?;
        let sha = self.text(&["merge-base", &left, &right])?;
        let sha = sha.trim_end();
        ensure!(is_sha(sha), "Git returned an invalid merge base SHA");
        Ok(sha.into())
    }

    /// List files in a commit without reading the working tree.
    pub fn files(&self, revision: &str) -> Result<Vec<GitFile>> {
        let sha = self.resolve(revision)?;
        let output = self.bytes(&["ls-tree", "-r", "-z", "--full-tree", &sha])?;
        parse_files(&output)
    }

    /// Check staged, unstaged, untracked and ignored files in EDT projects. Inspect both paths of a rename to
    /// catch files moved out of a project.
    pub fn is_dirty(&self, projects: &[String]) -> Result<bool> {
        if projects.is_empty() {
            return Ok(false);
        }
        let status = self.bytes(&[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignored=traditional",
        ])?;
        parse_status(&status, projects)
    }
}

pub(crate) fn is_sha(sha: &str) -> bool {
    matches!(sha.len(), 40 | 64) && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn in_projects(path: &str, projects: &[String]) -> bool {
    let path = fs::rel_path("", path);
    projects.iter().any(|project| {
        let project = fs::rel_path("", project);
        project.is_empty() || project == path || path.starts_with(&format!("{project}/"))
    })
}

fn in_projects_bytes(path: &[u8], projects: &[String]) -> bool {
    // Lossy decoding is safe only for filtering. The name never leaves this function.
    in_projects(&String::from_utf8_lossy(path), projects)
}

fn clean_command() -> Command {
    let mut command = Command::new("git");
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_CONFIG",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "GIT_IMPLICIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_GRAFT_FILE",
        "GIT_SHALLOW_FILE",
        "GIT_NAMESPACE",
        "GIT_NO_REPLACE_OBJECTS",
        "GIT_REPLACE_REF_BASE",
        "GIT_PREFIX",
        "GIT_CEILING_DIRECTORIES",
        "GIT_DISCOVERY_ACROSS_FILESYSTEM",
    ] {
        command.env_remove(name);
    }
    command
}

/// Find EDT project directories by their configuration marker in the revision tree.
pub fn project_directories(files: &[GitFile]) -> Vec<String> {
    files
        .iter()
        .filter(|file| file.object_type == "blob" && file.mode != "120000")
        .filter_map(|file| project_prefix(&file.path).map(str::to_owned))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(crate) fn project_prefix(path: &str) -> Option<&str> {
    if path == "src/Configuration/Configuration.mdo" {
        Some("")
    } else {
        path.strip_suffix("/src/Configuration/Configuration.mdo")
    }
}

fn checked_text(output: Output, reason: &str) -> Result<String> {
    String::from_utf8(checked_bytes(output, reason)?).context("Git returned invalid UTF-8 data")
}

fn checked_bytes(output: Output, reason: &str) -> Result<Vec<u8>> {
    if !output.status.success() {
        let detail = String::from_utf8(output.stderr).context("Git returned a message with invalid UTF-8")?;
        bail!("Git error ({reason}): {}", detail.trim());
    }
    Ok(output.stdout)
}

fn parse_files(output: &[u8]) -> Result<Vec<GitFile>> {
    let entries: Vec<_> = output
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
        .collect();
    let mut raw = Vec::new();
    for entry in entries {
        let tab = entry
            .iter()
            .position(|byte| *byte == b'\t')
            .context("Invalid git ls-tree response")?;
        raw.push((&entry[..tab], &entry[tab + 1..]));
    }
    let projects: Vec<_> = raw
        .iter()
        .filter_map(|(_, path)| {
            std::str::from_utf8(path)
                .ok()
                .and_then(project_prefix)
                .map(str::to_owned)
        })
        .collect();
    let mut files = Vec::new();
    for (header, path) in raw {
        let path = match std::str::from_utf8(path) {
            Ok(path) => path,
            Err(_) if !in_projects_bytes(path, &projects) => continue,
            Err(error) => return Err(error).context("Path inside EDT project is not valid UTF-8"),
        };
        let header = std::str::from_utf8(header).context("Invalid git ls-tree header")?;
        let fields: Vec<_> = header.split(' ').collect();
        ensure!(fields.len() == 3, "Invalid git ls-tree header");
        files.push(GitFile {
            path: fs::rel_path("", path),
            raw_path: path.into(),
            mode: fields[0].into(),
            object_type: fields[1].into(),
            object_id: fields[2].into(),
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn parse_status(status: &[u8], projects: &[String]) -> Result<bool> {
    let mut entries = status.split(|byte| *byte == 0).filter(|entry| !entry.is_empty());
    while let Some(entry) = entries.next() {
        ensure!(
            entry.len() >= 4 && entry[2] == b' ',
            "Invalid git status response"
        );
        if in_projects_bytes(&entry[3..], projects) {
            return Ok(true);
        }
        if entry[..2].iter().any(|code| matches!(code, b'R' | b'C')) {
            let source = entries
                .next()
                .context("Git omitted the original path of a renamed file")?;
            if in_projects_bytes(source, projects) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn byte_records_ignore_invalid_names_only_outside_projects() {
        let projects = vec!["Проект".into()];
        assert!(!parse_status(b"?? outside-\xff\0", &projects).unwrap());
        let inside = ["?? Проект/".as_bytes(), b"\xff\0"].concat();
        assert!(parse_status(&inside, &projects).unwrap());
        let rename = [b"R  outside-\xff\0".as_slice(), "Проект/модуль.bsl\0".as_bytes()].concat();
        assert!(parse_status(&rename, &projects).unwrap());
        let marker = format!(
            "100644 blob {}\tПроект/src/Configuration/Configuration.mdo\0",
            "a".repeat(40)
        );
        let outside = [
            marker.as_bytes(),
            b"100644 blob 0000000000000000000000000000000000000000\toutside-\xff\0",
        ]
        .concat();
        let files = parse_files(&outside).unwrap();
        assert_eq!(
            files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(),
            ["Проект/src/Configuration/Configuration.mdo"]
        );
        let inside = [
            marker.as_bytes(),
            format!("100644 blob {}\tПроект/", "b".repeat(40)).as_bytes(),
            b"\xff\0",
        ]
        .concat();
        assert_eq!(
            parse_files(&inside).unwrap_err().to_string(),
            "Path inside EDT project is not valid UTF-8"
        );
    }
}
