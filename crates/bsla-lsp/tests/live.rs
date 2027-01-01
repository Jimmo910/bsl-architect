#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Live server tests enabled by environment variables.
use bsla_core::{Location, ModuleKey, fs, pos::LineIndex};
use bsla_lsp::{CollectStats, LspConfig, ModuleRequest, collect_excluding, java_version};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

fn cfg(jar: PathBuf, work_dir: PathBuf) -> LspConfig {
    LspConfig {
        java: "java".into(),
        jar,
        jvm_args: vec!["-Xmx4g".into()],
        startup_timeout: Duration::from_secs(120),
        request_timeout: Duration::from_secs(15),
        max_passes: 5,
        pipeline: 32,
        work_dir,
    }
}
fn module(project: &str, name: &str) -> ModuleRequest {
    ModuleRequest {
        key: ModuleKey::new(project, &format!("CommonModule.{name}"), None),
        rel_path: format!("{project}/src/CommonModules/{name}/Module.bsl")
            .trim_start_matches('/')
            .into(),
    }
}
/// An EDT extension project with a name, UUID and common modules from the samples.
struct ExtensionProject<'a> {
    project: &'a str,
    uuid: &'a str,
    name: &'a str,
    modules: &'a [&'a str],
}
/// Write the extension's Configuration.mdo with its module list and copy the sample modules.
fn write_extension(root: &Path, fixture: &Path, extension: &ExtensionProject) {
    let modules = extension
        .modules
        .iter()
        .map(|module| format!("  <commonModules>CommonModule.{module}</commonModules>\n"))
        .collect::<Vec<_>>()
        .concat();
    let (uuid, name) = (extension.uuid, extension.name);
    fs::write_text(
        root.join(extension.project)
            .join("src/Configuration/Configuration.mdo"),
        &format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<mdclass:Configuration \
             xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" \
             xmlns:mdclassExtension=\"http://g5.1c.ru/v8/dt/metadata/mdclass/extension\" \
             uuid=\"{uuid}\">\n  <name>{name}</name>\n  \
             <configurationExtensionPurpose>AddOn</configurationExtensionPurpose>\n  \
             <scriptVariant>Russian</scriptVariant>\n{modules}</mdclass:Configuration>\n"
        ),
    )
    .unwrap();
    for module in extension.modules {
        for file in [
            format!("src/CommonModules/{module}/{module}.mdo"),
            format!("src/CommonModules/{module}/Module.bsl"),
        ] {
            fs::write_text(
                root.join(extension.project).join(&file),
                &fs::read_text(fixture.join(&file)).unwrap(),
            )
            .unwrap();
        }
    }
}
fn report(label: &str, stats: &CollectStats) {
    assert_eq!(stats.unparsed, vec![]);
    eprintln!(
        "{label}: initialize={:.3}s ready={:.3}s passes={:?} outside={}",
        stats.initialized_after.as_secs_f64(),
        stats.ready_after.as_secs_f64(),
        stats.passes.iter().map(Duration::as_secs_f64).collect::<Vec<_>>(),
        stats.outside_root
    );
}
#[test]
#[ignore = "Requires BSL_LS_JAR"]
fn fixture_exact_references_and_disabled_dynamic_accessors() {
    let jar = PathBuf::from(std::env::var_os("BSL_LS_JAR").expect("Set BSL_LS_JAR"));
    for jar in std::iter::once(jar).chain(std::env::var_os("BSL_LS_JAR_107").map(PathBuf::from)) {
        let work = tempfile::tempdir().unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let cfg = cfg(jar, work.path().into());
        assert!(java_supported(&java_version(&cfg).unwrap()));
        let (index, stats) = collect_excluding(
            &cfg,
            &root,
            &root,
            &[module("", "Целевой"), module("", "Вызовы")],
            &[],
        )
        .unwrap();
        report(&index.server_version, &stats);
        let key = ModuleKey::new("", "CommonModule.Целевой", None).0;
        let file = "src/CommonModules/Вызовы/Module.bsl";
        assert_eq!(index.symbols[&key], vec!["Сигнал", "English"]);
        assert_eq!(
            index.references[&format!("{key}#Сигнал")],
            vec![
                Location {
                    file: file.into(),
                    line: 3,
                    col: 9,
                    end_col: 15,
                },
                Location {
                    file: file.into(),
                    line: 6,
                    col: 12,
                    end_col: 18,
                }
            ]
        );
        assert_eq!(
            index.references[&format!("{key}#English")],
            vec![Location {
                file: file.into(),
                line: 11,
                col: 21,
                end_col: 28,
            }]
        );
        assert!((2..=cfg.max_passes as usize).contains(&stats.passes.len()));
        assert_eq!(stats.outside_root, 0);
    }
}

