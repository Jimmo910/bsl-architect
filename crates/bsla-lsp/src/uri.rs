//! File URIs with UTF-8, Windows drives and NFC path comparison.
use crate::LspError;
use percent_encoding::percent_decode_str;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;
use url::Url;

pub(crate) fn normalized(path: &Path) -> String {
    spelling(path).nfc().collect()
}

pub(crate) fn spelling(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    if let Some(unc) = path.strip_prefix("//?/UNC/") {
        format!("//{unc}")
    } else {
        path.strip_prefix("//?/").unwrap_or(&path).to_string()
    }
}

pub(crate) fn absolute(path: &Path) -> Result<PathBuf, LspError> {
    std::path::absolute(path).map_err(|error| LspError::File(error.to_string()))
}

pub(crate) fn root(path: &Path) -> Result<PathBuf, LspError> {
    std::fs::canonicalize(bsla_core::fs::extended(path)).map_err(|error| LspError::File(error.to_string()))
}

/// Encode absolute paths, including Windows drive paths on any OS.
pub fn path_to_uri(path: &Path) -> Result<String, LspError> {
    let path = spelling(path).replace('%', "%25");
    let path = path.strip_prefix("//?/").unwrap_or(&path);
    let windows = path.as_bytes().get(1) == Some(&b':') && path.as_bytes().get(2) == Some(&b'/');
    let mut url = Url::parse("file:///").map_err(|error| LspError::Protocol(error.to_string()))?;
    if windows {
        url.set_path(&format!("/{path}"));
    } else if let Some(unc) = path.strip_prefix("//") {
        let (host, tail) = unc
            .split_once('/')
            .ok_or_else(|| LspError::Protocol("Invalid UNC path".into()))?;
        url.set_host(Some(host))
            .map_err(|error| LspError::Protocol(error.to_string()))?;
        url.set_path(&format!("/{tail}"));
    } else if path.starts_with('/') {
        url.set_path(path);
    } else {
        return Err(LspError::Protocol("File URI requires an absolute path".into()));
    }
    Ok(url.into())
}

/// Decode a URI without normalizing Unicode. Preserve Windows drive letters even on Unix.
pub fn uri_to_path(uri: &str) -> Result<PathBuf, LspError> {
    let url = Url::parse(uri).map_err(|error| LspError::Protocol(error.to_string()))?;
    if url.scheme() != "file" || url.query().is_some() || url.fragment().is_some() {
        return Err(LspError::Protocol(
            "Expected a file URI without a query or fragment".into(),
        ));
    }
    let decoded = percent_decode_str(url.path())
        .decode_utf8()
        .map_err(|error| LspError::Protocol(error.to_string()))?;
    let path = decoded.into_owned();
    let path = if let Some(host) = url
        .host_str()
        .filter(|host| *host != "localhost" && !host.is_empty())
    {
        format!("//{host}{path}")
    } else if path.as_bytes().get(2) == Some(&b':') {
        path[1..].to_string()
    } else {
        path
    };
    if path.contains('\0') {
        return Err(LspError::Protocol("NUL character in URI".into()));
    }
    Ok(PathBuf::from(path))
}

pub(crate) fn relative(root: &Path, uri: &str) -> Result<Option<String>, LspError> {
    let target_path = uri_to_path(uri)?;
    // Resolve existing references to the actual file, following symbolic links.
    if let Ok(target) = std::fs::canonicalize(bsla_core::fs::extended(&target_path)) {
        let canonical_root = self::root(root)?;
        if !target.starts_with(&canonical_root) {
            return Ok(None);
        }
    }
    let target = normalized(&target_path);
    let root = normalized(root);
    let relative = Path::new(&target)
        .strip_prefix(Path::new(&root))
        .ok()
        .map(|path| bsla_core::fs::rel_path("", path));
    Ok(relative.filter(|path| !path.starts_with("../") && path != ".."))
}
