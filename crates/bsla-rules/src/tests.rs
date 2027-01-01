use super::*;
use bsla_core::*;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "bsla-rules-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(fs::extended(&path)).unwrap();
        Self(path)
    }
    fn write(&self, path: &str, text: &str) {
        fs::write_text(self.0.join(path), text).unwrap();
    }
    fn load(&self) -> LoadedSettings {
        load(&self.0, None).unwrap()
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(fs::extended(&self.0)).unwrap();
    }
}
fn parsed(text: &str) -> LoadedSettings {
    let directory = Directory::new();
    directory.write("bsl-architect.toml", text);
    directory.load()
}

#[test]
fn components_override_skips_base_section_validation_and_preserves_other_settings() {
    let directory = Directory::new();
    let components = ComponentsSettings {
        shared_data_max_users: 2,
        exempt: vec!["*ТестовыеДанные".into()],
        ..Default::default()
    };
    let missing = load_base(&directory.0, None, Some(&components)).unwrap();
    assert_eq!(missing.settings.components, components);
    directory.write(
        "bsl-architect.toml",
        "[components]\nunknown=1\ncohesive_share='не доля'\n[thresholds]\nce=17\n",
    );
    let loaded = load_base(&directory.0, None, Some(&components)).unwrap();
    assert_eq!(loaded.settings.components, components);
    assert_eq!(loaded.settings.thresholds.ce, 17);
    assert_eq!(
        loaded
            .deviations
            .iter()
            .map(|d| d.key.as_str())
            .collect::<Vec<_>>(),
        ["thresholds.ce"]
    );
    assert_eq!(
        load(&directory.0, None).unwrap_err().key,
        "components.cohesive_share"
    );
}

#[test]
fn base_components_and_architecture_are_skipped_before_toml_decoding_together() {
    let directory = Directory::new();
    let components = ComponentsSettings {
        shared_data_max_users: 2,
        ..Default::default()
    };
    for excluded in [
        "[components]\nmin_objects=1\nmin_objects='ошибка'\n[[architecture.forbidden]]\nfrom='А'\nfrom='Б'\n",
        "[\"components\"]\nmin_objects=1\nmin_objects=2\n[[\"architecture\".forbidden]]\nfrom='А'\nfrom='Б'\n",
        "components={min_objects=1,min_objects=2}\narchitecture.forbidden=[{from='А',from='Б'}]\n",
    ] {
        directory.write(
            "bsl-architect.toml",
            &format!("{excluded}[thresholds]\nce=17\n[lsp]\npipeline=3\n"),
        );
        assert_eq!(load(&directory.0, None).unwrap_err().key, "<TOML>");
        let loaded = load_base(&directory.0, None, Some(&components)).unwrap();
        assert_eq!(loaded.settings.components, components);
        assert_eq!(loaded.settings.architecture, ArchitectureSettings::default());
        assert_eq!(loaded.settings.thresholds.ce, 17);
        assert_eq!(loaded.settings.lsp.pipeline, 3);
        assert_eq!(
            loaded
                .deviations
                .iter()
                .map(|d| d.key.as_str())
                .collect::<Vec<_>>(),
            ["lsp.pipeline", "thresholds.ce"]
        );
        directory.write(
            "bsl-architect.toml",
            &format!("{excluded}[lsp]\npipeline=3\npipeline=4\n"),
        );
        let error = load_base(&directory.0, None, Some(&components)).unwrap_err();
        assert_eq!(error.key, "<TOML>");
        assert!(error.reason.contains("duplicate key"), "{error}");
    }
}

#[test]
fn absent_and_empty_file_use_defaults() {
    let dir = Directory::new();
    assert_eq!(
        dir.load(),
        LoadedSettings {
            settings: Settings::default(),
            deviations: vec![],
            file: None
        }
    );
    assert_eq!(
        parsed(""),
        LoadedSettings {
            settings: Settings::default(),
            deviations: vec![],
            file: Some("bsl-architect.toml".into())
        }
    );
}
#[test]
fn documented_defaults_have_no_deviations() {
    let loaded = parsed(include_str!("../tests/data/defaults.toml"));
    assert_eq!(loaded.settings, Settings::default());
    assert_eq!(loaded.deviations, vec![]);
}
#[test]
fn full_file_replaces_every_setting() {
    let loaded = parsed(include_str!("../tests/data/full.toml"));
    let mut expected = Settings {
        history: HistorySettings::default(),
        architecture: ArchitectureSettings::default(),
        components: ComponentsSettings::default(),
        projects: ProjectsSettings {
            test_masks: vec!["проверки".into()],
            exclude: vec!["**/Сторонние/**".into()],
        },
        thresholds: Thresholds {
            ce: 8,
            module_lines: 900,
            topics: 2,
            cohesion_yellow: 2,
            cohesion_red: 4,
            ..Default::default()
        },
        thresholds_test: ThresholdsOverride {
            ce: Some(30),
            module_lines: Some(2000),
            topics: Some(4),
        },
        rules: [
            ("sdp", RuleLevel::Info),
            ("export-usage", RuleLevel::Info),
            ("god-module", RuleLevel::Warn),
            ("server-api", RuleLevel::Info),
            ("server-calls", RuleLevel::Info),
            ("complexity-growth", RuleLevel::Info),
            ("hotspot", RuleLevel::Info),
            ("pain-zone", RuleLevel::Info),
            ("change-coupling", RuleLevel::Off),
            ("removed-call", RuleLevel::Warn),
            ("new-cycle", RuleLevel::Block),
            ("subsystem-cycle", RuleLevel::Warn),
            ("architecture", RuleLevel::Warn),
            ("ce", RuleLevel::Off),
            ("module-size", RuleLevel::Info),
            ("unused-export", RuleLevel::Off),
            ("topics", RuleLevel::Block),
            ("export-changed", RuleLevel::Warn),
            ("api-break", RuleLevel::Warn),
            ("hook-replace", RuleLevel::Warn),
            ("hook-modifying", RuleLevel::Info),
            ("dynamic-call", RuleLevel::Off),
            ("unparsed-file", RuleLevel::Info),
            ("source-discrepancy", RuleLevel::Block),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v))
        .collect(),
        public_api: vec![
            "ПадьЛуг_ПубличныйИнтерфейс.*".into(),
            "ПадьЛуг_Обмен.Получить*".into(),
        ],
        topics: vec![TopicRule {
            name: "Соединения".into(),
            modules: vec!["ПадьЛуг_Заплаты".into()],
            methods: vec!["*Соединени*".into()],
        }],
        dynamic: DynamicSettings {
            module_accessors: vec!["ОбщегоНазначения.ОбщийМодуль".into()],
        },
        by_name: ByNameSettings {
            functions: vec![ByNameFunction {
                function: "ДлительныеОперации.ВыполнитьВФоне".into(),
                argument: 0,
            }],
            properties: vec!["Процедура".into()],
            any_literal: true,
        },
        external: ExternalSettings {
            modules: vec!["ОбщегоНазначения*".into()],
        },
        lsp: LspSettings {
            pipeline: 32,
            jvm_args: vec!["-Xmx4g".into()],
            startup_timeout_s: 700,
            request_timeout_s: 90,
            max_passes: 8,
        },
        ..Default::default()
    };
    for rule in [
        "subsystem-cohesion",
        "subsystem-suggestion",
        "no-subsystem",
        "api-visibility",
        "overridable-call",
        "overridable-shape",
        "overridable-dependency",
        "external-internal-api",
        "export-outside-api",
    ] {
        expected
            .rules
            .insert(rule.into(), Settings::default().rules[rule].clone());
    }
    assert_eq!(loaded.settings, expected);
    assert_eq!(
        loaded
            .deviations
            .iter()
            .map(|d| d.key.as_str())
            .collect::<Vec<_>>(),
        vec![
            "by_name.any_literal",
            "by_name.functions",
            "by_name.properties",
            "dynamic.module_accessors",
            "external.modules",
            "lsp.jvm_args",
            "lsp.max_passes",
            "lsp.request_timeout_s",
            "lsp.startup_timeout_s",
            "projects.exclude",
            "projects.test_masks",
            "public_api.methods",
            "rules.ce",
            "rules.dynamic-call",
            "rules.export-changed",
            "rules.module-size",
            "rules.new-cycle",
            "rules.removed-call",
            "rules.source-discrepancy",
            "rules.topics",
            "rules.unparsed-file",
            "rules.unused-export",
            "thresholds.ce",
            "thresholds.module_lines",
            "thresholds.test.ce",
            "thresholds.test.module_lines",
            "thresholds.test.topics",
            "thresholds.topics",
            "topics"
        ]
    );
}
#[test]
fn deviations_only_include_explicit_differences_in_key_order() {
    let loaded = parsed(
        "[thresholds]\nce=21\nmodule_lines=1000\n[thresholds.test]\nce=20\n[rules]\nce='warn'\n[by_name]\nany_literal=true",
    );
    assert_eq!(
        loaded.deviations,
        vec![
            Deviation {
                key: "by_name.any_literal".into(),
                default: "false".into(),
                value: "true".into()
            },
            Deviation {
                key: "thresholds.ce".into(),
                default: "6".into(),
                value: "21".into()
            },
            Deviation {
                key: "thresholds.test.ce".into(),
                default: "9".into(),
                value: "20".into()
            },
        ]
    );
}
#[test]
fn empty_lists_replace_defaults() {
    let loaded = parsed(
        "[projects]\ntest_masks=[]\n[dynamic]\nmodule_accessors=[]\n[by_name]\nfunctions=[]\nproperties=[]",
    );
    assert_eq!(loaded.settings.projects.test_masks, Vec::<String>::new());
    assert_eq!(loaded.settings.dynamic.module_accessors, Vec::<String>::new());
    assert_eq!(loaded.settings.by_name.functions, vec![]);
    assert_eq!(loaded.settings.by_name.properties, Vec::<String>::new());
    assert_eq!(loaded.deviations.len(), 4);
}
#[test]
fn explicit_paths_and_normalized_file_name() {
    let dir = Directory::new();
    dir.write("настройки/правила.toml", "[thresholds]\nce=2");
    for path in [
        PathBuf::from("настройки/./правила.toml"),
        dir.0.join("настройки/правила.toml"),
    ] {
        let loaded = load(&dir.0, Some(&path)).unwrap();
        assert_eq!(loaded.file, Some("настройки/правила.toml".into()));
        assert_eq!(loaded.settings.thresholds.ce, 2);
    }
}
#[test]
fn bom_fixture_is_loaded_with_its_settings() {
    let bytes = include_bytes!("../tests/data/bom.toml");
    assert_eq!(&bytes[..3], &[0xef, 0xbb, 0xbf]);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let loaded = load(root, Some(Path::new("tests/data/bom.toml"))).unwrap();
    assert_eq!(loaded.file, Some("tests/data/bom.toml".into()));
    assert_eq!(loaded.settings.thresholds.ce, 2);
    assert_eq!(
        loaded.deviations,
        vec![Deviation {
            key: "thresholds.ce".into(),
            default: "6".into(),
            value: "2".into()
        }]
    );
}
#[test]
fn relative_root_and_absolute_config_have_relative_file_names() {
    let root = std::env::current_dir().unwrap();
    let loaded = load(Path::new("."), Some(&root.join("tests/data/defaults.toml"))).unwrap();
    assert_eq!(loaded.file, Some("tests/data/defaults.toml".into()));
    assert_eq!(loaded.settings, Settings::default());
    let error = load(Path::new("."), Some(&root.join("tests/data"))).unwrap_err();
    assert_eq!(
        (error.file.as_str(), error.key.as_str()),
        ("tests/data", "<file>")
    );
    let error = load(Path::new("."), Some(&root.join("src/lib.rs"))).unwrap_err();
    assert_eq!(
        (error.file.as_str(), error.key.as_str()),
        ("src/lib.rs", "<TOML>")
    );
}
#[test]
fn missing_explicit_file_uses_defaults_but_directory_is_an_error() {
    let dir = Directory::new();
    for path in [PathBuf::from("нет.toml"), dir.0.join("нет.toml")] {
        assert_eq!(
            load(&dir.0, Some(&path)).unwrap(),
            LoadedSettings {
                settings: Settings::default(),
                deviations: vec![],
                file: None
            }
        );
    }
    dir.write("bsl-architect.toml", "[thresholds]\nce=1");
    std::fs::create_dir_all(fs::extended(dir.0.join("каталог"))).unwrap();
    let error = load(&dir.0, Some(Path::new("каталог"))).unwrap_err();
    assert_eq!((error.file.as_str(), error.key.as_str()), ("каталог", "<file>"));
}
macro_rules! settings_error {
    ($name:ident, $text:expr, $key:expr) => {
        #[test]
        fn $name() {
            let dir = Directory::new();
            dir.write("bsl-architect.toml", $text);
            let error = load(&dir.0, None).unwrap_err();
            assert_eq!(error.file, "bsl-architect.toml");
            assert_eq!(error.key, $key);
            assert!(
                error
                    .to_string()
                    .contains(&format!("bsl-architect.toml: key {}:", $key))
            );
        }
    };
}
settings_error!(unknown_section, "[\"ошибка\"]\nx=1", "ошибка");
settings_error!(unknown_key, "[projects]\n\"ошибка\"=[]", "projects.ошибка");
settings_error!(
    unknown_nested_key,
    "[thresholds.test]\n\"ошибка\"=1",
    "thresholds.test.ошибка"
);
settings_error!(wrong_scalar_type, "[thresholds]\nce='20'", "thresholds.ce");
settings_error!(
    wrong_list_type,
    "[projects]\ntest_masks=['yaxunit',2]",
    "projects.test_masks"
);
settings_error!(wrong_section_type, "projects=[]", "projects");
settings_error!(
    wrong_nested_section_type,
    "[thresholds]\ntest=2",
    "thresholds.test"
);
settings_error!(unknown_rule, "[rules]\nother='warn'", "rules.other");
settings_error!(unknown_level, "[rules]\nce='fatal'", "rules.ce");
settings_error!(
    table_rule_level_is_rejected,
    "[rules]\nremoved-call={off={}}",
    "rules.removed-call"
);
#[test]
fn invalid_rule_levels_and_types_have_english_reasons() {
    for (value, reason) in [
        (
            "'fatal'",
            "invalid severity \"fatal\", expected off, info, warn or block",
        ),
        ("{off={}}", "expected a severity string: off, info, warn, block"),
        ("false", "expected a severity string: off, info, warn, block"),
        ("[]", "expected a severity string: off, info, warn, block"),
        ("1", "expected a severity string: off, info, warn, block"),
    ] {
        let dir = Directory::new();
        dir.write("bsl-architect.toml", &format!("[rules]\nce={value}"));
        let error = load(&dir.0, None).unwrap_err();
        assert_eq!(error.reason, reason);
        assert_eq!(
            error.to_string(),
            format!("bsl-architect.toml: key rules.ce: {reason}")
        );
    }
}
#[test]
fn invalid_setting_types_report_the_expected_type_in_english() {
    for (text, key, reason) in [
        (
            "[thresholds]\nce='20'",
            "thresholds.ce",
            "expected an integer from 0 to 4294967295",
        ),
        (
            "[thresholds.test]\nce=-1",
            "thresholds.test.ce",
            "expected an integer from 0 to 4294967295",
        ),
        (
            "[lsp]\nstartup_timeout_s=false",
            "lsp.startup_timeout_s",
            "expected an integer from 0 to 18446744073709551615",
        ),
        (
            "[by_name]\nany_literal=1",
            "by_name.any_literal",
            "expected a boolean (true or false)",
        ),
        (
            "[projects]\ntest_masks=['yaxunit',2]",
            "projects.test_masks",
            "expected a list of strings",
        ),
        (
            "[[topics]]\nname=1\nmodules=[]\nmethods=[]",
            "topics[0].name",
            "expected a string",
        ),
    ] {
        let dir = Directory::new();
        dir.write("bsl-architect.toml", text);
        let error = load(&dir.0, None).unwrap_err();
        assert_eq!((error.key.as_str(), error.reason.as_str()), (key, reason));
    }
}
#[test]
fn deviations_escape_control_characters_in_one_line() {
    let loaded = parsed("[lsp]\njvm_args=[\"a\\nb\", \"\\t\\r\\b\\f\\u0001\\u007f\\\"\\\\\"]");
    assert_eq!(
        loaded.deviations,
        vec![Deviation {
            key: "lsp.jvm_args".into(),
            default: "[]".into(),
            value: r#"["a\nb", "\t\r\b\f\u0001\u007f\"\\"]"#.into()
        }]
    );
    let reparsed = parsed(&format!("[lsp]\njvm_args={}", loaded.deviations[0].value));
    assert_eq!(reparsed.settings.lsp.jvm_args, loaded.settings.lsp.jvm_args);
}
settings_error!(negative_threshold, "[thresholds]\nce=-1", "thresholds.ce");
settings_error!(
    overflow_threshold,
    "[thresholds.test]\nce=4294967296",
    "thresholds.test.ce"
);
settings_error!(
    unknown_topic_key,
    "[[topics]]\nname='Имя'\nmodules=[]\nmethods=[]\nextra=1",
    "topics[0].extra"
);
settings_error!(
    wrong_topic_type,
    "[[topics]]\nname=1\nmodules=[]\nmethods=[]",
    "topics[0].name"
);
settings_error!(
    missing_topic_field,
    "[[topics]]\nname='Имя'\nmodules=[]",
    "topics[0].methods"
);
settings_error!(
    wrong_functions_type,
    "[by_name]\nfunctions=1",
    "by_name.functions"
);
settings_error!(
    wrong_function_argument,
    "[by_name]\nfunctions=[{function='Модуль.Метод',argument=-1}]",
    "by_name.functions[0].argument"
);
settings_error!(
    unknown_function_key,
    "[by_name]\nfunctions=[{function='Модуль.Метод',argument=0,extra=1}]",
    "by_name.functions[0].extra"
);
settings_error!(
    wrong_lsp_type,
    "[lsp]\nrequest_timeout_s=true",
    "lsp.request_timeout_s"
);
settings_error!(invalid_syntax, "[thresholds", "<TOML>");
settings_error!(duplicate_key, "[thresholds]\nce=1\nce=2", "<TOML>");