#[test]
#[ignore = "Requires BSL_LS_JAR"]
fn fixture_two_projects_use_nested_workspace_and_relative_exclusions() {
    let jar = PathBuf::from(std::env::var_os("BSL_LS_JAR").expect("Set BSL_LS_JAR"));
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("Ревизия");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    // Both EDT projects use the extension namespace and purpose. The test project lists only its own
    // modules. The server merges all extensions but selects only the first main configuration in
    // filesystem order. The CLI rejects multiple main configurations before launch.
    write_extension(
        &root,
        &fixture,
        &ExtensionProject {
            project: "Рабочий",
            uuid: "c0bf3cd0-e92e-5522-9575-70b94875efe4",
            name: "ПроверкаLSP",
            modules: &["Целевой", "Вызовы"],
        },
    );
    write_extension(
        &root,
        &fixture,
        &ExtensionProject {
            project: "Тесты",
            uuid: "d0bf3cd0-e92e-5522-9575-70b94875efe4",
            name: "ПроверкаТестов",
            modules: &["Вызовы"],
        },
    );
    let modules = [module("Рабочий", "Целевой"), module("Тесты", "Вызовы")];
    let key = format!("{}#Сигнал", modules[0].key.0);
    let config = cfg(jar, work.path().join("server-prod"));
    let (prod, _) = collect_excluding(&config, &root, &root.join("Рабочий"), &modules, &[]).unwrap();
    assert_eq!(
        prod.symbols.keys().cloned().collect::<Vec<_>>(),
        vec![modules[0].key.0.clone()]
    );
    let expected = |project: &str| {
        vec![
            Location {
                file: module(project, "Вызовы").rel_path,
                line: 3,
                col: 9,
                end_col: 15,
            },
            Location {
                file: module(project, "Вызовы").rel_path,
                line: 6,
                col: 12,
                end_col: 18,
            },
        ]
    };
    assert_eq!(prod.references[&key], expected("Рабочий"));
    let (excluded, _) = collect_excluding(
        &LspConfig {
            work_dir: work.path().join("server-excluded"),
            ..config.clone()
        },
        &root,
        &root.join("Рабочий"),
        &modules,
        &["src/CommonModules/Вызовы".into()],
    )
    .unwrap();
    assert_eq!(excluded.references[&key], vec![]);
    let (all, _) = collect_excluding(
        &LspConfig {
            work_dir: work.path().join("server-all"),
            ..config
        },
        &root,
        &root,
        &modules[..1],
        &[],
    )
    .unwrap();
    let mut both = expected("Рабочий");
    both.extend(expected("Тесты"));
    assert_eq!(all.references[&key], both);
}

#[test]
#[ignore = "Requires BSL_LS_JAR"]
fn fixture_single_cr_and_supplementary_unicode_match_core_positions() {
    let jar = PathBuf::from(std::env::var_os("BSL_LS_JAR").expect("Set BSL_LS_JAR"));
    for jar in std::iter::once(jar).chain(std::env::var_os("BSL_LS_JAR_107").map(PathBuf::from)) {
        let work = tempfile::tempdir().unwrap();
        let root = work.path().join("Мини проект");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        for path in [
            "src/Configuration/Configuration.mdo",
            "src/CommonModules/Целевой/Целевой.mdo",
            "src/CommonModules/Целевой/Module.bsl",
            "src/CommonModules/Вызовы/Вызовы.mdo",
        ] {
            fs::write_text(root.join(path), &fs::read_text(fixture.join(path)).unwrap()).unwrap();
        }
        let source = "Процедура Проверить() Экспорт\r\n\tТекст = \"😀\"; Целевой.Сигнал();\r\tЦелевой.Сигнал();\nКонецПроцедуры\n";
        let file = "src/CommonModules/Вызовы/Module.bsl";
        fs::write_text(root.join(file), source).unwrap();
        let line_index = LineIndex::new(source);
        let expected: Vec<_> = source
            .match_indices("Сигнал")
            .map(|(offset, _)| {
                let (line, col) = line_index.position(offset).unwrap();
                Location {
                    file: file.into(),
                    line,
                    col,
                    end_col: col + 6,
                }
            })
            .collect();
        assert_eq!(
            expected.iter().map(|site| site.line).collect::<Vec<_>>(),
            vec![2, 3]
        );
        let (index, stats) = collect_excluding(
            &cfg(jar, work.path().join("server")),
            &root,
            &root,
            &[module("", "Целевой")],
            &[],
        )
        .unwrap();
        report(&format!("{} CR+UTF16", index.server_version), &stats);
        assert_eq!(
            index.references[&format!("{}#Сигнал", ModuleKey::new("", "CommonModule.Целевой", None).0)],
            expected
        );
    }
}

fn java_supported(banner: &str) -> bool {
    banner
        .split_whitespace()
        .find_map(|word| word.trim_matches('"').split('.').next()?.parse::<u32>().ok())
        .is_some_and(|major| major >= 21)
}

#[test]
fn java_minimum_accepts_21_and_newer() {
    for (banner, expected) in [
        ("openjdk version \"21.0.10\" 2026-01-20", true),
        ("openjdk version \"25.0.1\" 2026-10-20", true),
        ("java version \"17.0.1\"", false),
        ("unknown", false),
    ] {
        assert_eq!(java_supported(banner), expected);
    }
}
