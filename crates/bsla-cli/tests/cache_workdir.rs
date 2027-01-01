#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bsla_cli::{
    cache::{Cache, CacheKey, CachedRevision},
    workdir::WorkDir,
};
use bsla_core::{
    LiteralSite, Location, LspIndex, ModuleKey, OwnExtraction, RejectReason, RejectedCandidate, Settings,
    UnboundCall, fs,
};
use std::collections::BTreeMap;

const SHA: &str = "0123456789012345678901234567890123456789";

fn key(settings: &Settings) -> CacheKey {
    CacheKey::new(SHA, "0.1.0", "1.1.0-rc.10", settings).unwrap()
}

fn value() -> CachedRevision {
    CachedRevision {
        own: OwnExtraction {
            modules: vec![],
            edges: vec![],
            unresolved: vec![],
            unparsed: vec![],
            rejected: vec![RejectedCandidate {
                file: "Проект/Модуль.bsl".into(),
                method_line: 3,
                method_col: 2,
                receiver: "Локальный".into(),
                method: "Тест".into(),
                reason: RejectReason::LocalName,
            }],
            unbound_calls: vec![UnboundCall {
                from_module: ModuleKey("Проект:CommonModule.Тест".into()),
                from_method: None,
                receiver: "Внешний".into(),
                method: "Вызов".into(),
                file: "Проект/Модуль.bsl".into(),
                line: 9,
                col: 0,
                missing_method: true,
            }],
            literal_sites: vec![LiteralSite {
                file: "Проект/Модуль.bsl".into(),
                line: 10,
                col: 4,
                end_col: 20,
                text: "Тест.Метод".into(),
            }],
            unclassified_receivers: 7,
            ..Default::default()
        },
        lsp: LspIndex {
            server_version: "1.1.0-rc.10".into(),
            references: BTreeMap::from([(
                "Проект:CommonModule.Тест#Метод".into(),
                vec![Location {
                    file: "Проект/Модуль.bsl".into(),
                    line: 2,
                    col: 8,
                    end_col: 13,
                }],
            )]),
            symbols: BTreeMap::from([("Проект:CommonModule.Тест".into(), vec!["Метод".into()])]),
        },
    }
}

#[test]
fn miss_store_hit_replace_and_revision_two_roundtrip() {
    let directory = tempfile::tempdir().unwrap();
    let cache = Cache::new(Some(directory.path()));
    let key = key(&Settings::default());
    assert_eq!(cache.load(&key, false), None);
    cache.store(&key, false, &value()).unwrap();
    assert_eq!(cache.load(&key, false), Some(value()));
    assert_eq!(
        std::fs::read_dir(directory.path().join(key.as_str()))
            .unwrap()
            .count(),
        2
    );
    let mut replacement = value();
    replacement.own.unclassified_receivers = 11;
    cache.store(&key, false, &replacement).unwrap();
    assert_eq!(cache.load(&key, false), Some(replacement));
    assert_eq!(cache.root(), directory.path());
    assert_eq!(
        Cache::new(None).root(),
        std::env::temp_dir().join("bsl-architect-cache")
    );
}

#[test]
fn each_key_component_invalidates_cache() {
    let directory = tempfile::tempdir().unwrap();
    let cache = Cache::new(Some(directory.path()));
    let settings = Settings::default();
    let original = key(&settings);
    cache.store(&original, false, &value()).unwrap();
    let mut keys = vec![
        CacheKey::new(
            "1123456789012345678901234567890123456789",
            "0.1.0",
            "1.1.0-rc.10",
            &settings,
        )
        .unwrap(),
        CacheKey::new(SHA, "0.2.0", "1.1.0-rc.10", &settings).unwrap(),
        CacheKey::new(SHA, "0.1.0", "1.0.7", &settings).unwrap(),
    ];
    let mut projects = settings.clone();
    projects.projects.exclude.push("Исключить".into());
    keys.push(key(&projects));
    let mut roles = settings.clone();
    roles.projects.test_masks.push("Юнит".into());
    keys.push(key(&roles));
    let mut dynamic = settings.clone();
    dynamic.dynamic.module_accessors.push("Новый.Получить".into());
    keys.push(key(&dynamic));
    let mut by_name = settings.clone();
    by_name.by_name.any_literal = true;
    keys.push(key(&by_name));
    let mut functions = settings.clone();
    functions.by_name.functions[0].argument = 3;
    keys.push(key(&functions));
    let mut properties = settings.clone();
    properties.by_name.properties.push("Свойство".into());
    keys.push(key(&properties));
    let mut external = settings;
    external.external.modules.push("Базовый*".into());
    keys.push(key(&external));
    for changed in keys {
        assert_ne!(original, changed);
        assert_eq!(cache.load(&changed, false), None);
    }
}