fn module(name: &str) -> Module {
    Module {
        key: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
        project: "Рабочий".into(),
        role: ProjectRole::Production,
        kind: ModuleKind::CommonModule,
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        path: format!("Рабочий/src/CommonModules/{name}/Module.bsl"),
        belonging: Belonging::Own,
        ..Default::default()
    }
}
fn method(name: &str) -> Method {
    Method {
        name: name.into(),
        kind: MethodKind::Procedure,
        export: true,
        line_start: 1,
        line_end: 2,
        name_line: 1,
        name_col: 10,
        body_hash: "тело".into(),
        signature_hash: "сигнатура".into(),
        ..Default::default()
    }
}
fn snapshot(modules: Vec<Module>) -> Snapshot {
    Snapshot {
        object_belongings: Default::default(),
        subsystems: vec![],
        revision: Revision {
            sha: None,
            dirty: false,
            label: "Test".into(),
        },
        projects: vec![],
        modules,
        edges: vec![],
        unresolved: vec![],
        unparsed: vec![],
        discrepancies: vec![],
        unclassified_receivers: 0,
    }
}
fn metric(module: &Module) -> ModuleMetrics {
    ModuleMetrics {
        module: module.key.clone(),
        topic_source: TopicSource::Settings,
        ..Default::default()
    }
}
fn metrics(modules: Vec<ModuleMetrics>) -> GraphMetrics {
    GraphMetrics {
        components: Default::default(),
        modules,
        ..Default::default()
    }
}
fn difference() -> DiffResult {
    DiffResult { ..Default::default() }
}
fn run(
    head: &Snapshot,
    head_metrics: &GraphMetrics,
    base: Option<(&Snapshot, &GraphMetrics)>,
    diff: Option<&DiffResult>,
    settings: &Settings,
) -> Vec<Finding> {
    evaluate(&RuleInput {
        history: None,
        history_changed_modules: None,
        head,
        head_metrics,
        base,
        diff,
        settings,
    })
    .findings
}
fn one_rule(rule: &str) -> Settings {
    let mut settings = Settings::default();
    for (name, level) in &mut settings.rules {
        if name != rule {
            *level = RuleLevel::Off;
        }
    }
    settings
}
type FindingValues<'a> = (&'a str, Option<i64>, Option<i64>, Option<i64>);
fn values(findings: &[Finding]) -> Vec<FindingValues<'_>> {
    findings
        .iter()
        .map(|f| (f.rule.as_str(), f.value, f.base_value, f.threshold))
        .collect()
}

#[test]
fn calibrated_ce_boundaries_distinguish_production_tests_and_explicit_inheritance() {
    // Strict thresholds for production (6/7) and tests (9/10). The new module has no base.
    for (role, threshold) in [(ProjectRole::Production, 6), (ProjectRole::Test, 9)] {
        let mut module = module("Граница");
        module.role = role.clone();
        let head = snapshot(vec![module.clone()]);
        let empty = snapshot(vec![]);
        let empty_metrics = metrics(vec![]);
        for ce in [0, 6, 7, 9, 10] {
            let mut m = metric(&module);
            m.ce = ce;
            let measured = metrics(vec![m]);
            let settings = one_rule("ce");
            let expected = if ce > threshold {
                vec![("ce", Some(i64::from(ce)), None, Some(i64::from(threshold)))]
            } else {
                vec![]
            };
            for base in [None, Some((&empty, &empty_metrics))] {
                assert_eq!(values(&run(&head, &measured, base, None, &settings)), expected);
            }
        }
    }
    let mut module = module("Тест");
    module.role = ProjectRole::Test;
    let head = snapshot(vec![module.clone()]);
    let mut m = metric(&module);
    m.ce = 7;
    let measured = metrics(vec![m]);
    let mut settings = one_rule("ce");
    assert_eq!(run(&head, &measured, None, None, &settings), vec![]);
    settings.thresholds_test.ce = None;
    assert_eq!(
        values(&run(&head, &measured, None, None, &settings)),
        vec![("ce", Some(7), None, Some(6))]
    );
}

