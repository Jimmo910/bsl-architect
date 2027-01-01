//! Cache source results and publish each complete generation atomically.

use anyhow::{Context, Result, ensure};
use bsla_core::{LspIndex, OwnExtraction, Settings, fs, hash, name};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{
    io, thread,
    time::{Duration, Instant},
};

/// Immutable revision key. Its internal representation cannot be replaced with a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheKey(String);

impl CacheKey {
    pub fn new(sha: &str, analyzer_version: &str, bsl_ls_version: &str, settings: &Settings) -> Result<Self> {
        ensure!(crate::git::is_sha(sha), "Caching requires a full commit SHA");
        let input = serde_json::to_string(&(
            sha,
            analyzer_version,
            bsl_ls_version,
            &settings.projects,
            &settings.dynamic,
            &settings.by_name,
            &settings.external,
        ))
        .context("Could not serialize the cache key")?;
        Ok(Self(hash::sha256_hex(&[&input])))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Complete pair of results, including supplementary data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedRevision {
    pub own: OwnExtraction,
    pub lsp: LspIndex,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record<T> {
    format: u32,
    key: String,
    pair: String,
    value: T,
}

#[derive(Clone, Debug)]
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    pub fn new(directory: Option<&Path>) -> Self {
        Self {
            root: directory
                .map(Path::to_path_buf)
                .unwrap_or_else(|| std::env::temp_dir().join("bsl-architect-cache")),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Treat corrupt, incomplete or unrelated entries as misses. Skip cache reads for a dirty working tree.
    pub fn load(&self, key: &CacheKey, dirty: bool) -> Option<CachedRevision> {
        if dirty {
            return None;
        }
        let root = self.root.join(key.as_str());
        let generation = fs::read_text(root.join("current")).ok()?;
        if !generation.starts_with("generation-") || generation.contains(['/', '\\', ':']) {
            return None;
        }
        let directory = root.join(generation);
        let own: Record<OwnExtraction> = read_record(&directory.join("own.json"))?;
        let lsp: Record<LspIndex> = read_record(&directory.join("lsp.json"))?;
        if own.format != 1 || lsp.format != 1 || own.key != key.0 || lsp.key != key.0 || own.pair != lsp.pair
        {
            return None;
        }
        let value = CachedRevision {
            own: own.value,
            lsp: lsp.value,
        };
        if pair_hash(&value).ok()? != own.pair || !unique_lsp_names(&value.lsp) {
            return None;
        }
        Some(value)
    }

    /// Write both files before atomically switching the pointer. Active readers can still access older
    /// generations. A dirty working tree skips even cache directory creation.
    pub fn store(&self, key: &CacheKey, dirty: bool, value: &CachedRevision) -> Result<()> {
        if dirty {
            return Ok(());
        }
        let directory = self.root.join(key.as_str());
        std::fs::create_dir_all(fs::extended(&directory)).context("Could not create the cache directory")?;
        let generation = tempfile::Builder::new()
            .prefix("generation-")
            .tempdir_in(fs::extended(&directory))
            .context("Could not create a cache generation")?;
        write_generation(generation.path(), key, value)?;
        let name = generation
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .context("Invalid cache generation name")?
            .to_owned();
        // Readers may hold this generation indefinitely after publication.
        let _ = generation.keep();
        publish(&directory, &name)?;
        Ok(())
    }
}

// A valid checksum can hide spelling variants of the same conditional declaration. A fresh index uses a single
// key.
fn unique_lsp_names(index: &LspIndex) -> bool {
    let mut references = BTreeSet::new();
    index.references.keys().all(|key| {
        key.rsplit_once('#')
            .is_some_and(|(module, method)| references.insert((module, name::fold(method))))
    }) && index.symbols.values().all(|methods| {
        let mut names = BTreeSet::new();
        methods.iter().all(|method| names.insert(name::fold(method)))
    })
}

fn write_generation(directory: &Path, key: &CacheKey, value: &CachedRevision) -> Result<()> {
    let pair = pair_hash(value)?;
    write_record(directory, "own.json", key, &pair, &value.own)?;
    write_record(directory, "lsp.json", key, &pair, &value.lsp)
}

fn publish(directory: &Path, generation: &str) -> Result<()> {
    let temporary = tempfile::NamedTempFile::new_in(fs::extended(directory))
        .context("Could not create the cache pointer")?;
    fs::write_text(temporary.path(), generation)?;
    temporary
        .as_file()
        .sync_all()
        .context("Could not save the cache pointer")?;
    // Close our handle before replacement. Readers close the file in read_text before parsing JSON, but another
    // job may still hold current.
    let temporary = temporary.into_temp_path();
    let published = replace_with_retry(
        || std::fs::rename(&temporary, fs::extended(directory.join("current"))),
        windows_replacement_conflict,
        thread::sleep,
    )
    .context("Could not replace the cache pointer atomically")?;
    if !published {
        eprintln!("Warning: skipped cache write because another process holds the pointer");
    }
    Ok(())
}

fn windows_replacement_conflict(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32))
}

// False indicates an optional write skipped after the time limit.
fn replace_with_retry(
    operation: impl FnMut() -> io::Result<()>,
    retryable: impl Fn(&io::Error) -> bool,
    pause: impl FnMut(Duration),
) -> io::Result<bool> {
    let started = Instant::now();
    replace_with_retry_elapsed(operation, retryable, pause, || started.elapsed())
}

fn replace_with_retry_elapsed(
    mut operation: impl FnMut() -> io::Result<()>,
    retryable: impl Fn(&io::Error) -> bool,
    mut pause: impl FnMut(Duration),
    mut elapsed: impl FnMut() -> Duration,
) -> io::Result<bool> {
    let budget = Duration::from_secs(2);
    let mut waited = Duration::ZERO;
    loop {
        match operation() {
            Ok(()) => return Ok(true),
            Err(error) if retryable(&error) => {
                let remaining = budget.saturating_sub(elapsed().max(waited));
                if remaining.is_zero() {
                    return Ok(false);
                }
                let delay = remaining.min(Duration::from_millis(10));
                pause(delay);
                waited += delay;
            }
            Err(error) => return Err(error),
        }
    }
}

fn pair_hash(value: &CachedRevision) -> Result<String> {
    let text = serde_json::to_string(&(&value.own, &value.lsp))
        .context("Could not serialize results for caching")?;
    Ok(hash::sha256_hex(&[&text]))
}

fn read_record<T: DeserializeOwned>(path: &Path) -> Option<Record<T>> {
    serde_json::from_str(&fs::read_text(path).ok()?).ok()
}

fn write_record<T: Serialize>(
    directory: &Path,
    name: &str,
    key: &CacheKey,
    pair: &str,
    value: &T,
) -> Result<()> {
    let record = Record {
        format: 1,
        key: key.0.clone(),
        pair: pair.into(),
        value,
    };
    let text = serde_json::to_string(&record).context("Could not serialize the cache entry")?;
    let temporary = tempfile::NamedTempFile::new_in(fs::extended(directory))
        .context("Could not create a temporary cache entry")?;
    fs::write_text(temporary.path(), &text)?;
    temporary
        .as_file()
        .sync_all()
        .context("Could not save the cache entry")?;
    temporary
        .persist(fs::extended(directory.join(name)))
        .map_err(|error| error.error)
        .context("Could not replace the cache entry atomically")?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn conditional_index_round_trips_through_cache_without_losing_keys_or_utf16_columns() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/conditional-methods/head");
        let settings = Settings::default();
        let model = bsla_model::load(&root, &settings);
        let own = bsla_bsl::extract(&root, &model, &settings);
        let key = "Рабочий:CommonModule.Расчёты";
        assert_eq!(
            own.modules
                .iter()
                .find(|m| m.key.0 == key)
                .unwrap()
                .methods
                .iter()
                .map(|m| (m.name.as_str(), m.line_start))
                .collect::<Vec<_>>(),
            vec![("Итог", 2), ("Итог", 6)]
        );
        let value = CachedRevision {
            own,
            lsp: LspIndex {
                server_version: "1.1.0-rc.10".into(),
                symbols: BTreeMap::from([(key.into(), vec!["Итог".into()])]),
                references: BTreeMap::from([
                    (
                        format!("{key}#Итог"),
                        vec![
                            bsla_core::Location {
                                file: "Рабочий/src/CommonModules/Вызовы/Module.bsl".into(),
                                line: 2,
                                col: 12,
                                end_col: 16,
                            },
                            bsla_core::Location {
                                file: "Рабочий/src/CommonModules/Вызовы/Module.bsl".into(),
                                line: 3,
                                col: 12,
                                end_col: 16,
                            },
                        ],
                    ),
                    ("Рабочий:CommonModule.Сервис#НеВызывается".into(), vec![]),
                ]),
            },
        };
        let directory = tempfile::tempdir().unwrap();
        let cache = Cache::new(Some(directory.path()));
        let key = CacheKey::new(&"a".repeat(40), "0.2.0-cli-r5", "1.1.0-rc.10", &settings).unwrap();
        cache.store(&key, false, &value).unwrap();
        assert_eq!(cache.load(&key, false), Some(value));
    }

    #[test]
    fn legacy_cli_r5_cache_with_folded_duplicate_names_is_a_miss() {
        let directory = tempfile::tempdir().unwrap();
        let cache = Cache::new(Some(directory.path()));
        let key = CacheKey::new(
            &"a".repeat(40),
            "0.2.0-cli-r5",
            "1.1.0-rc.10",
            &Settings::default(),
        )
        .unwrap();
        for (duplicate_references, duplicate_symbols) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            let mut record = value(1);
            record.lsp.symbols.insert("М".into(), vec!["Итог".into()]);
            record.lsp.references.insert("М#Итог".into(), vec![]);
            if duplicate_references {
                record.lsp.references.insert("М#ИТОГ".into(), vec![]);
            }
            if duplicate_symbols {
                record.lsp.symbols.get_mut("М").unwrap().push("ИТОГ".into());
            }
            // Legacy entry with the correct format, key and checksum.
            cache.store(&key, false, &record).unwrap();
            assert_eq!(
                cache.load(&key, false),
                if duplicate_references || duplicate_symbols {
                    None
                } else {
                    Some(record)
                }
            );
        }
    }

