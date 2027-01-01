//! Stream only EDT projects from the selected commit.

use crate::git::{Repository, project_directories, project_prefix};
use anyhow::{Context, Result, bail, ensure};
use bsla_core::fs;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;

/// Export projects from a revision and return relative paths sorted by NFC spelling.
pub fn revision(repository: &Repository, revision: &str, destination: &Path) -> Result<Vec<String>> {
    let sha = repository.resolve(revision)?;
    let files = repository.files(&sha)?;
    let projects = project_directories(&files);
    if projects.is_empty() {
        return Ok(projects);
    }
    // Preserve the original Unicode spelling for Git and use NFC for analysis.
    let raw_projects: BTreeSet<_> = files
        .iter()
        .filter(|file| file.object_type == "blob" && file.mode != "120000")
        .filter_map(|file| project_prefix(&file.raw_path))
        .map(|prefix| if prefix.is_empty() { "." } else { prefix })
        .collect();
    let selected: Vec<_> = files
        .iter()
        .filter(|file| {
            projects
                .iter()
                .any(|project| project.is_empty() || file.path.starts_with(&format!("{project}/")))
        })
        .collect();
    let mut paths = BTreeMap::new();
    for file in &selected {
        ensure!(
            file.object_type == "blob" && matches!(file.mode.as_str(), "100644" | "100755"),
            "Project tree contains a link or special file"
        );
        safe_path(&file.raw_path)?;
        // Check directories too. NFC normalization must not silently merge distinct names.
        let mut raw = String::new();
        for component in file.raw_path.split('/') {
            if !raw.is_empty() {
                raw.push('/');
            }
            raw.push_str(component);
            let normalized = fs::rel_path("", &raw);
            if let Some(previous) = paths.insert(normalized, raw.clone()) {
                ensure!(previous == raw, "Git path collision after NFC normalization");
            }
        }
    }
    std::fs::create_dir_all(fs::extended(destination)).context("Could not create the export directory")?;
    ensure_directory(destination)?;
    for file in &selected {
        let relative = safe_path(&file.path)?;
        let mut parent = destination.to_path_buf();
        for component in relative.parent().into_iter().flat_map(Path::components) {
            parent.push(component);
            if std::fs::symlink_metadata(fs::extended(&parent)).is_ok() {
                ensure_directory(&parent)?;
            }
        }
        ensure!(
            std::fs::symlink_metadata(fs::extended(destination.join(relative)))
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
            "Export file already exists"
        );
    }
    let mut child = repository
        .command()
        .args(["archive", "--format=tar", &sha, "--"])
        .args(raw_projects)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Could not start git archive")?;
    let result = match child.stdout.take() {
        Some(stdout) => unpack(stdout, destination),
        None => Err(anyhow::anyhow!("git archive did not open a data stream")),
    };
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().context("Could not wait for git archive")?;
    result?;
    ensure!(status.success(), "git archive failed: {status}");
    // The export-ignore and export-subst attributes alter archives. Analyze the tree blobs directly, streaming the
    // entire revision through one cat-file process.
    let mut child = repository
        .command()
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Could not start git cat-file")?;
    let result = (|| -> Result<()> {
        let mut input = child.stdin.take().context("git cat-file did not open stdin")?;
        let mut output = BufReader::new(child.stdout.take().context("git cat-file did not open stdout")?);
        for source in selected {
            writeln!(input, "{}", source.object_id).context("Could not request the Git blob")?;
            input.flush().context("Could not send the Git request")?;
            let mut header = String::new();
            output
                .read_line(&mut header)
                .context("Could not read the Git blob header")?;
            let fields: Vec<_> = header.split_whitespace().collect();
            ensure!(
                fields.len() == 3 && fields[0] == source.object_id && fields[1] == "blob",
                "Invalid git cat-file response"
            );
            let size: u64 = fields[2].parse().context("Invalid Git blob size")?;
            let target = destination.join(safe_path(&source.path)?);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(fs::extended(parent))
                    .context("Could not create the Git blob directory")?;
            }
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(fs::extended(target))
                .context("Could not write the Git blob")?;
            let copied = std::io::copy(&mut output.by_ref().take(size), &mut file)
                .context("Could not read the Git blob")?;
            ensure!(copied == size, "Truncated Git blob");
            let mut newline = [0];
            output
                .read_exact(&mut newline)
                .context("Truncated git cat-file response")?;
            ensure!(newline == *b"\n", "Invalid Git blob terminator");
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().context("Could not wait for git cat-file")?;
    result?;
    ensure!(status.success(), "git cat-file failed: {status}");
    Ok(projects)
}

/// Extract regular files and directories. Reject links and paths outside the root. Other processes must leave this
/// run's destination directory untouched.
pub fn unpack(reader: impl Read, destination: &Path) -> Result<()> {
    std::fs::create_dir_all(fs::extended(destination)).context("Could not create the export directory")?;
    ensure_directory(destination)?;
    let mut archive = tar::Archive::new(reader);
    for entry in archive.entries().context("Could not read the tar archive")? {
        let mut entry = entry.context("Corrupt tar entry")?;
        let kind = entry.header().entry_type();
        // Git adds a global PAX record with the commit SHA. It creates no files.
        if kind.is_pax_global_extensions() {
            continue;
        }
        let bytes = entry.path_bytes();
        let name = std::str::from_utf8(&bytes).context("Tar path is not valid UTF-8")?;
        let relative = safe_path(name)?;
        ensure!(
            kind.is_file() || kind.is_dir(),
            "Unsupported tar entry type (link or special file)"
        );
        let mut directory = destination.to_path_buf();
        let components: Vec<_> = relative.components().collect();
        let parent_count = if kind.is_dir() {
            components.len()
        } else {
            components.len().saturating_sub(1)
        };
        for component in &components[..parent_count] {
            directory.push(component);
            match std::fs::create_dir(fs::extended(&directory)) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error).context("Could not create a directory from the tar archive"),
            }
            ensure_directory(&directory)?;
        }
        if kind.is_file() {
            ensure!(!components.is_empty(), "Empty file path in tar archive");
            let target = destination.join(relative);
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(fs::extended(target))
                .context("Could not create a file from the tar archive")?;
            let size = entry.size();
            let copied = std::io::copy(&mut entry, &mut file)
                .context("Could not write a file from the tar archive")?;
            ensure!(copied == size, "Truncated file in tar archive");
        }
    }
    // Read the trailing padding so Git can finish writing to the pipe.
    std::io::copy(&mut archive.into_inner(), &mut std::io::sink())
        .context("Could not finish reading the tar stream")?;
    Ok(())
}

fn safe_path(name: &str) -> Result<PathBuf> {
    // Check Windows path syntax even when extracting on Unix.
    ensure!(
        !name.contains(['\\', ':']) && !name.starts_with('/'),
        "Absolute path in tar archive"
    );
    ensure!(
        !name.split('/').any(|part| part == ".."),
        "Tar path escapes the export directory"
    );
    let path = PathBuf::from(name);
    for component in path.components() {
        if !matches!(component, Component::Normal(_) | Component::CurDir) {
            bail!("Invalid tar path");
        }
    }
    Ok(PathBuf::from(fs::rel_path("", path)))
}

fn ensure_directory(path: &Path) -> Result<()> {
    let metadata =
        std::fs::symlink_metadata(fs::extended(path)).context("Could not inspect the export directory")?;
    ensure!(
        metadata.is_dir() && !metadata.file_type().is_symlink(),
        "Export directory contains a link or regular file"
    );
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn extraction_uses_nfc_components_even_on_normalizing_filesystems() {
        assert_eq!(
            safe_path("и\u{306}/src/и\u{306}.bsl").unwrap(),
            PathBuf::from("й/src/й.bsl")
        );
    }
}