#[test]
fn project_thresholds_use_strict_greater_than_and_report_values() {
    let module = module("Модуль");
    let head = snapshot(vec![module.clone()]);
    let mut m = metric(&module);
    m.ce = 6;
    m.lines = 1000;
    m.topic_count = 1;
    assert_eq!(
        run(&head, &metrics(vec![m.clone()]), None, None, &Settings::default()),
        vec![]
    );
    m.ce = 7;
    m.lines = 1001;
    m.topic_count = 2;
    let findings = run(&head, &metrics(vec![m]), None, None, &Settings::default());
    assert_eq!(
        values(&findings),
        vec![
            ("ce", Some(7), None, Some(6)),
            ("module-size", Some(1001), None, Some(1000)),
            ("topics", Some(2), None, Some(1))
        ]
    );
    assert_eq!(
        findings[1].message,
        "Module `Модуль` has 1001 lines, exceeding the threshold of 1000."
    );
}
#[test]
fn diff_existing_above_threshold_but_unchanged_or_improved_is_clean() {
    let module = module("Модуль");
    let head = snapshot(vec![module.clone()]);
    let mut m = metric(&module);
    m.ce = 30;
    m.lines = 1500;
    m.topic_count = 4;
    let base_metrics = metrics(vec![m.clone()]);
    for (ce, lines, topics) in [(30, 1500, 4), (25, 1200, 3)] {
        m.ce = ce;
        m.lines = lines;
        m.topic_count = topics;
        assert_eq!(
            run(
                &head,
                &metrics(vec![m.clone()]),
                Some((&head, &base_metrics)),
                Some(&difference()),
                &Settings::default()
            ),
            vec![]
        );
    }
}
#[test]
fn size_growth_below_or_to_threshold_is_allowed_but_crossing_is_reported() {
    let module = module("Модуль");
    let head = snapshot(vec![module.clone()]);
    let mut m = metric(&module);
    m.lines = 900;
    let base = metrics(vec![m.clone()]);
    let settings = one_rule("module-size");
    for lines in [999, 1000] {
        m.lines = lines;
        assert_eq!(
            run(
                &head,
                &metrics(vec![m.clone()]),
                Some((&head, &base)),
                None,
                &settings
            ),
            vec![]
        );
    }
    m.lines = 1001;
    let f = run(&head, &metrics(vec![m]), Some((&head, &base)), None, &settings);
    assert_eq!(
        values(&f),
        vec![("module-size", Some(1001), Some(900), Some(1000))]
    );
}
#[test]
fn diff_new_modules_use_absolute_thresholds() {
    let module = module("Новый");
    let head = snapshot(vec![module.clone()]);
    let mut m = metric(&module);
    let base = snapshot(vec![]);
    let base_metrics = metrics(vec![]);
    m.ce = 6;
    m.lines = 1000;
    m.topic_count = 1;
    assert_eq!(
        run(
            &head,
            &metrics(vec![m.clone()]),
            Some((&base, &base_metrics)),
            None,
            &Settings::default()
        ),
        vec![]
    );
    m.ce = 7;
    m.lines = 1001;
    m.topic_count = 2;
    assert_eq!(
        values(&run(
            &head,
            &metrics(vec![m]),
            Some((&base, &base_metrics)),
            None,
            &Settings::default()
        )),
        vec![
            ("ce", Some(7), None, Some(6)),
            ("module-size", Some(1001), None, Some(1000)),
            ("topics", Some(2), None, Some(1))
        ]
    );
}
#[test]
fn renamed_module_keeps_its_baseline() {
    let old = module("Старый");
    let new = module("Новый");
    let target = module("Цель");
    let base = snapshot(vec![old.clone()]);
    let head = snapshot(vec![new.clone(), target.clone()]);
    let mut before = metric(&old);
    before.ce = 30;
    before.lines = 1500;
    before.topic_count = 3;
    let mut after = before.clone();
    after.module = new.key.clone();
    let mut diff = difference();
    diff.modules_renamed.push(Renamed {
        from: old.key,
        to: new.key.clone(),
        uuid: "uuid".into(),
    });
    assert_eq!(
        run(
            &head,
            &metrics(vec![after.clone()]),
            Some((&base, &metrics(vec![before.clone()]))),
            Some(&diff),
            &Settings::default()
        ),
        vec![]
    );
    // A renamed module gains a dependency with a new call site in head, increasing ce.
    after.ce = 31;
    after.callees.push(CalleeUsage {
        module: target.key.clone(),
        sites: 1,
    });
    diff.sites_added.push(edge(&new, &target, 10));
    assert_eq!(
        values(&run(
            &head,
            &metrics(vec![after]),
            Some((&base, &metrics(vec![before]))),
            Some(&diff),
            &Settings::default()
        )),
        vec![("ce", Some(31), Some(30), Some(6))]
    );
}
#[test]
fn lcom4_topics_are_not_a_finding_in_either_mode() {
    let module = module("Модуль");
    let head = snapshot(vec![module.clone()]);
    let mut m = metric(&module);
    m.topic_source = TopicSource::Lcom4;
    m.topic_count = 9;
    let settings = one_rule("topics");
    let empty = metrics(vec![metric(&module)]);
    assert_eq!(
        run(&head, &metrics(vec![m.clone()]), None, None, &settings),
        vec![]
    );
    assert_eq!(
        run(&head, &metrics(vec![m]), Some((&head, &empty)), None, &settings),
        vec![]
    );
}
#[test]
fn lcom4_baseline_is_not_compared_with_settings_or_split_topics() {
    let module = module("Модуль");
    let head = snapshot(vec![module.clone()]);
    let mut before = metric(&module);
    before.topic_source = TopicSource::Lcom4;
    before.topic_count = 1;
    let base_graph = metrics(vec![before]);
    let settings = one_rule("topics");
    for source in [TopicSource::Settings, TopicSource::Split] {
        let mut after = metric(&module);
        after.topic_source = source;
        after.topic_count = 2;
        let graph = metrics(vec![after]);
        assert_eq!(
            run(&head, &graph, Some((&head, &base_graph)), None, &settings),
            vec![]
        );
        assert_eq!(
            values(&run(&head, &graph, None, None, &settings)),
            vec![("topics", Some(2), None, Some(1))]
        );
    }
}
#[test]
fn split_topics_apply_in_both_modes() {
    let module = module("Модуль");
    let head = snapshot(vec![module.clone()]);
    let mut m = metric(&module);
    m.topic_source = TopicSource::Split;
    m.topic_count = 2;
    let settings = one_rule("topics");
    let before = metrics(vec![metric(&module)]);
    assert_eq!(
        values(&run(&head, &metrics(vec![m.clone()]), None, None, &settings)),
        vec![("topics", Some(2), None, Some(1))]
    );
    assert_eq!(
        values(&run(
            &head,
            &metrics(vec![m]),
            Some((&head, &before)),
            None,
            &settings
        )),
        vec![("topics", Some(2), Some(0), Some(1))]
    );
}
#[test]
fn test_threshold_overrides_and_inheritance_apply_in_both_modes() {
    let mut module = module("Тест");
    module.role = ProjectRole::Test;
    let head = snapshot(vec![module.clone()]);
    let mut m = metric(&module);
    m.ce = 10;
    m.lines = 5000;
    m.topic_count = 2;
    let settings = Settings::default();
    assert_eq!(
        values(&run(&head, &metrics(vec![m.clone()]), None, None, &settings)),
        vec![
            ("ce", Some(10), None, Some(9)),
            ("topics", Some(2), None, Some(1))
        ]
    );
    let mut settings = settings;
    settings.thresholds_test = ThresholdsOverride {
        ce: Some(30),
        module_lines: Some(6000),
        topics: Some(3),
    };
    assert_eq!(
        run(&head, &metrics(vec![m.clone()]), None, None, &settings),
        vec![]
    );
    let base = metrics(vec![m.clone()]);
    m.ce = 22;
    m.lines = 6001;
    m.topic_count = 3;
    assert_eq!(
        values(&run(
            &head,
            &metrics(vec![m]),
            Some((&head, &base)),
            None,
            &settings
        )),
        // Growth in ce for a test module produces no finding.
        vec![
            ("module-size", Some(6001), Some(5000), Some(6000)),
            ("topics", Some(3), Some(2), Some(3))
        ]
    );
}
#[test]
fn zero_thresholds_disable_metric_checks_in_both_modes() {
    let module = module("Модуль");
    let head = snapshot(vec![module.clone()]);
    let mut m = metric(&module);
    m.ce = 99;
    m.lines = 9999;
    m.topic_count = 9;
    let settings = Settings {
        thresholds: Thresholds {
            ce: 0,
            module_lines: 0,
            topics: 0,
            cohesion_yellow: 2,
            cohesion_red: 4,
            ..Default::default()
        },
        ..Settings::default()
    };
    let base = metrics(vec![metric(&module)]);
    assert_eq!(
        run(&head, &metrics(vec![m.clone()]), None, None, &settings),
        vec![]
    );
    assert_eq!(
        run(&head, &metrics(vec![m]), Some((&head, &base)), None, &settings),
        vec![]
    );
}