    fn value(number: u32) -> CachedRevision {
        CachedRevision {
            own: OwnExtraction {
                modules: vec![],
                edges: vec![],
                unresolved: vec![],
                unparsed: vec![],
                rejected: vec![],
                unbound_calls: vec![],
                literal_sites: vec![],
                unclassified_receivers: number,
                ..Default::default()
            },
            lsp: LspIndex {
                server_version: number.to_string(),
                references: BTreeMap::new(),
                symbols: BTreeMap::new(),
            },
        }
    }

    #[test]
    fn replacement_retries_conflicts_and_skips_only_exhausted_conflicts() {
        for code in [5, 32] {
            let mut attempts = 0;
            let mut pauses = Vec::new();
            let published = replace_with_retry_elapsed(
                || {
                    attempts += 1;
                    if attempts <= 3 {
                        Err(io::Error::from_raw_os_error(code))
                    } else {
                        Ok(())
                    }
                },
                |error| matches!(error.raw_os_error(), Some(5 | 32)),
                |delay| pauses.push(delay),
                || Duration::ZERO,
            )
            .unwrap();
            assert!(published);
            assert_eq!(attempts, 4);
            assert_eq!(pauses, vec![Duration::from_millis(10); 3]);
            let mut waited = Duration::ZERO;
            assert!(
                !replace_with_retry_elapsed(
                    || Err(io::Error::from_raw_os_error(code)),
                    |error| matches!(error.raw_os_error(), Some(5 | 32)),
                    |delay| waited += delay,
                    || Duration::ZERO,
                )
                .unwrap()
            );
            assert_eq!(waited, Duration::from_secs(2));
        }
        let mut attempts = 0;
        let error = replace_with_retry(
            || {
                attempts += 1;
                Err(io::Error::from_raw_os_error(2))
            },
            |error| matches!(error.raw_os_error(), Some(5 | 32)),
            |_| panic!("A non-retryable error should not cause a delay"),
        )
        .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(2));
        assert_eq!(attempts, 1);
        assert!(
            replace_with_retry(
                || Ok(()),
                |_| false,
                |_| panic!("Success should not cause a delay")
            )
            .unwrap()
        );
        assert_eq!(
            windows_replacement_conflict(&io::Error::from_raw_os_error(5)),
            cfg!(windows)
        );
        assert_eq!(
            windows_replacement_conflict(&io::Error::from_raw_os_error(32)),
            cfg!(windows)
        );
        assert!(!windows_replacement_conflict(&io::Error::from_raw_os_error(2)));
    }

    #[test]
    fn replacement_stops_when_elapsed_time_exhausts_budget_before_all_pauses() {
        let mut times = [Duration::from_millis(1995), Duration::from_secs(2)].into_iter();
        let mut pauses = Vec::new();
        let mut attempts = 0;
        let published = replace_with_retry_elapsed(
            || {
                attempts += 1;
                Err(io::Error::from_raw_os_error(32))
            },
            |error| error.raw_os_error() == Some(32),
            |delay| pauses.push(delay),
            || times.next().unwrap(),
        )
        .unwrap();
        // Leave 5 ms of the 2 s budget and let the real clock run it down.
        assert!(!published);
        assert_eq!(attempts, 2);
        assert_eq!(pauses, vec![Duration::from_millis(5)]);
    }

    #[cfg(windows)]
    #[test]
    fn occupied_pointer_skips_store_and_preserves_previous_generation() {
        use std::os::windows::fs::OpenOptionsExt;
        let directory = tempfile::tempdir().unwrap();
        let cache = Cache::new(Some(directory.path()));
        let key = CacheKey::new(&"a".repeat(40), "1", "1", &Settings::default()).unwrap();
        cache.store(&key, false, &value(1)).unwrap();
        // Read access is shared but FILE_SHARE_DELETE is unset, so replacement must wait.
        let reader = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(fs::extended(directory.path().join(key.as_str()).join("current")))
            .unwrap();
        cache.store(&key, false, &value(2)).unwrap();
        assert_eq!(cache.load(&key, false), Some(value(1)));
        drop(reader);
        cache.store(&key, false, &value(3)).unwrap();
        assert_eq!(cache.load(&key, false), Some(value(3)));
    }

    #[test]
    fn interrupted_and_interleaved_generations_preserve_a_complete_pair() {
        let directory = tempfile::tempdir().unwrap();
        let cache = Cache::new(Some(directory.path()));
        let key = CacheKey::new(&"a".repeat(40), "1", "1", &Settings::default()).unwrap();
        cache.store(&key, false, &value(0)).unwrap();
        let root = directory.path().join(key.as_str());
        let a = root.join("generation-a");
        let b = root.join("generation-b");
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let va = value(1);
        let vb = value(2);
        let ha = pair_hash(&va).unwrap();
        let hb = pair_hash(&vb).unwrap();
        write_record(&a, "own.json", &key, &ha, &va.own).unwrap();
        assert_eq!(cache.load(&key, false), Some(value(0)));
        write_record(&b, "own.json", &key, &hb, &vb.own).unwrap();
        write_record(&b, "lsp.json", &key, &hb, &vb.lsp).unwrap();
        publish(&root, "generation-b").unwrap();
        assert_eq!(cache.load(&key, false), Some(vb));
        write_record(&a, "lsp.json", &key, &ha, &va.lsp).unwrap();
        publish(&root, "generation-a").unwrap();
        assert_eq!(cache.load(&key, false), Some(va.clone()));
        let failed = root.join("generation-failed");
        std::fs::create_dir_all(failed.join("lsp.json")).unwrap();
        assert_eq!(
            write_generation(&failed, &key, &value(3))
                .unwrap_err()
                .to_string(),
            "Could not replace the cache entry atomically"
        );
        assert_eq!(cache.load(&key, false), Some(va));
    }
}
