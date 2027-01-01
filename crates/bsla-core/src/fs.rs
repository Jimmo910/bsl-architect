//! UTF-8 I/O and normalization of relative and long paths.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

/// Read UTF-8 and strip one leading BOM. Errors include the path.
pub fn read_text(path: impl AsRef<Path>) -> Result<String> {
    let path = path.as_ref();
    let bytes =
        std::fs::read(extended(path)).with_context(|| format!("Could not read {}", display_path(path)))?;
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    String::from_utf8(bytes.to_vec()).with_context(|| format!("Invalid UTF-8 in {}", display_path(path)))
}

/// Write UTF-8 without a BOM, creating parent directories.
pub fn write_text(path: impl AsRef<Path>, text: &str) -> Result<()> {
    let path = path.as_ref();
    let destination = destination(path)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    std::fs::write(destination, text).with_context(|| format!("Could not write {}", display_path(path)))
}

/// Write UTF-8 without a BOM atomically via `write_stream`.
pub fn write_text_atomic(path: impl AsRef<Path>, text: &str) -> Result<()> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    write_stream(path, |writer| writer.write_all(text.as_bytes()))
}

/// Stream buffered output to avoid holding large reports in memory.
/// Create parent directories. The `fill` callback writes content without a BOM.
///
/// Rename a temporary file in the same directory only after flushing all bytes.
/// On failure the previous file stays intact. Clean up the temporary file
/// and report errors against the destination path.
pub fn write_stream(
    path: impl AsRef<Path>,
    fill: impl FnOnce(&mut dyn std::io::Write) -> std::io::Result<()>,
) -> Result<()> {
    use std::io::Write;
    let path = path.as_ref();
    let failure = || format!("Could not write {}", display_path(path));
    let destination = destination(path)?;
    let mut temporary = temporary_beside(&destination).with_context(failure)?;
    let written = {
        let mut writer = std::io::BufWriter::new(temporary.as_file_mut());
        fill(&mut writer).and_then(|()| writer.flush())
    };
    written
        .and_then(|()| temporary.as_file().sync_all())
        .with_context(failure)?;
    temporary
        .persist(&destination)
        .map_err(|error| error.error)
        .with_context(failure)?;
    Ok(())
}

/// Keep the temporary file on the same volume as the destination.
/// Use regular file permissions (`0666` subject to umask) instead of `0600`.
fn temporary_beside(destination: &Path) -> std::io::Result<tempfile::NamedTempFile> {
    let directory = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let prefix = format!(
        ".{}.",
        destination
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default()
    );
    let mut builder = tempfile::Builder::new();
    builder.prefix(&prefix).suffix(".tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o666));
    }
    builder.tempfile_in(directory)
}

/// Prepare a long output path and create parent directories.
fn destination(path: &Path) -> Result<PathBuf> {
    let destination = extended(path);
    if let Some(parent) = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Could not create directory {}", display_path(parent)))?;
    }
    Ok(destination)
}

/// Normalize to a root-relative NFC path with "/" separators without disk access.
/// Treat relative inputs without the root prefix as already relative to the root.
pub fn rel_path(root: impl AsRef<Path>, path: impl AsRef<Path>) -> String {
    relative_spelling(&root.as_ref().to_string_lossy(), &path.as_ref().to_string_lossy())
}