fn site(line: u32) -> SiteRef {
    SiteRef {
        file: "Рабочий/src/CommonModules/Вызовы/Module.bsl".into(),
        line,
    }
}
fn edge(from: &Module, to: &Module, line: u32) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Both,
        from_module: Some(from.key.clone()),
        from_method: Some("Вызвать".into()),
        from_object: None,
        to: Target::Internal {
            module: to.key.clone(),
            method: "Метод".into(),
        },
        file: site(line).file,
        line,
        col: 0,
        method_line: line,
        method_col: 7,
        method_end_col: 12,
    }
}
fn cycle(a: &Module, b: &Module) -> Cycle {
    Cycle {
        modules: vec![a.key.clone(), b.key.clone()],
        edges: vec![
            CycleEdge {
                from: a.key.clone(),
                to: b.key.clone(),
                sites: 1,
            },
            CycleEdge {
                from: b.key.clone(),
                to: a.key.clone(),
                sites: 1,
            },
        ],
    }
}
#[test]
fn cycles_in_project_and_only_added_cycles_in_diff() {
    let a = module("А");
    let b = module("Б");
    let mut head = snapshot(vec![a.clone(), b.clone()]);
    head.edges = vec![edge(&a, &b, 5), edge(&b, &a, 8)];
    let mut graph = metrics(vec![]);
    let cycle = cycle(&a, &b);
    graph.cycles.push(cycle.clone());
    let settings = one_rule("new-cycle");
    let mut findings = run(&head, &graph, None, None, &settings);
    assert_eq!(
        findings,
        vec![Finding {
            cause: None,
            rule: "new-cycle".into(),
            level: Level::Warn,
            module: None,
            title: "dependency cycle".into(),
            advice: Some("break the cycle by extracting shared logic or reversing calls.".into()),
            message: "Dependency cycle involving 2 modules: `А`, `Б`.".into(),
            sites: vec![site(5), site(8)],
            value: Some(2),
            base_value: None,
            threshold: None
        }]
    );
    assert_eq!(
        run(
            &head,
            &graph,
            Some((&head, &graph)),
            Some(&difference()),
            &settings
        ),
        vec![]
    );
    let mut diff = difference();
    diff.cycles_added.push(cycle);
    findings[0].title = "new dependency cycle".into();
    // The comparison also lists new calls within the cycle. This example has none.
    findings[0].message = "New dependency cycle involving 2 modules: `А`, `Б`. No new call sites in the cycle. Calls moved in this MR closed the loop.".into();
    assert_eq!(
        run(&head, &graph, Some((&head, &graph)), Some(&diff), &settings),
        findings
    );
    graph.cycles.clear();
    assert_eq!(run(&head, &graph, None, None, &settings), vec![]);
}
fn removed_call(module: &str, method: &str, line: u32, kind: RemovedKind) -> RemovedCall {
    RemovedCall {
        kind,
        module: module.into(),
        method: method.into(),
        file: site(line).file,
        line,
        from_module: ModuleKey::new("Рабочий", "CommonModule.Вызовы", None),
        from_method: Some("Вызвать".into()),
        ..Default::default()
    }
}
#[test]
fn removed_calls_are_grouped_by_module_or_method_with_all_sites() {
    let old = module("Старый");
    let base = snapshot(vec![old.clone()]);
    let head = snapshot(vec![]);
    let graph = metrics(vec![]);
    let settings = one_rule("removed-call");
    let mut diff = difference();
    diff.removed_calls = vec![
        removed_call("Старый", "Один", 8, RemovedKind::Module),
        removed_call("старый", "Два", 5, RemovedKind::Module),
        removed_call("Старый", "Метод", 7, RemovedKind::Method),
        removed_call("Старый", "метод", 6, RemovedKind::Method),
        removed_call("Старый", "Другой", 9, RemovedKind::Method),
    ];
    assert_eq!(run(&head, &graph, None, Some(&diff), &settings), vec![]);
    assert_eq!(
        run(
            &head,
            &graph,
            Some((&base, &graph)),
            Some(&difference()),
            &settings
        ),
        vec![]
    );
    let f = run(&head, &graph, Some((&base, &graph)), Some(&diff), &settings);
    assert_eq!(f.len(), 3);
    assert_eq!(
        f.iter().map(|f| f.sites.clone()).collect::<Vec<_>>(),
        vec![vec![site(9)], vec![site(6), site(7)], vec![site(5), site(8)]]
    );
    assert_eq!(
        f.iter()
            .map(|f| (f.rule.as_str(), f.level.clone(), f.module.clone()))
            .collect::<Vec<_>>(),
        vec![("removed-call", Level::Block, Some(old.key.clone())); 3]
    );
    assert_eq!(
        f[2].message,
        "This MR removes or renames Module `Старый`, but these calls remain:"
    );
    diff.removed_calls.reverse();
    assert_eq!(
        run(&head, &graph, Some((&base, &graph)), Some(&diff), &settings),
        f
    );
}
#[test]
fn removed_calls_resolve_each_project_before_grouping() {
    let production = module("Сервис");
    let mut test = production.clone();
    test.project = "yaxunit".into();
    test.key = ModuleKey::new(&test.project, &test.owner, None);
    test.role = ProjectRole::Test;
    test.path = "yaxunit/src/CommonModules/Сервис/Module.bsl".into();
    let base = snapshot(vec![test.clone(), production.clone()]);
    let graph = metrics(vec![]);
    let settings = one_rule("removed-call");
    for kind in [RemovedKind::Module, RemovedKind::Method] {
        let mut diff = difference();
        let working_call = removed_call("Сервис", "Проверить", 5, kind.clone());
        let mut test_call = removed_call("сервис", "проверить", 6, kind);
        test_call.from_module = ModuleKey::new("yaxunit", "CommonModule.Вызовы", None);
        test_call.file = "yaxunit/src/CommonModules/Вызовы/Module.bsl".into();
        diff.removed_calls = vec![test_call.clone(), working_call.clone()];
        let findings = run(
            &snapshot(vec![]),
            &graph,
            Some((&base, &graph)),
            Some(&diff),
            &settings,
        );
        let mut expected = vec![
            (Some(production.key.clone()), vec![site(5)]),
            (
                Some(test.key.clone()),
                vec![SiteRef {
                    file: test_call.file,
                    line: 6,
                }],
            ),
        ];
        expected.sort();
        assert_eq!(
            findings
                .iter()
                .map(|f| (f.module.clone(), f.sites.clone()))
                .collect::<Vec<_>>(),
            expected
        );
        diff.removed_calls.reverse();
        let mut reordered = base.clone();
        reordered.modules.reverse();
        assert_eq!(
            run(
                &snapshot(vec![]),
                &graph,
                Some((&reordered, &graph)),
                Some(&diff),
                &settings
            ),
            findings
        );
    }
}
#[test]
fn removed_manager_calls_resolve_both_dialects_and_preserve_same_line_sites() {
    let mut manager = module("Заказ");
    manager.kind = ModuleKind::ManagerModule;
    manager.owner = "Document.Заказ".into();
    manager.part = Some("ManagerModule".into());
    manager.key = ModuleKey::new(&manager.project, &manager.owner, manager.part.as_deref());
    manager.name = "Document.Заказ/ManagerModule".into();
    let mut object = manager.clone();
    object.kind = ModuleKind::ObjectModule;
    object.key = ModuleKey::new(&object.project, &object.owner, Some("ObjectModule"));
    let base = snapshot(vec![object, manager.clone()]);
    let graph = metrics(vec![]);
    let settings = one_rule("removed-call");
    let mut diff = difference();
    diff.removed_calls = vec![
        removed_call("Документы.Заказ", "ПровестиПакет", 5, RemovedKind::Module),
        removed_call("documents.заказ", "Другой", 5, RemovedKind::Module),
    ];
    let findings = run(
        &snapshot(vec![]),
        &graph,
        Some((&base, &graph)),
        Some(&diff),
        &settings,
    );
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].module, Some(manager.key));
    assert_eq!(findings[0].sites, vec![site(5), site(5)]);
    assert_eq!(
        findings[0].message,
        "This MR removes or renames Module `Document.Заказ/Manager`, but these calls remain:"
    );
}
#[test]
fn removed_calls_preserve_each_call_on_the_same_line() {
    let old = module("Старый");
    let base = snapshot(vec![old.clone()]);
    let graph = metrics(vec![]);
    let mut diff = difference();
    diff.removed_calls = vec![
        removed_call("Старый", "А", 5, RemovedKind::Module),
        removed_call("Старый", "Б", 5, RemovedKind::Module),
    ];
    let findings = run(
        &snapshot(vec![]),
        &graph,
        Some((&base, &graph)),
        Some(&diff),
        &one_rule("removed-call"),
    );
    assert_eq!(
        findings,
        vec![Finding {
            cause: None,
            rule: "removed-call".into(),
            level: Level::Block,
            module: Some(old.key),
            title: "removed module still called (2 call sites)".into(),
            advice: Some("restore the module or fix these calls.".into()),
            message: "This MR removes or renames Module `Старый`, but these calls remain:".into(),
            sites: vec![site(5), site(5)],
            value: None,
            base_value: None,
            threshold: None
        }]
    );
}
#[test]
fn unused_exports_report_no_calls_and_tests_only_but_not_internal_only() {
    let mut module = module("Модуль");
    module.methods = vec![method("Новый"), method("Тестовый"), method("Внутренний")];
    let head = snapshot(vec![module.clone()]);
    let mut m = metric(&module);
    m.unused_exports = vec![
        UnusedExport {
            method: "Новый".into(),
            state: UnusedState::NoCalls,
        },
        UnusedExport {
            method: "Тестовый".into(),
            state: UnusedState::TestsOnly,
        },
        UnusedExport {
            method: "Внутренний".into(),
            state: UnusedState::InternalOnly,
        },
    ];
    let graph = metrics(vec![m]);
    let settings = one_rule("unused-export");
    let mut f = run(&head, &graph, None, None, &settings);
    assert_eq!(
        f.iter().map(|f| f.message.as_str()).collect::<Vec<_>>(),
        vec![
            "Exported method `Модуль.Новый` (line 1) has no calls. Export may be unnecessary.",
            "Exported method `Модуль.Тестовый` (line 1) is called only from tests. Export may be unnecessary."
        ]
    );
    assert_eq!(
        f.iter().map(|f| f.sites.clone()).collect::<Vec<_>>(),
        vec![
            vec![SiteRef {
                file: module.path.clone(),
                line: 1
            }];
            2
        ]
    );
    for finding in &mut f {
        finding.title = "new exported method with no calls".into();
        finding.message = finding
            .message
            .replacen("Exported method", "New exported method", 1);
    }
    assert_eq!(
        run(
            &head,
            &graph,
            Some((&snapshot(vec![]), &metrics(vec![]))),
            Some(&difference()),
            &settings
        ),
        f
    );
    assert_eq!(
        run(
            &head,
            &graph,
            Some((&head, &graph)),
            Some(&difference()),
            &settings
        ),
        vec![]
    );
}
#[test]
fn unused_export_existing_method_becoming_export_is_new() {
    let mut old = module("Модуль");
    old.methods = vec![method("Метод")];
    old.methods[0].export = false;
    let mut new = old.clone();
    new.methods[0].export = true;
    let mut m = metric(&new);
    m.unused_exports = vec![UnusedExport {
        method: "мЕтОд".into(),
        state: UnusedState::NoCalls,
    }];
    let f = run(
        &snapshot(vec![new]),
        &metrics(vec![m]),
        Some((&snapshot(vec![old]), &metrics(vec![]))),
        None,
        &one_rule("unused-export"),
    );
    assert_eq!(
        f.iter().map(|f| f.message.as_str()).collect::<Vec<_>>(),
        vec!["New exported method `Модуль.Метод` (line 1) has no calls. Export may be unnecessary."]
    );
}
#[test]
fn renamed_and_moved_existing_exports_are_not_new() {
    let mut old = module("Старый");
    old.methods = vec![method("Метод")];
    let mut new = module("Новый");
    new.methods = old.methods.clone();
    let base = snapshot(vec![old.clone()]);
    let head = snapshot(vec![new.clone()]);
    let mut m = metric(&new);
    m.unused_exports = vec![UnusedExport {
        method: "метод".into(),
        state: UnusedState::NoCalls,
    }];
    let graph = metrics(vec![m]);
    let settings = one_rule("unused-export");
    let mut diff = difference();
    diff.modules_renamed.push(Renamed {
        from: old.key.clone(),
        to: new.key.clone(),
        uuid: "uuid".into(),
    });
    assert_eq!(
        run(
            &head,
            &graph,
            Some((&base, &metrics(vec![]))),
            Some(&diff),
            &settings
        ),
        vec![]
    );
    diff.modules_renamed.clear();
    diff.methods_moved.push(MovedMethod {
        method: "Метод".into(),
        from: old.key,
        to: new.key,
        to_method: "Метод".into(),
        basis: MoveBasis::NameAndBody,
        base_line: 1,
        line: 1,
    });
    assert_eq!(
        run(
            &head,
            &graph,
            Some((&base, &metrics(vec![]))),
            Some(&diff),
            &settings
        ),
        vec![]
    );
}
#[test]
fn unused_export_scope_hooks_and_public_api_are_respected() {
    let mut module = module("Модуль");
    module.methods = vec![method("Метод")];
    let mut m = metric(&module);
    m.unused_exports = vec![UnusedExport {
        method: "Метод".into(),
        state: UnusedState::NoCalls,
    }];
    let settings = one_rule("unused-export");
    for kind in [
        ModuleKind::ObjectModule,
        ModuleKind::FormModule,
        ModuleKind::CommandModule,
    ] {
        module.kind = kind;
        assert_eq!(
            run(
                &snapshot(vec![module.clone()]),
                &metrics(vec![m.clone()]),
                None,
                None,
                &settings
            ),
            vec![]
        );
    }
    module.kind = ModuleKind::CommonModule;
    module.role = ProjectRole::Test;
    assert_eq!(
        run(
            &snapshot(vec![module.clone()]),
            &metrics(vec![m.clone()]),
            None,
            None,
            &settings
        ),
        vec![]
    );
    module.role = ProjectRole::Production;
    module.methods[0].extension_hook = true;
    assert_eq!(
        run(
            &snapshot(vec![module.clone()]),
            &metrics(vec![m.clone()]),
            None,
            None,
            &settings
        ),
        vec![]
    );
    module.methods[0].extension_hook = false;
    let mut settings = settings;
    settings.public_api = vec!["мОДУЛЬ.Ме*".into()];
    assert_eq!(
        run(
            &snapshot(vec![module.clone()]),
            &metrics(vec![m.clone()]),
            None,
            None,
            &settings
        ),
        vec![]
    );
    settings.public_api.clear();
    module.belonging = Belonging::Adopted;
    module.kind = ModuleKind::ManagerModule;
    let f = run(&snapshot(vec![module]), &metrics(vec![m]), None, None, &settings);
    assert_eq!(
        f.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(),
        vec!["unused-export"]
    );
}
#[test]
fn export_changes_count_both_revisions_but_sites_only_head_for_all_kinds() {
    let module = module("Модуль");
    let head = snapshot(vec![module.clone()]);
    let graph = metrics(vec![]);
    let settings = one_rule("export-changed");
    let mut diff = difference();
    for change in [
        ExportChangeKind::Removed,
        ExportChangeKind::Moved,
        ExportChangeKind::SignatureChanged,
        ExportChangeKind::BodyChanged,
    ] {
        diff.exports_changed = vec![ExportChange {
            module: module.key.clone(),
            method: "Метод".into(),
            change: change.clone(),
            callers_base: vec![site(8), site(5)],
            callers_head: vec![site(8), site(6)],

            compatibility: Compatibility::NotApplicable,
            ..Default::default()
        }];
        assert_eq!(run(&head, &graph, None, Some(&diff), &settings), vec![]);
        let f = run(&head, &graph, Some((&head, &graph)), Some(&diff), &settings);
        let description = match change {
            ExportChangeKind::Added => "public interface expanded",
            ExportChangeKind::ExportRemoved => "no longer exported",
            ExportChangeKind::Removed => "removed",
            ExportChangeKind::Moved => "moved",
            ExportChangeKind::SignatureChanged => "signature changed",
            ExportChangeKind::BodyChanged => "only the body changed",
        };
        assert_eq!(
            f,
            vec![Finding {
                cause: None,
                rule: "export-changed".into(),
                level: Level::Info,
                module: Some(module.key.clone()),
                title: "exported method with callers changed".into(),
                advice: Some("check compatibility with all callers.".into()),
                message: format!(
                    "Exported method `Модуль.Метод`: {description}. Call sites in base: 2 (tests: 0), in head: 2 (tests: 0)."
                ),
                sites: vec![site(6), site(8)],
                value: None,
                base_value: None,
                threshold: None
            }]
        );
        diff.exports_changed[0].callers_base.clear();
        diff.exports_changed[0].callers_head = vec![site(6)];
        assert_eq!(
            run(&head, &graph, Some((&head, &graph)), Some(&diff), &settings),
            vec![Finding {
                cause: None,
                rule: "export-changed".into(),
                level: Level::Info,
                module: Some(module.key.clone()),
                title: "exported method with callers changed".into(),
                advice: Some("check compatibility with all callers.".into()),
                message: format!(
                    "Exported method `Модуль.Метод`: {description}. Call sites in base: 0 (tests: 0), in head: 1 (tests: 0)."
                ),
                sites: vec![site(6)],
                value: None,
                base_value: None,
                threshold: None
            }]
        );
        diff.exports_changed[0].callers_head.clear();
        assert_eq!(
            run(&head, &graph, Some((&head, &graph)), Some(&diff), &settings),
            vec![]
        );
    }
    assert_eq!(
        run(
            &head,
            &graph,
            Some((&head, &graph)),
            Some(&difference()),
            &settings
        ),
        vec![]
    );
}
fn unresolved(module: &Module, kind: UnresolvedKind, line: u32) -> UnresolvedCall {
    UnresolvedCall {
        kind,
        module: module.key.clone(),
        method: Some("Метод".into()),
        file: site(line).file,
        line,
        accessor: None,
        literal_module: None,
    }
}
#[test]
fn dynamic_calls_only_report_diff_additions_of_all_kinds() {
    let module = module("Модуль");
    let mut head = snapshot(vec![module.clone()]);
    let graph = metrics(vec![]);
    let settings = one_rule("dynamic-call");
    let mut diff = difference();
    diff.unresolved_added = vec![
        unresolved(&module, UnresolvedKind::CommonModuleAccessor, 5),
        unresolved(&module, UnresolvedKind::Eval, 6),
        unresolved(&module, UnresolvedKind::Execute, 7),
    ];
    diff.unresolved_added[0].accessor = Some("ОбщегоНазначения.ОбщийМодуль".into());
    diff.unresolved_added[0].literal_module = Some("Сервис".into());
    head.unresolved = diff.unresolved_added.clone();
    assert_eq!(run(&head, &graph, None, Some(&diff), &settings), vec![]);
    assert_eq!(
        run(
            &head,
            &graph,
            Some((&head, &graph)),
            Some(&difference()),
            &settings
        ),
        vec![]
    );
    let f = run(&head, &graph, Some((&head, &graph)), Some(&diff), &settings);
    assert_eq!(
        f.iter().map(|f| f.message.as_str()).collect::<Vec<_>>(),
        vec![
            "Module `Модуль`, line 5: new dynamic call - module lookup by name, `ОбщегоНазначения.ОбщийМодуль`, module `Сервис`.",
            "Module `Модуль`, line 6: new dynamic call - Eval.",
            "Module `Модуль`, line 7: new dynamic call - Execute."
        ]
    );
    assert_eq!(
        f.iter().map(|f| f.sites.clone()).collect::<Vec<_>>(),
        vec![vec![site(5)], vec![site(6)], vec![site(7)]]
    );
}
#[test]
fn unparsed_files_are_reported_in_project_mode_but_a_file_known_from_the_base_is_not_in_comparison() {
    let module = module("Модуль");
    let mut head = snapshot(vec![module.clone()]);
    let graph = metrics(vec![]);
    let settings = one_rule("unparsed-file");
    assert_eq!(run(&head, &graph, None, None, &settings), vec![]);
    head.unparsed = vec![
        UnparsedFile {
            file: module.path.clone(),
            line: Some(7),
            reason: "Unterminated string".into(),
        },
        UnparsedFile {
            file: "битый.mdo".into(),
            line: None,
            reason: "XML error".into(),
        },
    ];
    let expected = vec![
        Finding {
            cause: None,
            rule: "unparsed-file".into(),
            level: Level::Warn,
            module: None,
            title: "could not parse file".into(),
            advice: Some("fix the parse error and rerun the analysis.".into()),
            message: "Could not parse file `битый.mdo`: XML error.".into(),
            sites: vec![],
            value: None,
            base_value: None,
            threshold: None,
        },
        Finding {
            cause: None,
            rule: "unparsed-file".into(),
            level: Level::Warn,
            module: Some(module.key),
            title: "could not parse file".into(),
            advice: Some("fix the parse error and rerun the analysis.".into()),
            message: format!(
                "Could not parse file `{}`, line 7: Unterminated string.",
                module.path
            ),
            sites: vec![SiteRef {
                file: module.path,
                line: 7,
            }],
            value: None,
            base_value: None,
            threshold: None,
        },
    ];
    assert_eq!(run(&head, &graph, None, None, &settings), expected);
    // An existing parse failure in base produces no diff finding.
    assert_eq!(
        run(
            &head,
            &graph,
            Some((&head, &graph)),
            Some(&difference()),
            &settings
        ),
        vec![]
    );
}
#[test]
fn discrepancies_group_by_file_and_ignore_explained_in_both_modes() {
    let module = module("Модуль");
    let second = self::module("Другой");
    let mut head = snapshot(vec![module.clone(), second.clone()]);
    let graph = metrics(vec![]);
    let settings = one_rule("source-discrepancy");
    let discrepancy = Discrepancy {
        kind: DiscrepancyKind::LspOnly,
        file: module.path.clone(),
        line: 5,
        col: 0,
        target_module: None,
        target_method: None,
        explained: Some("local-name".into()),
        detail: "Local variable".into(),
    };
    head.discrepancies = vec![discrepancy.clone()];
    assert_eq!(run(&head, &graph, None, None, &settings), vec![]);
    assert_eq!(run(&head, &graph, Some((&head, &graph)), None, &settings), vec![]);
    let mut unexplained = discrepancy;
    unexplained.explained = None;
    unexplained.line = 8;
    head.discrepancies.push(unexplained.clone());
    unexplained.line = 6;
    head.discrepancies.push(unexplained.clone());
    unexplained.file = second.path.clone();
    unexplained.line = 9;
    head.discrepancies.push(unexplained);
    let expected = vec![
        Finding {
            cause: None,
            rule: "source-discrepancy".into(),
            level: Level::Warn,
            module: Some(second.key),
            title: "call detection sources disagree".into(),
            advice: Some("compare the listed code locations with the results from both sources.".into()),
            message: format!(
                "File `{}`: unexplained discrepancies between sources: 1.",
                second.path
            ),
            sites: vec![SiteRef {
                file: second.path,
                line: 9,
            }],
            value: None,
            base_value: None,
            threshold: None,
        },
        Finding {
            cause: None,
            rule: "source-discrepancy".into(),
            level: Level::Warn,
            module: Some(module.key),
            title: "call detection sources disagree".into(),
            advice: Some("compare the listed code locations with the results from both sources.".into()),
            message: format!(
                "File `{}`: unexplained discrepancies between sources: 2.",
                module.path
            ),
            sites: vec![
                SiteRef {
                    file: module.path.clone(),
                    line: 6,
                },
                SiteRef {
                    file: module.path,
                    line: 8,
                },
            ],
            value: None,
            base_value: None,
            threshold: None,
        },
    ];
    assert_eq!(run(&head, &graph, None, None, &settings), expected);
    assert_eq!(
        run(&head, &graph, Some((&head, &graph)), None, &settings),
        expected
    );
}
#[test]
fn all_levels_and_off_apply_to_each_rule_and_output_is_deterministic() {
    let a = module("А");
    let b = module("Б");
    let mut head = snapshot(vec![b.clone(), a.clone()]);
    head.modules[0].methods = vec![method("Метод")];
    head.unparsed = vec![UnparsedFile {
        file: "ошибка.mdo".into(),
        line: Some(1),
        reason: "Error".into(),
    }];
    head.discrepancies = vec![Discrepancy {
        kind: DiscrepancyKind::OwnOnly,
        file: "разница.bsl".into(),
        line: 1,
        col: 0,
        target_module: None,
        target_method: None,
        explained: None,
        detail: "Difference".into(),
    }];
    let mut m = metric(&b);
    m.ce = 30;
    m.lines = 2000;
    m.topic_count = 3;
    m.unused_exports = vec![UnusedExport {
        method: "Метод".into(),
        state: UnusedState::NoCalls,
    }];
    let mut graph = metrics(vec![m]);
    graph.components.mutual.push((
        ComponentKey::new("Рабочий", "А"),
        ComponentKey::new("Рабочий", "Б"),
    ));
    graph.components.contract_violations.push(ContractViolation {
        from_group: Some("Данные".into()),
        to_group: Some("Интерфейс".into()),
        contract: "Запрет".into(),
        from: a.key.clone(),
        to: b.key.clone(),
        sites: vec![site(20)],
        ..Default::default()
    });
    let empty = snapshot(vec![]);
    let empty_graph = metrics(vec![]);
    let mut diff = difference();
    diff.cycles_added = vec![cycle(&a, &b)];
    diff.sites_added.push(edge(&a, &b, 20));
    diff.removed_calls = vec![removed_call("Удалённый", "Метод", 3, RemovedKind::Module)];
    diff.exports_changed = vec![ExportChange {
        module: a.key,
        method: "Метод".into(),
        change: ExportChangeKind::Removed,
        callers_base: vec![site(5)],
        callers_head: vec![],

        compatibility: Compatibility::Incompatible,
        ..Default::default()
    }];
    diff.unresolved_added = vec![unresolved(&b, UnresolvedKind::Eval, 9)];
    add_boundary_rule_inputs(&head.modules[0], &mut graph, &mut diff);
    let all: Vec<_> = Settings::default().rules.keys().cloned().collect();
    for rule in &all {
        let mut diff = diff.clone();
        let mut head = head.clone();
        let mut graph = graph.clone();
        let reference_rule = ["server-calls", "complexity-growth"].contains(&rule.as_str());
        let mut reference_base = empty.clone();
        if reference_rule {
            let target = head.modules[0].clone();
            add_reference_rule_inputs(&target, &mut head, &mut reference_base, &mut graph, &mut diff);
        }
        let history_rule = ["hotspot", "pain-zone", "change-coupling"].contains(&rule.as_str());
        let history = history_rule.then(|| {
            diff.modules_changed.push(b.key.clone());
            HistoryInfo {
                modules: vec![ModuleHistory {
                    module: b.key.clone(),
                    commits: 40,
                    tasks: 3,
                    hotspot: rule == "hotspot",
                    pain: rule == "pain-zone",
                    ..Default::default()
                }],
                pairs: vec![ChangePair {
                    a: b.key.clone(),
                    b: head.modules[1].key.clone(),
                    shared: 6,
                    degree: 0.75,
                    ..Default::default()
                }],
                ..Default::default()
            }
        });
        if ["sdp", "god-module", "export-usage", "server-api"].contains(&rule.as_str()) {
            let target = head.modules[0].clone();
            add_signal_rule_inputs(&target, &mut head, &mut graph, &mut diff);
        }
        crate::rules::seed_subsystem_test_input(rule, &mut head, &mut graph);
        if rule == "api-break" {
            diff.exports_changed[0].public = true;
        }
        if rule == "hook-replace" || rule == "hook-modifying" {
            diff.hooks_changed = vec![HookChange {
                module: b.key.clone(),
                method: "Обёртка".into(),
                line: 5,
                base: None,
                head: HookState {
                    kind: if rule == "hook-replace" {
                        HookKind::Around
                    } else {
                        HookKind::ChangeAndValidate
                    },
                    target: Some("типовой".into()),
                    proceeds: false,
                },
            }];
        }
        let history_changed = HistoryModules::from(BTreeSet::from([b.key.clone()]));
        for (setting, level) in [
            (RuleLevel::Info, Level::Info),
            (RuleLevel::Warn, Level::Warn),
            (RuleLevel::Block, Level::Block),
        ] {
            let mut settings = one_rule(rule);
            settings.rules.insert(rule.clone(), setting);
            let check = |settings: &Settings| {
                evaluate(&RuleInput {
                    head: &head,
                    head_metrics: &graph,
                    base: Some((
                        if reference_rule {
                            &reference_base
                        } else if history_rule {
                            &head
                        } else {
                            &empty
                        },
                        &empty_graph,
                    )),
                    diff: Some(&diff),
                    settings,
                    history: history.as_ref(),
                    history_changed_modules: Some(&history_changed),
                })
                .findings
            };
            let f = check(&settings);
            assert_eq!(
                f.iter().map(|f| (&f.rule, &f.level)).collect::<Vec<_>>(),
                vec![(rule, &level)]
            );
            settings.rules.insert(rule.clone(), RuleLevel::Off);
            assert_eq!(check(&settings), vec![]);
        }
    }
    let settings = Settings::default();
    let expected = run(
        &head,
        &graph,
        Some((&empty, &empty_graph)),
        Some(&diff),
        &settings,
    );
    let texts = [
        (
            "removed-call",
            "removed module still called (1 call site)",
            "This MR removes or renames Module `Удалённый`, but these calls remain:",
            "restore the module or fix these calls.",
        ),
        (
            "architecture",
            "architecture contract violated",
            "Contract `Запрет` violated: forbidden direction: `Данные` must not call `Интерфейс` (call from `А` to `Б`).",
            "remove the forbidden call or reverse the dependency.",
        ),
        (
            "ce",
            "high Outgoing coupling",
            "`Б` depends on 30 modules. Outgoing coupling exceeds the threshold of 6.",
            "check whether the new dependency is necessary.",
        ),
        (
            "module-size",
            "module too large",
            "Module `Б` has 2000 lines, exceeding the threshold of 1000.",
            "split the module by responsibility.",
        ),
        (
            "new-cycle",
            "new dependency cycle",
            "New dependency cycle involving 2 modules: `А`, `Б`. New calls in the cycle: `А` → `Б`, line 20.",
            "break the cycle by extracting shared logic or reversing calls.",
        ),
        (
            "source-discrepancy",
            "call detection sources disagree",
            "File `разница.bsl`: unexplained discrepancies between sources: 1.",
            "compare the listed code locations with the results from both sources.",
        ),
        (
            "subsystem-cycle",
            "new mutual subsystem dependency",
            "New mutual dependency between subsystems `А`, `Б`. No new call sites. Subsystem membership or dependencies changed.",
            "reverse the calls or move shared logic into a separate component.",
        ),
        (
            "topics",
            "module covers multiple topics",
            "Module `Б`, topic count: 3, above the threshold of 1.",
            "move methods for different topics into separate modules.",
        ),
        (
            "unparsed-file",
            "could not parse file",
            "Could not parse file `ошибка.mdo`, line 1: Error.",
            "fix the parse error and rerun the analysis.",
        ),
        (
            "dynamic-call",
            "new call cannot be checked statically",
            "Module `Б`, line 9: new dynamic call - Eval.",
            "check the module and method names manually or replace the dynamic call with a direct call.",
        ),
        (
            "export-changed",
            "exported method with callers changed",
            "Exported method `А.Метод`: removed. Call sites in base: 1 (tests: 0), in head: 0 (tests: 0).",
            "check compatibility with all callers.",
        ),
        (
            "unused-export",
            "new exported method with no calls",
            "New exported method `Б.Метод` (line 1) has no calls. Export may be unnecessary.",
            "remove Export or add the method to the public interface list.",
        ),
    ];
    assert_eq!(
        expected
            .iter()
            .filter(|f| texts.iter().any(|t| t.0 == f.rule))
            .map(|f| (
                f.rule.as_str(),
                f.title.as_str(),
                f.message.as_str(),
                f.advice.as_deref().unwrap()
            ))
            .collect::<Vec<_>>(),
        texts
    );
    assert_eq!(
        expected
            .iter()
            .filter(|f| texts.iter().any(|t| t.0 == f.rule))
            .map(|f| f.rule.as_str())
            .collect::<Vec<_>>(),
        vec![
            "removed-call",
            "architecture",
            "ce",
            "module-size",
            "new-cycle",
            "source-discrepancy",
            "subsystem-cycle",
            "topics",
            "unparsed-file",
            "dynamic-call",
            "export-changed",
            "unused-export"
        ]
    );
    head.modules.reverse();
    assert_eq!(
        run(
            &head,
            &graph,
            Some((&empty, &empty_graph)),
            Some(&diff),
            &settings
        ),
        expected
    );
}
fn decision_finding(rule: &str, level: Level) -> Finding {
    Finding {
        cause: None,
        rule: rule.into(),
        level,
        module: None,
        title: "call detection sources disagree".into(),
        advice: Some("compare the listed code locations with the results from both sources.".into()),
        message: "Finding".into(),
        sites: vec![],
        value: None,
        base_value: None,
        threshold: None,
    }
}
#[test]
fn exit_decision_all_branches_and_sorted_unique_blocking_rules() {
    for mode in [RunMode::Block, RunMode::Warn] {
        for findings in [vec![], vec![decision_finding("export-changed", Level::Info)]] {
            assert_eq!(
                decide(&findings, mode.clone()),
                ExitDecision {
                    code: 0,
                    reason: "no findings".into()
                }
            );
        }
        assert_eq!(
            decide(&[decision_finding("ce", Level::Warn)], mode),
            ExitDecision {
                code: 74,
                reason: "Warnings present".into()
            }
        );
    }
    let mut findings = vec![
        decision_finding("removed-call", Level::Block),
        decision_finding("ce", Level::Block),
        decision_finding("removed-call", Level::Block),
    ];
    assert_eq!(
        decide(&findings, RunMode::Block),
        ExitDecision {
            code: 1,
            reason: "Blocking rule violations: ce, removed-call".into()
        }
    );
    assert_eq!(
        decide(&findings, RunMode::Warn),
        ExitDecision {
            code: 74,
            reason: "Warnings present. In warn mode these blocking rules count as warnings: ce, removed-call"
                .into()
        }
    );
    findings.push(decision_finding("topics", Level::Warn));
    assert_eq!(decide(&findings, RunMode::Block).code, 1);
    assert_eq!(decide(&findings, RunMode::Warn).code, 74);
}