#[test]
fn reporting_settings_do_not_invalidate_graph_cache_and_key_is_unambiguous() {
    let settings = Settings::default();
    let original = key(&settings);
    let mut reporting = settings.clone();
    reporting.thresholds.ce = 500;
    reporting.thresholds_test.module_lines = Some(100);
    reporting.rules.clear();
    reporting.public_api.push("Модуль.Метод".into());
    reporting.topics.clear();
    reporting.lsp.startup_timeout_s = 123;
    assert_eq!(key(&reporting), original);
    assert_ne!(
        CacheKey::new(SHA, "a\nb", "c", &settings).unwrap(),
        CacheKey::new(SHA, "a", "b\nc", &settings).unwrap()
    );
    assert_eq!(original.as_str().len(), 64);
    assert!(original.as_str().bytes().all(|b| b.is_ascii_hexdigit()));
    assert!(
        CacheKey::new("../escape", "1", "2", &settings)
            .unwrap_err()
            .to_string()
            .contains("full commit SHA")
    );
}

#[test]
fn corrupt_incomplete_foreign_and_mixed_records_are_misses() {
    let directory = tempfile::tempdir().unwrap();
    let cache = Cache::new(Some(directory.path()));
    let key = key(&Settings::default());
    let path = || {
        let root = directory.path().join(key.as_str());
        root.join(fs::read_text(root.join("current")).unwrap())
    };
    for file in ["own.json", "lsp.json"] {
        cache.store(&key, false, &value()).unwrap();
        fs::write_text(path().join(file), "{broken JSON").unwrap();
        assert_eq!(cache.load(&key, false), None);
        cache.store(&key, false, &value()).unwrap();
        let mut record: serde_json::Value =
            serde_json::from_str(&fs::read_text(path().join(file)).unwrap()).unwrap();
        record["key"] = "foreign".into();
        fs::write_text(path().join(file), &record.to_string()).unwrap();
        assert_eq!(cache.load(&key, false), None);
        cache.store(&key, false, &value()).unwrap();
        let mut record: serde_json::Value =
            serde_json::from_str(&fs::read_text(path().join(file)).unwrap()).unwrap();
        record["format"] = 999.into();
        fs::write_text(path().join(file), &record.to_string()).unwrap();
        assert_eq!(cache.load(&key, false), None);
    }
    cache.store(&key, false, &value()).unwrap();
    let own = fs::read_text(path().join("own.json")).unwrap();
    let mut next = value();
    next.own.unclassified_receivers = 123;
    cache.store(&key, false, &next).unwrap();
    fs::write_text(path().join("own.json"), &own).unwrap();
    assert_eq!(cache.load(&key, false), None);
    cache.store(&key, false, &value()).unwrap();
    let mut record: serde_json::Value =
        serde_json::from_str(&fs::read_text(path().join("own.json")).unwrap()).unwrap();
    record["value"]["unclassified_receivers"] = 999.into();
    fs::write_text(path().join("own.json"), &record.to_string()).unwrap();
    assert_eq!(cache.load(&key, false), None);
}