/// Strip Windows extended prefixes for display only. Preserve the I/O path.
pub fn display_path(path: impl AsRef<Path>) -> String {
    let text = path.as_ref().to_string_lossy();
    let slashes = text.replace('\\', "/");
    if let Some(unc) = slashes.strip_prefix("//?/UNC/") {
        format!(r"\\{}", unc.replace('/', r"\"))
    } else if let Some(drive) = slashes.strip_prefix("//?/") {
        drive.replace('/', r"\")
    } else {
        text.into_owned()
    }
}

/// Use ordinary Windows paths for external programs. Java 21 can read a JAR
/// manifest through an extended path from `std::fs::canonicalize` but cannot
/// load its classes. Preserve volume, device and non-Unicode paths and
/// all paths on other platforms.
pub fn plain(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    if let Some(text) = path.to_str().filter(|_| cfg!(windows)) {
        PathBuf::from(plain_windows_spelling(text))
    } else {
        path.to_path_buf()
    }
}

fn plain_windows_spelling(text: &str) -> String {
    let slashes = text.replace('\\', "/");
    if let Some(unc) = slashes.strip_prefix("//?/UNC/") {
        format!(r"\\{}", unc.replace('/', r"\"))
    } else if let Some(drive) = slashes.strip_prefix("//?/").filter(|drive| {
        drive.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && drive.as_bytes().get(1) == Some(&b':')
    }) {
        drive.replace('/', r"\")
    } else {
        text.to_owned()
    }
}

// Keep UNC server and share names out of relative components.
// Parse lexically on every platform without filesystem access.
struct LexicalPath {
    prefix: String,
    absolute: bool,
    parts: Vec<String>,
}
impl LexicalPath {
    fn parse(text: &str) -> Self {
        let text: String = text.replace('\\', "/").nfc().collect();
        let text = if let Some(unc) = text.strip_prefix("//?/UNC/") {
            format!("//{unc}")
        } else {
            text.strip_prefix("//?/").unwrap_or(&text).to_owned()
        };
        let (prefix, rest, absolute) = if let Some(unc) = text.strip_prefix("//") {
            let mut split = unc.splitn(3, '/');
            let server = split.next().unwrap_or("");
            let share = split.next().unwrap_or("");
            (format!("//{server}/{share}"), split.next().unwrap_or(""), true)
        } else if text.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && text.as_bytes().get(1) == Some(&b':')
        {
            (
                text[..2].to_owned(),
                text[2..].trim_start_matches('/'),
                text[2..].starts_with('/'),
            )
        } else {
            (
                if text.starts_with('/') { "/" } else { "" }.into(),
                text.trim_start_matches('/'),
                text.starts_with('/'),
            )
        };
        let mut parts = Vec::new();
        for part in rest.split('/') {
            match part {
                "" | "." => {}
                ".." if parts.last().is_some_and(|part| part != "..") => {
                    parts.pop();
                }
                ".." if absolute && parts.is_empty() => {}
                _ => parts.push(part.to_owned()),
            }
        }
        Self {
            prefix,
            absolute,
            parts,
        }
    }
}

fn relative_spelling(root: &str, path: &str) -> String {
    let base = LexicalPath::parse(root);
    let target = LexicalPath::parse(path);
    let same_prefix = base.prefix.eq_ignore_ascii_case(&target.prefix) && base.absolute == target.absolute;
    let common = if same_prefix {
        base.parts
            .iter()
            .zip(&target.parts)
            .take_while(|(left, right)| left == right)
            .count()
    } else {
        0
    };
    // This relative path already starts at the repository root.
    if !target.absolute && (!same_prefix || common < base.parts.len()) {
        return target.parts.join("/");
    }
    let mut result = vec![".."; base.parts.len() - common];
    result.extend(target.parts[common..].iter().map(String::as_str));
    result.join("/")
}

/// On Windows return an absolute extended path. Preserve other platforms' paths.
#[cfg(not(windows))]
pub fn extended(path: impl AsRef<Path>) -> PathBuf {
    path.as_ref().to_path_buf()
}

/// Support drive paths, UNC and already extended Windows paths.
#[cfg(windows)]
pub fn extended(path: impl AsRef<Path>) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let absolute = std::path::absolute(path.as_ref()).unwrap_or_else(|_| path.as_ref().to_path_buf());
    let wide: Vec<u16> = absolute.as_os_str().encode_wide().collect();
    let extended_prefix: Vec<u16> = "\\\\?\\".encode_utf16().collect();
    if wide.starts_with(&extended_prefix) {
        return absolute;
    }
    let unc: Vec<u16> = "\\\\".encode_utf16().collect();
    let result = if wide.starts_with(&unc) {
        "\\\\?\\UNC\\"
            .encode_utf16()
            .chain(wide[2..].iter().copied())
            .collect::<Vec<_>>()
    } else {
        extended_prefix.into_iter().chain(wide).collect()
    };
    PathBuf::from(std::ffi::OsString::from_wide(&result))
}

#[cfg(test)]
mod plain_tests {
    use super::*;

    #[test]
    fn stream_writes_all_pieces_creates_directories_and_names_the_path_on_error() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Directory/Report.json");
        write_stream(&path, |writer| {
            writer.write_all("{\"name\":".as_bytes())?;
            writer.write_all(b"1}\n")
        })
        .unwrap();
        assert_eq!(
            std::fs::read(extended(&path)).unwrap(),
            "{\"name\":1}\n".as_bytes()
        );
        let error = write_stream(&path, |_| Err(std::io::Error::other("write failed"))).unwrap_err();
        assert_eq!(
            format!("{error:#}"),
            format!("Could not write {}: write failed", display_path(&path))
        );
    }

    fn names(directory: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn failed_stream_keeps_the_previous_file_and_leaves_no_temporary_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("architecture.json");
        std::fs::write(&path, "previous report\n").unwrap();
        let error = write_stream(&path, |writer| {
            writer.write_all("{\"part\":".as_bytes())?;
            writer.flush()?;
            Err(std::io::Error::other("process killed"))
        })
        .unwrap_err();
        assert_eq!(
            format!("{error:#}"),
            format!("Could not write {}: process killed", display_path(&path))
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "previous report\n");
        assert_eq!(names(directory.path()), ["architecture.json"]);
    }

    #[test]
    fn stream_stays_beside_the_destination_until_complete_and_then_replaces_it_whole() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("architecture.json");
        write_stream(&path, |writer| {
            writer.write_all(b"1")?;
            writer.flush()?;
            // Bytes stay in a sibling temporary file until writing finishes.
            assert!(!path.exists());
            assert_eq!(names(directory.path()).len(), 1);
            Ok(())
        })
        .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "1");
        write_stream(&path, |writer| {
            writer.write_all(b"22")?;
            writer.flush()?;
            // The previous report stays intact until the rename.
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "1");
            assert_eq!(names(directory.path()).len(), 2);
            Ok(())
        })
        .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "22");
        assert_eq!(names(directory.path()), ["architecture.json"]);
    }

    #[test]
    fn atomic_text_replaces_the_file_drops_the_bom_and_leaves_only_the_target() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Output/mr-comment.md");
        write_text_atomic(&path, "first").unwrap();
        write_text_atomic(&path, "\u{feff}second\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), "second\n".as_bytes());
        assert_eq!(names(path.parent().unwrap()), ["mr-comment.md"]);
    }

    #[test]
    fn atomic_text_onto_a_directory_fails_naming_the_path_and_leaves_no_temporary_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("architecture.html");
        std::fs::create_dir(&path).unwrap();
        let error = write_text_atomic(&path, "<html></html>").unwrap_err();
        assert!(
            format!("{error:#}").starts_with(&format!("Could not write {}: ", display_path(&path))),
            "{error:#}"
        );
        assert!(path.is_dir());
        assert_eq!(names(directory.path()), ["architecture.html"]);
    }

    #[cfg(unix)]
    #[test]
    fn atomic_text_has_the_permissions_of_an_ordinary_write_not_of_a_private_temporary_file() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        let ordinary = directory.path().join("regular.txt");
        let atomic = directory.path().join("atomic.txt");
        write_text(&ordinary, "é").unwrap();
        write_text_atomic(&atomic, "é").unwrap();
        assert_eq!(
            std::fs::metadata(&atomic).unwrap().permissions().mode(),
            std::fs::metadata(&ordinary).unwrap().permissions().mode()
        );
    }

    #[test]
    fn only_drive_and_unc_prefixes_can_be_removed() {
        for (input, expected) in [
            (r"\\?\C:\Données\java.exe", r"C:\Données\java.exe"),
            (r"\\?\z:\server.jar", r"z:\server.jar"),
            (
                r"\\?\UNC\sérver\données\server.jar",
                r"\\sérver\données\server.jar",
            ),
            (
                r"\\?\Volume{GUID}\jdk\bin\java.exe",
                r"\\?\Volume{GUID}\jdk\bin\java.exe",
            ),
            (
                r"\\?\GLOBALROOT\Device\HarddiskVolume1\java.exe",
                r"\\?\GLOBALROOT\Device\HarddiskVolume1\java.exe",
            ),
            (r"\\.\PhysicalDrive0", r"\\.\PhysicalDrive0"),
            (r"\\?\1:\java.exe", r"\\?\1:\java.exe"),
            (r"C:\java.exe", r"C:\java.exe"),
            ("/données/java", "/données/java"),
        ] {
            assert_eq!(plain_windows_spelling(input), expected);
            assert_eq!(
                plain(input),
                PathBuf::from(if cfg!(windows) { expected } else { input })
            );
        }
    }
}