#[test]
fn invalid_utf8_file_returns_settings_error() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let error = load(root, Some(Path::new("tests/data/invalid-utf8.toml"))).unwrap_err();
    assert_eq!(
        (error.file.as_str(), error.key.as_str()),
        ("tests/data/invalid-utf8.toml", "<file>")
    );
    assert!(error.reason.starts_with("Read error: "));
    assert!(!error.to_string().contains(env!("CARGO_MANIFEST_DIR")));
}
#[test]
fn findings_sort_by_module_within_rule_and_level() {
    let a = module("А");
    let b = module("Б");
    let head = snapshot(vec![b.clone(), a.clone()]);
    let mut ma = metric(&a);
    ma.ce = 21;
    let mut mb = metric(&b);
    mb.ce = 22;
    let graph = metrics(vec![mb.clone(), ma.clone()]);
    let settings = one_rule("ce");
    let expected = run(&head, &graph, None, None, &settings);
    assert_eq!(
        expected.iter().map(|f| (&f.module, f.value)).collect::<Vec<_>>(),
        vec![(&Some(a.key), Some(21)), (&Some(b.key), Some(22))]
    );
    assert_eq!(
        run(&head, &metrics(vec![ma, mb]), None, None, &settings),
        expected
    );
}

#[test]
fn lsp_pipeline_defaults_overrides_and_rejects_invalid_windows() {
    assert_eq!(parsed("").settings.lsp.pipeline, 32);
    assert_eq!(parsed("[lsp]\npipeline=32").deviations, vec![]);
    for pipeline in [1, 8] {
        let loaded = parsed(&format!("[lsp]\npipeline={pipeline}"));
        assert_eq!(loaded.settings.lsp.pipeline, pipeline);
        assert_eq!(
            loaded.deviations,
            vec![Deviation {
                key: "lsp.pipeline".into(),
                default: "32".into(),
                value: pipeline.to_string()
            }]
        );
    }
    for invalid in ["0", "-1", "4294967296", "'8'"] {
        let dir = Directory::new();
        dir.write("bsl-architect.toml", &format!("[lsp]\npipeline={invalid}"));
        assert!(
            load(&dir.0, None)
                .unwrap_err()
                .to_string()
                .contains("lsp.pipeline")
        );
    }
}

