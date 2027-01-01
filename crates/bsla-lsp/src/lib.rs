#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! BSL Language Server client for startup, readiness, symbols and references.

mod client;
mod process;
pub mod uri;
pub mod wire;

pub use client::{CollectStats, Transport, collect_with_transport, collect_workspace_with_transport};
pub use process::{java_version, server_version};

use bsla_core::{LspIndex, ModuleKey, name};
use std::collections::BTreeMap;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use thiserror::Error;

/// Settings for the isolated Java process.
#[derive(Clone, Debug)]
pub struct LspConfig {
    /// Request window size. Must be positive.
    pub pipeline: u32,
    pub java: PathBuf,
    pub jar: PathBuf,
    pub jvm_args: Vec<String>,
    pub startup_timeout: Duration,
    pub request_timeout: Duration,
    pub max_passes: u32,
    pub work_dir: PathBuf,
}

/// Module whose methods to query.
#[derive(Clone, Debug)]
pub struct ModuleRequest {
    pub key: ModuleKey,
    pub rel_path: String,
}

/// Startup, protocol or index stability failure.
#[derive(Debug, Error)]
pub enum LspError {
    #[error("Java not found: {0}")]
    NoJava(String),
    #[error("BSL Language Server JAR not found: {0}")]
    NoJar(String),
    #[error("Server failed to start: {0}")]
    Startup(String),
    #[error("Server did not signal readiness before the timeout")]
    ReadinessTimeout,
    #[error("Request timed out: {0}")]
    RequestTimeout(String),
    #[error("LSP stream interrupted: {0}")]
    Stream(String),
    #[error("LSP protocol error: {0}")]
    Protocol(String),
    #[error("JSON-RPC error ({code}): {message}")]
    Rpc { code: i64, message: String },
    #[error("Index did not stabilize within the pass limit ({0})")]
    Unstable(u32),
    #[error("Filesystem error: {0}")]
    File(String),
}

/// Read references from a live server or a recorded index for caching and tests.
pub trait ReferenceProvider {
    fn references(&self, revision_root: &Path, modules: &[ModuleRequest]) -> Result<LspIndex, LspError>;
}

impl ReferenceProvider for LspIndex {
    fn references(&self, _: &Path, modules: &[ModuleRequest]) -> Result<LspIndex, LspError> {
        let keys: std::collections::BTreeSet<_> =
            modules.iter().map(|module| module.key.0.as_str()).collect();
        let mut index = self.clone();
        index.symbols.retain(|key, _| keys.contains(key.as_str()));
        index.references.retain(|key, _| {
            key.rsplit_once('#')
                .is_some_and(|(module, _)| keys.contains(module))
        });
        Ok(index)
    }
}

impl ReferenceProvider for LspConfig {
    fn references(&self, root: &Path, modules: &[ModuleRequest]) -> Result<LspIndex, LspError> {
        collect(self, root, root, modules)
    }
}

/// Collect an index with the revision root or a subdirectory as the workspace.
pub fn collect(
    cfg: &LspConfig,
    revision_root: &Path,
    workspace_root: &Path,
    modules: &[ModuleRequest],
) -> Result<LspIndex, LspError> {
    let (index, stats) = collect_excluding(cfg, revision_root, workspace_root, modules, &[])?;
    if !stats.unparsed.is_empty() {
        return Err(LspError::File(
            "Use collect_excluding to get a partial index and the unparsed list".into(),
        ));
    }
    Ok(index)
}

/// Collect measurements while excluding test project directories. The caller removes conflicting targets from
/// `modules` for the test run. Resolve `exclude_paths` against `workspace_root` and module and output paths
/// against `revision_root`.
pub fn collect_excluding(
    cfg: &LspConfig,
    revision_root: &Path,
    workspace_root: &Path,
    modules: &[ModuleRequest],
    exclude_paths: &[String],
) -> Result<(LspIndex, CollectStats), LspError> {
    let (root, workspace) = workspace_roots(revision_root, workspace_root)?;
    let version = server_version(cfg)?;
    let mut transport = process::ProcessTransport::spawn(cfg, exclude_paths)?;
    let result = collect_workspace_with_transport(&mut transport, cfg, &root, &workspace, modules, &version);
    // Attempt graceful shutdown even on error. Drop guarantees kill and wait.
    let shutdown = client::shutdown(&mut transport, cfg.request_timeout);
    match result {
        Ok(value) => {
            shutdown?;
            Ok(value)
        }
        Err(error) => Err(error),
    }
}

fn workspace_roots(revision_root: &Path, workspace_root: &Path) -> Result<(PathBuf, PathBuf), LspError> {
    let root = uri::root(revision_root)?;
    let workspace = uri::root(workspace_root)?;
    if !Path::new(&uri::normalized(&workspace)).starts_with(uri::normalized(&root)) {
        return Err(LspError::Protocol(
            "Workspace root must be within the revision root".into(),
        ));
    }
    Ok((root, workspace))
}

/// Merge production and test sites while respecting path component boundaries.
pub fn merge_runs(mut prod: LspIndex, tests: LspIndex, test_prefixes: &[String]) -> LspIndex {
    let is_test = |file: &str| {
        test_prefixes.iter().any(|prefix| {
            let prefix = prefix.trim_matches('/');
            file == prefix
                || file
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    for (key, methods) in tests.symbols {
        prod.symbols.entry(key).or_insert(methods);
    }
    let mut names = BTreeMap::new();
    for (module, methods) in &prod.symbols {
        for method in methods {
            names
                .entry((module.clone(), name::fold(method)))
                .or_insert_with(|| format!("{module}#{method}"));
        }
    }
    let mut references: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (index, test) in [(prod.references, false), (tests.references, true)] {
        for (key, locations) in index {
            let canonical = key.rsplit_once('#').map_or_else(
                || key.clone(),
                |(module, method)| {
                    names
                        .entry((module.to_owned(), name::fold(method)))
                        .or_insert_with(|| key.clone())
                        .clone()
                },
            );
            references
                .entry(canonical)
                .or_default()
                .extend(locations.into_iter().filter(|site| is_test(&site.file) == test));
        }
    }
    for locations in references.values_mut() {
        locations.sort();
        locations.dedup();
    }
    prod.references = references;
    prod
}

#[cfg(test)]
mod tests;