#[test]
fn dirty_tree_neither_reads_nor_writes_cache() {
    let directory = tempfile::tempdir().unwrap();
    let cache = Cache::new(Some(&directory.path().join("кеш")));
    let key = key(&Settings::default());
    cache.store(&key, true, &value()).unwrap();
    assert!(!cache.root().exists());
    cache.store(&key, false, &value()).unwrap();
    assert_eq!(cache.load(&key, true), None);
    let mut next = value();
    next.own.unclassified_receivers = 999;
    cache.store(&key, true, &next).unwrap();
    assert_eq!(cache.load(&key, false), Some(value()));
}

#[test]
fn cache_write_failure_is_returned() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("файл");
    fs::write_text(&root, "Занято").unwrap();
    let cache = Cache::new(Some(&root));
    assert!(
        cache
            .store(&key(&Settings::default()), false, &value())
            .unwrap_err()
            .to_string()
            .contains("cache directory")
    );
}

#[test]
fn workdir_removes_contents_on_success_and_error() {
    let parent = tempfile::tempdir().unwrap();
    let path;
    {
        let directory = WorkDir::new_in(parent.path(), false).unwrap();
        path = directory.path().to_path_buf();
        fs::write_text(path.join("база/вложенный.txt"), "База").unwrap();
        assert_eq!(fs::read_text(path.join("база/вложенный.txt")).unwrap(), "База");
    }
    assert!(!path.exists());
    fn fail(parent: &std::path::Path, path: &mut std::path::PathBuf) -> anyhow::Result<()> {
        let directory = WorkDir::new_in(parent, false)?;
        *path = directory.path().to_path_buf();
        fs::write_text(path.join("LSP/настройки.json"), "{}")?;
        anyhow::bail!("Run error")
    }
    let mut failed_path = std::path::PathBuf::new();
    assert_eq!(
        fail(parent.path(), &mut failed_path).unwrap_err().to_string(),
        "Run error"
    );
    assert!(!failed_path.exists());
}

#[test]
fn keep_temp_survives_drop_and_creation_error_is_clear() {
    let parent = tempfile::tempdir().unwrap();
    let path;
    {
        let directory = WorkDir::new_in(parent.path(), true).unwrap();
        path = directory.path().to_path_buf();
        fs::write_text(path.join("LSP/настройки.json"), "{} ").unwrap();
    }
    assert_eq!(fs::read_text(path.join("LSP/настройки.json")).unwrap(), "{} ");
    let missing = parent.path().join("нет-родителя");
    assert!(
        WorkDir::new_in(missing, false)
            .unwrap_err()
            .to_string()
            .contains("temporary run directory")
    );
}

#[test]
fn version_output_is_unchanged() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
        .arg("--version")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        concat!("bsl-architect ", env!("CARGO_PKG_VERSION"), "\n")
    );
    assert_eq!(output.stderr, Vec::<u8>::new());
}

#[test]
fn concurrent_stores_and_readers_never_observe_a_mixed_or_missing_pair() {
    let directory = tempfile::tempdir().unwrap();
    let cache = Cache::new(Some(directory.path()));
    let key = key(&Settings::default());
    let first = value();
    let mut second = value();
    second.own.unclassified_receivers = 444;
    second.lsp.server_version = "Another pair".into();
    cache.store(&key, false, &first).unwrap();
    let start = std::sync::Barrier::new(3);
    std::thread::scope(|scope| {
        for entry in [&first, &second] {
            let cache = &cache;
            let key = &key;
            let start = &start;
            scope.spawn(move || {
                start.wait();
                for _ in 0..20 {
                    cache.store(key, false, entry).unwrap();
                }
            });
        }
        start.wait();
        for _ in 0..300 {
            let loaded = cache.load(&key, false);
            assert!(
                loaded == Some(first.clone()) || loaded == Some(second.clone()),
                "{loaded:?}"
            );
        }
    });
    let loaded = cache.load(&key, false);
    assert!(loaded == Some(first) || loaded == Some(second));
}