#[test]
fn ce_growth_explains_split_and_mixed_dependencies_without_changing_level() {
    let caller = module("Клиент");
    let donor = module("ПадьЛуг_Заплаты");
    let parts: Vec<_> = (0..4).map(|i| module(&format!("Часть{i}"))).collect();
    let fresh = module("ИмяМодуля");
    let unchanged: Vec<_> = (0..10).map(|i| module(&format!("Существующий{i}"))).collect();
    let mut diff = difference();
    diff.modules_split.push(Split {
        from: donor.key.clone(),
        into: parts.iter().map(|m| m.key.clone()).collect(),
        methods: 4,
    });
    let callee = |m: &Module| CalleeUsage {
        module: m.key.clone(),
        sites: 1,
    };
    for mixed in [false, true] {
        diff.edges_added.clear();
        diff.sites_added.clear();
        if mixed {
            diff.edges_added.push(ModuleEdgeDelta {
                from: caller.key.clone(),
                to: fresh.key.clone(),
                sites: 1,
            });
            diff.sites_added.push(edge(&caller, &fresh, 10));
        }
        let stable = if mixed { &unchanged[..2] } else { &unchanged[..] };
        let base = snapshot([vec![caller.clone(), donor.clone()], stable.to_vec()].concat());
        let head = snapshot(
            [
                vec![caller.clone(), fresh.clone()],
                parts.clone(),
                stable.to_vec(),
            ]
            .concat(),
        );
        let mut previous = metric(&caller);
        previous.callees = stable.iter().chain([&donor]).map(callee).collect();
        previous.ce = previous.callees.len() as u32;
        let mut current = metric(&caller);
        current.callees = stable
            .iter()
            .chain(parts.iter().take(if mixed { 3 } else { 4 }))
            .map(callee)
            .collect();
        if mixed {
            current.callees.push(callee(&fresh));
        }
        current.ce = current.callees.len() as u32;
        let findings = run(
            &head,
            &metrics(vec![current.clone()]),
            Some((&base, &metrics(vec![previous.clone()]))),
            Some(&diff),
            &one_rule("ce"),
        );
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].level, Level::Warn);
        assert_eq!(findings[0].value, Some(i64::from(current.ce)));
        assert_eq!(findings[0].base_value, Some(i64::from(previous.ce)));
        assert_eq!(
            findings[0].message,
            if mixed {
                "`Клиент` now depends on 3 more modules (`ИмяМодуля`, line 10, 2 more without new call sites). Outgoing coupling 3 → 6. Reason for the increase: +2 from splitting `ПадьЛуг_Заплаты`, +1 new dependency (`ИмяМодуля`)."
            } else {
                "`Клиент` now depends on 3 more modules. Outgoing coupling 11 → 14. Reason for the increase: module `ПадьЛуг_Заплаты` split and the caller now uses 4 parts."
            }
        );
        if !mixed {
            // One part was already called. Growth is +2, but all four parts are used.
            let mut old = previous.clone();
            old.callees.push(callee(&parts[0]));
            old.ce += 1;
            let mut old_snapshot = base.clone();
            old_snapshot.modules.push(parts[0].clone());
            let findings = run(
                &head,
                &metrics(vec![current.clone()]),
                Some((&old_snapshot, &metrics(vec![old]))),
                Some(&diff),
                &one_rule("ce"),
            );
            assert_eq!(
                findings[0].message,
                "`Клиент` now depends on 2 more modules. Outgoing coupling 12 → 14. Reason for the increase: module `ПадьЛуг_Заплаты` split and the caller now uses 4 parts."
            );
        }
        // Keeping the original dependency rules out replacement by parts of the donor module.
        current.callees.push(callee(&donor));
        current.ce += 1;
        let findings = run(
            &head,
            &metrics(vec![current.clone()]),
            Some((&base, &metrics(vec![previous.clone()]))),
            Some(&diff),
            &one_rule("ce"),
        );
        assert_eq!(
            findings[0].message,
            if mixed { "`Клиент` now depends on 4 more modules (`ИмяМодуля`, line 10, 3 more without new call sites). Outgoing coupling 3 → 7." } else { "`Клиент` now depends on 4 more modules. Outgoing coupling 11 → 15. Module `ПадьЛуг_Заплаты` split and 4 parts are used, calls to the donor module remain." }.to_string()
        );
    }
}

#[test]
fn green_checks_require_complete_diff_and_enabled_clean_rules() {
    let head = snapshot(vec![module("Модуль")]);
    let graph = metrics(vec![]);
    let diff = difference();
    let settings = Settings::default();
    let evaluate_checks = |head: &Snapshot, base: &Snapshot, diff: &DiffResult, settings: &Settings| {
        evaluate(&RuleInput {
            history: None,
            history_changed_modules: None,
            head,
            head_metrics: &graph,
            base: Some((base, &graph)),
            diff: Some(diff),
            settings,
        })
        .checks
    };
    let expected = vec![
        Check {
            id: "removed-call".into(),
            text: "No calls to removed methods or modules.".into(),
        },
        Check {
            id: "new-cycle".into(),
            text: "No new dependency cycles.".into(),
        },
        Check {
            id: "modules".into(),
            text: "No new or removed modules.".into(),
        },
        Check {
            id: "parse".into(),
            text: "All files parsed. No unexplained discrepancies between sources.".into(),
        },
        Check {
            id: "api-visibility".into(),
            text: "No new calls to internal methods of other modules.".into(),
        },
        Check {
            id: "external-internal-api".into(),
            text: "No new calls to internal modules of the base configuration.".into(),
        },
        Check {
            id: "api-break".into(),
            text: "No breaking public interface changes.".into(),
        },
        Check {
            id: "hook-replace".into(),
            text: "No new interceptors fully replace a standard method.".into(),
        },
        Check {
            id: "god-module".into(),
            text: "No new overloaded modules.".into(),
        },
        Check {
            id: "sdp".into(),
            text: "No new dependencies from stable modules to less stable ones.".into(),
        },
    ];
    assert_eq!(evaluate_checks(&head, &head, &diff, &settings), expected);
    assert_eq!(
        evaluate(&RuleInput {
            history: None,
            history_changed_modules: None,
            head: &head,
            head_metrics: &graph,
            base: None,
            diff: None,
            settings: &settings
        })
        .checks,
        vec![]
    );
    for (rule, id) in [
        ("removed-call", "removed-call"),
        ("new-cycle", "new-cycle"),
        ("god-module", "god-module"),
        ("sdp", "sdp"),
        ("unparsed-file", "parse"),
        ("source-discrepancy", "parse"),
        ("api-visibility", "api-visibility"),
        ("external-internal-api", "external-internal-api"),
    ] {
        let mut disabled = settings.clone();
        disabled.rules.insert(rule.into(), RuleLevel::Off);
        assert_eq!(
            evaluate_checks(&head, &head, &diff, &disabled),
            expected
                .iter()
                .filter(|c| c.id != id)
                .cloned()
                .collect::<Vec<_>>()
        );
    }
    let mut incomplete = head.clone();
    incomplete.unparsed.push(UnparsedFile {
        file: "Ошибка.bsl".into(),
        line: Some(1),
        reason: "Unterminated string".into(),
    });
    assert_eq!(evaluate_checks(&incomplete, &head, &diff, &settings), vec![]);
    assert_eq!(evaluate_checks(&head, &incomplete, &diff, &settings), vec![]);
    for kind in 0..4 {
        let mut changed = diff.clone();
        match kind {
            0 => changed.modules_added.push(key("Новый")),
            1 => changed.modules_removed.push(key("Старый")),
            2 => changed.modules_renamed.push(Renamed {
                from: key("До"),
                to: key("После"),
                uuid: "id".into(),
            }),
            _ => changed.modules_split.push(Split {
                from: key("Донор"),
                into: vec![key("Часть")],
                methods: 1,
            }),
        }
        assert_eq!(
            evaluate_checks(&head, &head, &changed, &settings),
            expected
                .iter()
                .filter(|c| c.id != "modules")
                .cloned()
                .collect::<Vec<_>>()
        );
    }
    let mut changed = diff.clone();
    changed
        .removed_calls
        .push(removed_call("Удалённый", "Метод", 5, RemovedKind::Method));
    assert_eq!(
        evaluate_checks(&head, &head, &changed, &settings),
        expected
            .iter()
            .filter(|c| c.id != "removed-call")
            .cloned()
            .collect::<Vec<_>>()
    );
    let mut changed = diff.clone();
    changed.cycles_added.push(cycle(&module("А"), &module("Б")));
    assert_eq!(
        evaluate_checks(&head, &head, &changed, &settings),
        expected
            .iter()
            .filter(|c| c.id != "new-cycle")
            .cloned()
            .collect::<Vec<_>>()
    );
    let mut discrepancy = head.clone();
    discrepancy.discrepancies.push(Discrepancy {
        kind: DiscrepancyKind::OwnOnly,
        file: "Модуль.bsl".into(),
        line: 1,
        col: 0,
        target_module: None,
        target_method: None,
        explained: None,
        detail: "mismatch".into(),
    });
    assert_eq!(
        evaluate_checks(&discrepancy, &head, &diff, &settings),
        expected
            .iter()
            .filter(|c| c.id != "parse")
            .cloned()
            .collect::<Vec<_>>()
    );
    let mut disabled = settings.clone();
    disabled.rules.values_mut().for_each(|l| *l = RuleLevel::Off);
    assert_eq!(
        evaluate_checks(&head, &head, &diff, &disabled),
        vec![expected[2].clone()]
    );
    assert_eq!(
        evaluate_checks(&head, &discrepancy, &diff, &settings),
        expected
            .iter()
            .filter(|c| c.id != "parse")
            .cloned()
            .collect::<Vec<_>>()
    );
    discrepancy.discrepancies[0].explained = Some("global-unqualified".into());
    assert_eq!(evaluate_checks(&head, &discrepancy, &diff, &settings), expected);
}

#[test]
fn cohesion_thresholds_decode_deviations_and_invalid_values() {
    assert_eq!(
        parsed("[thresholds]\ncohesion_yellow=2\ncohesion_red=4").deviations,
        vec![]
    );
    let loaded = parsed("[thresholds]\ncohesion_yellow=3\ncohesion_red=5");
    assert_eq!(
        (
            loaded.settings.thresholds.cohesion_yellow,
            loaded.settings.thresholds.cohesion_red
        ),
        (3, 5)
    );
    assert_eq!(
        loaded.deviations,
        vec![
            Deviation {
                key: "thresholds.cohesion_red".into(),
                default: "4".into(),
                value: "5".into()
            },
            Deviation {
                key: "thresholds.cohesion_yellow".into(),
                default: "2".into(),
                value: "3".into()
            }
        ]
    );
    for value in ["-1", "4294967296", "'4'"] {
        let dir = Directory::new();
        dir.write(
            "bsl-architect.toml",
            &format!("[thresholds]\ncohesion_red={value}"),
        );
        assert_eq!(load(&dir.0, None).unwrap_err().key, "thresholds.cohesion_red");
    }
}

#[test]
fn outgoing_growth_names_new_dependencies_and_first_new_call_sites() {
    let caller = module("Клиент");
    let a = module("А");
    let b = module("Б");
    let base = snapshot(vec![caller.clone(), a.clone(), b.clone()]);
    let head = base.clone();
    let mut old = metric(&caller);
    old.ce = 1;
    old.callees = vec![CalleeUsage {
        module: a.key.clone(),
        sites: 1,
    }];
    let mut current = old.clone();
    current.ce = 2;
    current.callees.push(CalleeUsage {
        module: b.key.clone(),
        sites: 2,
    });
    let mut diff = difference();
    diff.edges_added.push(ModuleEdgeDelta {
        from: caller.key.clone(),
        to: b.key.clone(),
        sites: 2,
    });
    diff.sites_added = vec![
        edge(&caller, &b, 30),
        edge(&caller, &b, 20),
        edge(&caller, &a, 10),
    ];
    // With a threshold of 2, ce of 2 exceeds half the threshold for a new dependency.
    let mut settings = one_rule("ce");
    settings.thresholds.ce = 2;
    let findings = run(
        &head,
        &metrics(vec![current]),
        Some((&base, &metrics(vec![old]))),
        Some(&diff),
        &settings,
    );
    assert_eq!(findings.len(), 1);
    let f = &findings[0];
    assert_eq!((&f.rule, &f.level), (&"ce".to_string(), &Level::Warn));
    assert_eq!(f.title, "module depends on more modules");
    assert_eq!(
        f.message,
        "`Клиент` now depends on one more module (`Б`, line 20). Outgoing coupling 1 → 2."
    );
    assert_eq!(
        f.advice.as_deref(),
        Some("check whether the new dependency is necessary.")
    );
    assert_eq!(
        f.sites,
        vec![SiteRef {
            file: site(20).file,
            line: 20
        }]
    );
}

#[test]
fn outgoing_growth_preserves_two_targets_on_one_line_and_counts_replacements() {
    for (arrived, removed, names, departure) in [
        (2, 1, "`А`, line 20; `Б`, line 20", "1 old dependency was removed"),
        (
            3,
            2,
            "`А`, line 20; `Б`, line 20; `В`, line 20",
            "2 old dependencies were removed",
        ),
    ] {
        let caller = module("Клиент");
        let new_targets = [module("А"), module("Б"), module("В")];
        let retained = (0..8 - removed)
            .map(|i| module(&format!("Общая{i}")))
            .collect::<Vec<_>>();
        let gone = (0..removed)
            .map(|i| module(&format!("Прежняя{i}")))
            .collect::<Vec<_>>();
        let base = snapshot(
            std::iter::once(caller.clone())
                .chain(retained.iter().cloned())
                .chain(gone.iter().cloned())
                .collect(),
        );
        let head = snapshot(
            std::iter::once(caller.clone())
                .chain(retained.iter().cloned())
                .chain(new_targets.iter().take(arrived).cloned())
                .collect(),
        );
        let mut old = metric(&caller);
        old.ce = 8;
        old.callees = retained
            .iter()
            .chain(&gone)
            .map(|m| CalleeUsage {
                module: m.key.clone(),
                sites: 1,
            })
            .collect();
        let mut current = old.clone();
        current.ce = 9;
        current.callees = retained
            .iter()
            .chain(new_targets.iter().take(arrived))
            .map(|m| CalleeUsage {
                module: m.key.clone(),
                sites: 1,
            })
            .collect();
        let mut diff = difference();
        diff.edges_added = new_targets
            .iter()
            .take(arrived)
            .map(|m| ModuleEdgeDelta {
                from: caller.key.clone(),
                to: m.key.clone(),
                sites: 1,
            })
            .collect();
        diff.sites_added = new_targets
            .iter()
            .take(arrived)
            .map(|m| edge(&caller, m, 20))
            .collect();
        let findings = run(
            &head,
            &metrics(vec![current]),
            Some((&base, &metrics(vec![old]))),
            Some(&diff),
            &one_rule("ce"),
        );
        assert_eq!(findings.len(), 1);
        assert_eq!(
            findings[0].message,
            format!(
                "`Клиент` now depends on {arrived} new modules ({names}), {departure}. Outgoing coupling 8 → 9."
            )
        );
        assert_eq!(
            findings[0].sites,
            vec![
                SiteRef {
                    file: site(20).file,
                    line: 20
                };
                arrived
            ]
        );
    }
}

#[test]
fn metric_messages_distinguish_parts_of_the_same_document() {
    let mut manager = module("Заказ");
    manager.key = ModuleKey::new("Расширение", "Document.Заказ", Some("ManagerModule"));
    let mut object = manager.clone();
    object.key = ModuleKey::new("Расширение", "Document.Заказ", Some("ObjectModule"));
    let head = snapshot(vec![manager.clone(), object.clone()]);
    let graph = metrics(
        [&manager, &object]
            .map(|m| {
                let mut metric = metric(m);
                metric.lines = 1001;
                metric.topic_count = 2;
                metric.topic_source = TopicSource::Settings;
                metric
            })
            .into(),
    );
    let mut settings = one_rule("module-size");
    settings.rules.insert("topics".into(), RuleLevel::Warn);
    let findings = run(&head, &graph, None, None, &settings);
    assert_eq!(
        findings.iter().map(|f| f.message.as_str()).collect::<Vec<_>>(),
        vec![
            "Module `Document.Заказ/Manager` has 1001 lines, exceeding the threshold of 1000.",
            "Module `Document.Заказ/Object` has 1001 lines, exceeding the threshold of 1000.",
            "Module `Document.Заказ/Manager`, topic count: 2, above the threshold of 1.",
            "Module `Document.Заказ/Object`, topic count: 2, above the threshold of 1.",
        ]
    );
}

fn key(name: &str) -> ModuleKey {
    module(name).key
}

fn add_boundary_rule_inputs(target: &Module, graph: &mut GraphMetrics, diff: &mut DiffResult) {
    let method = target.methods[0].name.clone();
    let call = BoundaryCall {
        from: target.key.clone(),
        to: target.key.clone(),
        method: method.clone(),
        file: target.path.clone(),
        line: 42,
        ..Default::default()
    };
    let entry = BoundaryMethod {
        module: target.key.clone(),
        method: method.clone(),
        file: target.path.clone(),
        line: target.methods[0].name_line,
    };
    let mut dependency = call.clone();
    dependency.to = ModuleKey::new(target.key.project(), "CommonModule.Сосед", None);
    let dependency_target = dependency.to.clone();
    graph.boundaries = BoundaryReport {
        private_calls: vec![call.clone()],
        overridable_calls: vec![call.clone()],
        overridable_dependencies: vec![dependency],
        overridable_shape: vec![entry.clone()],
        exports_outside_api: vec![entry],
        external_internal: vec![ExternalBoundaryCall {
            from: target.key.clone(),
            module: "БазаСлужебный".into(),
            method: method.clone(),
            file: target.path.clone(),
            line: 43,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut internal = edge(target, target, 42);
    internal.file = target.path.clone();
    internal.to = Target::Internal {
        module: target.key.clone(),
        method: method.clone(),
    };
    diff.sites_added.push(internal.clone());
    let mut dependency_site = internal.clone();
    dependency_site.to = Target::Internal {
        module: dependency_target.clone(),
        method: method.clone(),
    };
    diff.sites_added.push(dependency_site);
    internal.line = 43;
    internal.to = Target::External {
        module: "БазаСлужебный".into(),
        method: method.clone(),
    };
    diff.sites_added.push(internal);
    diff.edges_added.push(ModuleEdgeDelta {
        from: target.key.clone(),
        to: dependency_target,
        sites: 1,
    });
    diff.methods_added.push(MethodRef {
        module: target.key.clone(),
        method,
        line: target.methods[0].name_line,
    });
}

#[allow(clippy::needless_update)]
fn add_signal_rule_inputs(
    target: &Module,
    head: &mut Snapshot,
    graph: &mut GraphMetrics,
    diff: &mut DiffResult,
) {
    let mut server = module("СерверныйИнтерфейс");
    server.methods = vec![method("НоваяТочка")];
    server.common = Some(CommonModuleProps {
        server_call: true,
        ..Default::default()
    });
    let current = graph.modules.iter_mut().find(|m| m.module == target.key).unwrap();
    current.lines = current.lines.max(1001);
    current.exports = 20;
    current.lcom4 = current.lcom4.max(5);
    current.god = true;
    current.ca_files = current.ce * 9;
    current.instability = Some(0.1);
    current.caller_groups = ["Первый", "Второй"]
        .map(|name| {
            let mut group = CallerGroup {
                methods: vec![name.into()],
                ..Default::default()
            };
            group.callers = vec![module(name).key];
            group
        })
        .into();
    graph.modules.push(ModuleMetrics {
        module: server.key.clone(),
        ce: 1,
        ca_files: 0,
        instability: Some(1.0),
        ..Default::default()
    });
    diff.edges_added.push(ModuleEdgeDelta {
        from: target.key.clone(),
        to: server.key.clone(),
        sites: 1,
    });
    diff.methods_added.push(MethodRef {
        module: server.key.clone(),
        method: "НоваяТочка".into(),
        line: server.methods[0].name_line,
        ..Default::default()
    });
    diff.methods_added.push(MethodRef {
        module: target.key.clone(),
        method: target.methods[0].name.clone(),
        line: target.methods[0].name_line,
        ..Default::default()
    });
    diff.sites_added.push(edge(target, &server, 1));
    head.modules.push(server);
}

mod compat;

#[allow(clippy::needless_update)]
fn add_reference_rule_inputs(
    target: &Module,
    head: &mut Snapshot,
    base: &mut Snapshot,
    graph: &mut GraphMetrics,
    diff: &mut DiffResult,
) {
    let mut old = target.clone();
    old.methods = vec![Method {
        name: "Усложнённый".into(),
        name_line: 8001,
        line_start: 8001,
        line_end: 8008,
        complexity: 21,
        ..Default::default()
    }];
    if let Some(module) = base.modules.iter_mut().find(|m| m.key == target.key) {
        module.methods.extend(old.methods);
    } else {
        base.modules.push(old);
    }
    let current = head.modules.iter_mut().find(|m| m.key == target.key).unwrap();
    current.methods.push(Method {
        name: "Усложнённый".into(),
        name_line: 8001,
        line_start: 8001,
        line_end: 8008,
        complexity: 22,
        ..Default::default()
    });
    current.methods.push(Method {
        name: "Клиентский".into(),
        name_line: 8010,
        line_start: 8010,
        line_end: 8018,
        context: MethodContext::Client,
        ..Default::default()
    });
    graph
        .modules
        .iter_mut()
        .find(|m| m.module == target.key)
        .unwrap()
        .server_calls
        .push(ServerCalls {
            method: "Клиентский".into(),
            line: 8010,
            sites: 4,
            ..Default::default()
        });
    diff.methods_added.push(MethodRef {
        module: target.key.clone(),
        method: "Клиентский".into(),
        line: 8010,
        ..Default::default()
    });
    diff.methods_changed.push(MethodChange {
        module: target.key.clone(),
        base_module: target.key.clone(),
        method: "Усложнённый".into(),
        base_method: "Усложнённый".into(),
        line: 8001,
        base_line: 8001,
        ..Default::default()
    });
}

#[path = "../../bsla-report/tests/common/mod.rs"]
mod comment_text_guard;

/// English labels retain the Document prefix. Only the listed display names may use it.
pub(crate) fn assert_display_labels(text: &str, documents: &[&str]) {
    for key in [":Document.", "ManagerModule", "CommonModule."] {
        assert!(!text.contains(key), "{text}");
    }
    for suffix in text.split("Document.").skip(1) {
        let label = suffix.split(['`', '.']).next().unwrap();
        assert!(documents.contains(&label), "{text}");
    }
}

/// Shared wording checks for rule tests across the crate.
pub(crate) fn assert_rule_text(finding: &Finding, project: bool) {
    comment_text_guard::assert_finding(finding, project);
}

/// With a ce threshold of 2, growth from a new dependency must exceed half the threshold. Growth from a
/// split has no threshold.
fn ce_threshold_two() -> Settings {
    let mut settings = one_rule("ce");
    settings.thresholds.ce = 2;
    settings
}
/// New call sites from the caller to each target on line 10.
fn sites_to(from: &Module, targets: &[&Module]) -> Vec<Edge> {
    targets.iter().map(|target| edge(from, target, 10)).collect()
}
#[test]
fn split_cause_requires_one_donor_in_base_and_only_its_parts() {
    let caller = module("Клиент");
    let donor = module("Донор");
    let another = module("ДругойДонор");
    let a = module("ЧастьА");
    let b = module("ЧастьБ");
    let other = module("НоваяЦель");
    let extra = module("ЕщёЧасть");
    let callee = |m: &Module| CalleeUsage {
        module: m.key.clone(),
        sites: 1,
    };
    let base = snapshot(vec![caller.clone(), donor.clone(), another.clone()]);
    let head = snapshot(
        [&caller, &a, &b, &other, &extra, &donor]
            .map(Module::clone)
            .to_vec(),
    );
    let mut diff = difference();
    diff.modules_split = vec![Split {
        from: donor.key.clone(),
        into: vec![a.key.clone(), b.key.clone()],
        methods: 2,
    }];
    let mut old = metric(&caller);
    old.callees = vec![callee(&donor)];
    let mut new = metric(&caller);
    new.callees = vec![callee(&a), callee(&b)];
    let settings = ce_threshold_two();
    let sites = sites_to(&caller, &[&a, &b, &other, &extra, &donor]);
    for scenario in 0..6 {
        let mut old = old.clone();
        let mut new = new.clone();
        let mut diff = diff.clone();
        if scenario != 0 {
            diff.sites_added = sites.clone();
        }
        let expected = match scenario {
            0 => Some(FindingCause::ModuleSplit {
                donor: donor.key.clone(),
                parts: 2,
            }),
            1 => {
                new.callees.extend([callee(&other), callee(&extra)]);
                None
            }
            2 => {
                old.callees.clear();
                None
            }
            3 => {
                old.callees.push(callee(&another));
                new.callees.extend([callee(&other), callee(&extra)]);
                diff.modules_split.push(Split {
                    from: another.key.clone(),
                    into: vec![other.key.clone(), extra.key.clone()],
                    methods: 2,
                });
                None
            }
            4 => {
                old.callees.push(callee(&another));
                new.callees.push(callee(&donor));
                diff.modules_split.push(Split {
                    from: another.key.clone(),
                    into: vec![a.key.clone(), b.key.clone()],
                    methods: 2,
                });
                None
            }
            _ => {
                old.callees.push(callee(&another));
                new.callees.push(callee(&other));
                diff.modules_split[0].into.push(other.key.clone());
                diff.modules_split.push(Split {
                    from: another.key.clone(),
                    into: vec![other.key.clone(), extra.key.clone()],
                    methods: 2,
                });
                diff.methods_moved.push(MovedMethod {
                    from: another.key.clone(),
                    to: other.key.clone(),
                    method: "Расчёт".into(),
                    to_method: "Расчёт".into(),
                    basis: MoveBasis::NameAndBody,
                    base_line: 1,
                    line: 1,
                });
                None
            }
        };
        old.ce = old.callees.len() as u32;
        new.ce = new.callees.len() as u32;
        let findings = run(
            &head,
            &metrics(vec![new]),
            Some((&base, &metrics(vec![old]))),
            Some(&diff),
            &settings,
        );
        assert_eq!(findings.len(), 1, "scenario {scenario}");
        assert_eq!(findings[0].cause, expected, "scenario {scenario}");
        assert_eq!(
            findings[0].advice.as_deref(),
            if scenario == 0 {
                Some(
                    "if the caller needs all these parts, the increase is expected. Otherwise, check which parts it needs.",
                )
            } else {
                Some("check whether the new dependency is necessary.")
            }
        );
    }
}

mod api_texts;
mod texts;
