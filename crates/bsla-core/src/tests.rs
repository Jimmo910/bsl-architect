use crate::*;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

fn key(name: &str) -> ModuleKey {
    ModuleKey::new("Проект", &format!("CommonModule.{name}"), None)
}

fn method(name: &str, line: u32) -> Method {
    Method {
        name: name.into(),
        kind: MethodKind::Procedure,
        export: true,
        line_start: line,
        line_end: line + 1,
        name_line: line,
        name_col: 10,
        params: vec!["Я".into(), "А".into()],
        annotations: vec![Annotation {
            name: "НаСервере".into(),
            argument: None,
        }],
        body_hash: "abc".into(),
        signature_hash: "def".into(),
        body_sketch: vec![1, 2, 3],
        module_vars_used: vec!["Я".into(), "А".into()],
        ..Default::default()
    }
}

fn module(name: &str) -> Module {
    Module {
        key: key(name),
        project: "Проект".into(),
        role: ProjectRole::Production,
        kind: ModuleKind::CommonModule,
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        path: format!("Проект/src/CommonModules/{name}/Module.bsl"),
        uuid: Some(name.into()),
        belonging: Belonging::Own,
        common: Some(CommonModuleProps {
            server: true,
            client_managed: false,
            client_ordinary: false,
            external_connection: false,
            server_call: true,
            global: false,
            privileged: false,
            return_values_reuse: "DontUse".into(),
        }),
        lines: 8,
        methods: vec![method("Я", 1), method("А", 5)],
        module_vars: vec![ModuleVar {
            name: "Состояние".into(),
            export: false,
            line: 1,
        }],
        has_body: true,
        ..Default::default()
    }
}

fn edge(file: &str, line: u32, col: u32, to: &str) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Both,
        from_module: Some(key("Источник")),
        from_method: Some("Вызов".into()),
        from_object: None,
        to: Target::Internal {
            module: key(to),
            method: "Выполнить".into(),
        },
        file: file.into(),
        line,
        col,
        method_line: line,
        method_col: col,
        method_end_col: col + 9,
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        object_belongings: Default::default(),
        subsystems: vec![],
        revision: Revision {
            sha: None,
            dirty: true,
            label: "Working tree".into(),
        },
        projects: vec![Project {
            name: "Проект".into(),
            role: ProjectRole::Production,
            configuration_name: "Расширение".into(),
            uuid: "uuid".into(),
            is_extension: true,
            name_prefix: None,
        }],
        modules: vec![module("Я"), module("А")],
        edges: vec![
            edge("z.bsl", 2, 0, "А"),
            edge("a.bsl", 7, 2, "Я"),
            edge("a.bsl", 1, 3, "Я"),
            edge("a.bsl", 1, 2, "Я"),
            edge("a.bsl", 1, 2, "А"),
        ],
        unresolved: vec![UnresolvedCall {
            kind: UnresolvedKind::Eval,
            module: key("А"),
            method: None,
            file: "a.bsl".into(),
            line: 3,
            accessor: None,
            literal_module: None,
        }],
        unparsed: vec![UnparsedFile {
            file: "bad.bsl".into(),
            line: Some(4),
            reason: "Unterminated string".into(),
        }],
        discrepancies: vec![Discrepancy {
            kind: DiscrepancyKind::OwnOnly,
            file: "a.bsl".into(),
            line: 1,
            col: 2,
            target_module: Some("А".into()),
            target_method: Some("Выполнить".into()),
            explained: None,
            detail: "Missing LSP reference".into(),
        }],
        unclassified_receivers: 2,
    }
}

#[test]
fn module_key_builds_and_parses_contract_examples() {
    for (project, owner, part, expected) in [
        (
            "DEMOEXT",
            "CommonModule.ПадьЛуг_Заплаты",
            None,
            "DEMOEXT:CommonModule.ПадьЛуг_Заплаты",
        ),
        (
            "DEMOEXT",
            "Document.ЗаказКлиента",
            Some("ManagerModule"),
            "DEMOEXT:Document.ЗаказКлиента/ManagerModule",
        ),
        (
            "DEMOEXT",
            "DataProcessor.ПадьЛуг_Лот",
            Some("Form.Форма"),
            "DEMOEXT:DataProcessor.ПадьЛуг_Лот/Form.Форма",
        ),
        (
            "DEMOEXT",
            "Configuration",
            Some("SessionModule"),
            "DEMOEXT:Configuration/SessionModule",
        ),
        (
            "папка/проект",
            "Configuration",
            None,
            "папка/проект:Configuration",
        ),
    ] {
        let built = ModuleKey::new(project, owner, part);
        assert_eq!(built.to_string(), expected);
        let parsed = ModuleKey(expected.into());
        assert_eq!(parsed.project(), project);
        assert_eq!(parsed.owner(), owner);
        assert_eq!(parsed.part(), part);
        assert_eq!(serde_json::to_value(&built).unwrap(), json!(expected));
    }
}

#[test]
fn module_key_malformed_input_does_not_panic() {
    let invalid = ModuleKey("БезРазделителя".into());
    assert_eq!(
        (invalid.project(), invalid.owner(), invalid.part()),
        ("", "БезРазделителя", None)
    );
    let empty = ModuleKey::new("", "", None);
    assert_eq!((empty.project(), empty.owner(), empty.part()), ("", "", None));
}

#[test]
fn names_fold_unicode_without_merging_yo_and_e() {
    assert_eq!(name::fold("ПАДЬлуг_ЁжABC"), "падьлуг_ёжabc");
    assert_eq!(name::fold("İΣ"), "i\u{307}σ");
    assert_eq!(name::fold(""), "");
    assert!(name::eq("ЗаКаЗABC", "заказabc"));
    assert!(!name::eq("Ёлка", "Елка"));
}

#[test]
fn masks_match_whole_unicode_strings() {
    for (pattern, text, expected) in [
        ("*", "", true),
        ("", "", true),
        ("", "А", false),
        ("Имя", "имЯ", true),
        ("Имя", "ИмяДругое", false),
        ("*ТЕСТ*", "ПроектТестов", true),
        ("А?В", "а😀в", true),
        ("А?В", "ав", false),
        ("?", "ё", true),
        ("?", "", false),
        ("?", "😀", true),
        ("Е*", "Ёлка", false),
        ("A*B*C", "aXXbYYbZZc", true),
        ("*a?b", "aaacb", true),
        ("a**?", "ab", true),
        ("*a?b", "aaac", false),
        ("*?*?", "a", false),
        ("*?*?", "ab", true),
        ("a*", "a", true),
        ("[А]", "А", false),
        ("[А]", "[а]", true),
    ] {
        assert_eq!(
            mask::Mask::new(pattern).matches(text),
            expected,
            "{pattern:?}: {text:?}"
        );
    }
}

#[test]
fn line_index_translates_utf8_and_utf16_with_all_newlines() {
    let index = pos::LineIndex::new("А😀Б\r\nx\nя\rZ");
    assert_eq!(index.line_count(), 4);
    for (byte, position) in [
        (0, (1, 0)),
        (2, (1, 1)),
        (6, (1, 3)),
        (8, (1, 4)),
        (10, (2, 0)),
        (11, (2, 1)),
        (12, (3, 0)),
        (14, (3, 1)),
        (15, (4, 0)),
        (16, (4, 1)),
    ] {
        assert_eq!(index.position(byte), Some(position));
        assert_eq!(index.offset(position.0, position.1), Some(byte));
    }
    for invalid in [1, 3, 4, 5, 7, 9, 13, 17, usize::MAX] {
        assert_eq!(index.position(invalid), None, "byte {invalid}");
    }
    for (line, col) in [(0, 0), (1, 2), (1, 5), (2, 2), (5, 0), (u32::MAX, 0)] {
        assert_eq!(index.offset(line, col), None);
    }
}

#[test]
fn line_counts_and_eof_positions_cover_empty_and_trailing_lines() {
    for (text, count, eof) in [
        ("", 0, (1, 0)),
        ("А", 1, (1, 1)),
        ("x\n", 1, (2, 0)),
        ("\r\n", 1, (2, 0)),
        ("\r", 1, (2, 0)),
        ("\n\n", 2, (3, 0)),
        ("a\r\nb", 2, (2, 1)),
        ("a\rb", 2, (2, 1)),
        ("a\nb", 2, (2, 1)),
    ] {
        let index = pos::LineIndex::new(text);
        assert_eq!(index.line_count(), count);
        assert_eq!(index.position(text.len()), Some(eof));
        assert_eq!(index.offset(eof.0, eof.1), Some(text.len()));
    }
}

#[test]
fn text_io_creates_directories_and_removes_only_initial_bom() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Каталог/Текст.bsl");
    fs::write_text(&path, "\u{feff}Перем А;\u{feff}\n").unwrap();
    assert_eq!(
        std::fs::read(fs::extended(&path)).unwrap(),
        "Перем А;\u{feff}\n".as_bytes()
    );
    assert_eq!(fs::read_text(&path).unwrap(), "Перем А;\u{feff}\n");
    std::fs::write(fs::extended(&path), b"\xef\xbb\xbfUTF-8").unwrap();
    assert_eq!(fs::read_text(&path).unwrap(), "UTF-8");
    fs::write_text(&path, "").unwrap();
    assert_eq!(fs::read_text(&path).unwrap(), "");
}

#[test]
fn text_io_reports_path_for_missing_and_invalid_utf8_files() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Ошибка.bsl");
    let missing = fs::read_text(&path).unwrap_err().to_string();
    assert!(missing.contains("Ошибка.bsl"));
    assert!(missing.contains("Could not read"));
    std::fs::write(fs::extended(&path), [0xff, 0xfe]).unwrap();
    let invalid = fs::read_text(&path).unwrap_err().to_string();
    assert_eq!(invalid, format!("Invalid UTF-8 in {}", fs::display_path(&path)));
    let bad_child = path.join("Ребёнок.bsl");
    assert!(
        fs::write_text(&bad_child, "текст")
            .unwrap_err()
            .to_string()
            .contains("Could not create directory")
    );
}

#[test]
fn relative_paths_are_nfc_and_use_forward_slashes() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let path = root.join("Проект/и\u{306}/Модуль.bsl");
    assert_eq!(fs::rel_path(root, &path), "Проект/й/Модуль.bsl");
    assert_eq!(fs::rel_path(root, root), "");
    assert_eq!(
        fs::rel_path(root, "Проект/./А/../Модуль.bsl"),
        "Проект/Модуль.bsl"
    );
    assert_eq!(
        fs::rel_path(root.join("один"), root.join("два/Модуль.bsl")),
        "../два/Модуль.bsl"
    );
    assert_eq!(fs::rel_path("repo", "repo/Модуль.bsl"), "Модуль.bsl");
}

#[cfg(not(windows))]
#[test]
fn extended_paths_are_unchanged_outside_windows() {
    assert_eq!(
        fs::extended("Каталог/Модуль.bsl"),
        std::path::PathBuf::from("Каталог/Модуль.bsl")
    );
}

#[cfg(windows)]
#[test]
fn extended_windows_paths_support_drive_unc_and_existing_prefix() {
    for (path, expected) in [
        (r"C:\Путь\Модуль.bsl", r"\\?\C:\Путь\Модуль.bsl"),
        (r"\\сервер\ресурс\Модуль.bsl", r"\\?\UNC\сервер\ресурс\Модуль.bsl"),
        (r"\\?\C:\Путь\Модуль.bsl", r"\\?\C:\Путь\Модуль.bsl"),
    ] {
        assert_eq!(fs::extended(path), std::path::PathBuf::from(expected));
    }
    assert!(fs::extended("Модуль.bsl").is_absolute());
}

#[test]
fn snapshot_json_roundtrip_preserves_nulls_and_contract_names() {
    let original = snapshot();
    let value = serde_json::to_value(&original).unwrap();
    assert_eq!(value["revision"]["sha"], Value::Null);
    assert_eq!(value["projects"][0]["role"], "production");
    assert_eq!(value["projects"][0]["name_prefix"], Value::Null);
    assert_eq!(value["modules"][0]["kind"], "common_module");
    assert_eq!(value["modules"][0]["part"], Value::Null);
    assert_eq!(value["edges"][0]["source"], "both");
    assert_eq!(value["edges"][0]["from_object"], Value::Null);
    assert_eq!(
        value["edges"][0]["to"],
        json!({"internal": {"module": key("А"), "method": "Выполнить"}})
    );
    assert_eq!(serde_json::from_value::<Snapshot>(value).unwrap(), original);
}

#[test]
fn settings_defaults_match_every_specified_value_and_roundtrip() {
    let expected = json!({
        "projects": {"test_masks": ["yaxunit", "*tests*", "*тест*"], "exclude": []},
        "thresholds": {"server_calls": 3, "complexity": 20, "ce": 6, "cohesion_yellow": 2, "cohesion_red": 4, "module_lines": 1000, "topics": 1,
            "sdp_gap": 0.1, "god_lines": 1000, "god_exports": 20, "god_cohesion": 5, "god_ce": 4},
        "thresholds_test": {"ce": 9, "module_lines": 0, "topics": null},
        "rules": {"hotspot":"info", "pain-zone":"info", "change-coupling":"off","removed-call": "block", "new-cycle": "warn", "ce": "warn", "module-size": "warn",
            "unused-export": "info", "topics": "warn", "export-changed": "info", "dynamic-call": "info",
            "unparsed-file": "warn", "source-discrepancy": "warn",
            "api-visibility": "warn", "overridable-call": "warn", "overridable-shape": "warn",
            "overridable-dependency": "warn", "external-internal-api": "warn", "export-outside-api": "info", "api-break": "warn", "hook-replace": "warn", "hook-modifying": "info",
            "sdp": "info", "export-usage": "info", "god-module": "warn", "server-api": "info", "server-calls": "info", "complexity-growth": "info", "subsystem-cycle": "warn", "architecture": "warn", "subsystem-cohesion":"warn", "subsystem-suggestion":"info", "no-subsystem":"warn"},
        "boundaries": {"internal_modules": ["*Служебный*", "*Internal*"], "allowed": []},
        "usage": {"min_exports": 8, "min_callers": 3, "exclude": []},
        "components": {"shared_data_max_users":5,"min_objects":4,"min_group":2,"cohesive_share":0.6,"dump_share":0.4,"interface_only":[],"suggest_min_objects":5,"suggest_min_shared_callers":2,"suggest_min_sites":5,"suggest_min_share":0.3,"suggest_covered_share":0.8,"ignore_suggestions":[],"generic_stems":["Настройки","Настройка","Обработка","Обновление","Выгрузка","Загрузка","Обмен","Работа","Получение","Создание","Заполнение","Проверка","Общий","Общие","Общего","Сервис","Утилиты","Интеграция"],"hint_min_sites":3,"exempt":[],"container_is_placement":false},
        "architecture": {"groups": [], "layers": [], "forbidden": [], "independent": [], "only_through": []},
        "public_api": [], "topics": [],
        "dynamic": {"module_accessors": ["ОбщегоНазначения.ОбщийМодуль", "ОбщегоНазначенияКлиент.ОбщийМодуль",
            "ОбщегоНазначенияКлиентСервер.ОбщийМодуль", "CommonUse.CommonModule", "Common.CommonModule", "CommonClient.CommonModule"]},
        "by_name": {"functions": [
            {"function": "ОбщегоНазначения.ВыполнитьМетодКонфигурации", "argument": 0},
            {"function": "ДлительныеОперации.ВыполнитьВФоне", "argument": 0},
            {"function": "ДлительныеОперации.ВыполнитьФункцию", "argument": 1},
            {"function": "ДлительныеОперации.ВыполнитьПроцедуру", "argument": 1},
            {"function": "ФоновыеЗадания.Выполнить", "argument": 0}],
            "properties": ["Процедура", "Procedure", "ИмяМетода"], "any_literal": false},
        "external": {"modules": []},
        "history": {"enabled": true, "months": 12, "max_files_per_commit": 50, "max_objects_per_commit": 20, "task_digits_min": 4, "task_digits_max": 6, "coupling_min_shared": 5, "coupling_min_degree": 0.5, "coupling_same_family": false, "wide_commit_objects": 5, "hotspot_min_commits": 40, "hotspot_min_lines": 1000, "pain_min_callers": 10, "pain_min_commits": 10},
        "lsp": {"jvm_args": [], "startup_timeout_s": 600, "request_timeout_s": 120, "max_passes": 5, "pipeline": 32}
    });
    let settings = Settings::default();
    assert_eq!(serde_json::to_value(&settings).unwrap(), expected);
    assert_eq!(serde_json::from_value::<Settings>(expected).unwrap(), settings);
}

#[test]
fn settings_reject_unknown_fields_at_every_nested_level() {
    let mut base = serde_json::to_value(Settings::default()).unwrap();
    base["topics"] = json!([{"name": "Учёт", "modules": ["*"], "methods": ["*"]}]);
    for pointer in [
        "",
        "/projects",
        "/components",
        "/thresholds",
        "/thresholds_test",
        "/topics/0",
        "/dynamic",
        "/by_name",
        "/by_name/functions/0",
        "/external",
        "/lsp",
    ] {
        let mut invalid = base.clone();
        invalid
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("unknown".into(), json!(true));
        let error = serde_json::from_value::<Settings>(invalid)
            .unwrap_err()
            .to_string();
        assert!(error.contains("unknown field `unknown`"), "{pointer}: {error}");
    }
    base["rules"]["ce"] = json!("invalid");
    assert!(
        serde_json::from_value::<Settings>(base)
            .unwrap_err()
            .to_string()
            .contains("unknown variant")
    );
}

#[test]
fn snapshot_normalization_uses_call_position_and_preserves_declaration_order() {
    let mut data = snapshot();
    data.projects.push(Project {
        name: "А".into(),
        ..data.projects[0].clone()
    });
    data.unparsed.push(UnparsedFile {
        file: "a.bsl".into(),
        line: None,
        reason: "Error".into(),
    });
    data.unresolved.push(UnresolvedCall {
        file: "0.bsl".into(),
        line: 10,
        ..data.unresolved[0].clone()
    });
    data.discrepancies.push(Discrepancy {
        file: "0.bsl".into(),
        ..data.discrepancies[0].clone()
    });
    data.normalize();
    assert_eq!(
        data.projects
            .iter()
            .map(|project| project.name.as_str())
            .collect::<Vec<_>>(),
        ["А", "Проект"]
    );
    assert_eq!(
        data.modules
            .iter()
            .map(|module| module.key.clone())
            .collect::<Vec<_>>(),
        [key("А"), key("Я")]
    );
    assert_eq!(
        data.edges,
        [
            edge("a.bsl", 1, 2, "А"),
            edge("a.bsl", 1, 2, "Я"),
            edge("a.bsl", 1, 3, "Я"),
            edge("a.bsl", 7, 2, "Я"),
            edge("z.bsl", 2, 0, "А")
        ]
    );
    assert_eq!(
        data.modules[0]
            .methods
            .iter()
            .map(|method| method.name.as_str())
            .collect::<Vec<_>>(),
        ["Я", "А"]
    );
    assert_eq!(data.modules[0].methods[0].params, ["Я", "А"]);
    assert_eq!(data.modules[0].methods[0].module_vars_used, ["А", "Я"]);
    assert_eq!(
        data.unparsed
            .iter()
            .map(|file| file.file.as_str())
            .collect::<Vec<_>>(),
        ["a.bsl", "bad.bsl"]
    );
    assert_eq!(
        data.unresolved
            .iter()
            .map(|call| call.file.as_str())
            .collect::<Vec<_>>(),
        ["0.bsl", "a.bsl"]
    );
    assert_eq!(
        data.discrepancies
            .iter()
            .map(|item| item.file.as_str())
            .collect::<Vec<_>>(),
        ["0.bsl", "a.bsl"]
    );
    let normalized = data.clone();
    data.normalize();
    assert_eq!(data, normalized);
}

fn metrics(name: &str) -> ModuleMetrics {
    ModuleMetrics {
        depth_next: Some(key("Следующий")),
        module: key(name),
        ce: 1,
        ce_sites: 2,
        ce_external: 1,
        ca_files: 3,
        ca_sites: 4,
        ca_test_files: 1,
        ca_test_sites: 2,
        instability: Some(0.25),
        lcom4: 2,
        lcom4_groups: vec![vec!["Я".into()], vec!["Б".into(), "А".into()]],
        topic_source: TopicSource::Settings,
        topics: vec![
            Topic {
                name: "Я".into(),
                source: TopicSource::Settings,
                methods: vec!["Я".into()],
            },
            Topic {
                name: "А".into(),
                source: TopicSource::Settings,
                methods: vec!["Б".into(), "А".into()],
            },
        ],
        topic_count: 2,
        lines: 8,
        methods: 3,
        exports: 3,
        callers: ["Я", "А"]
            .map(|name| CallerUsage {
                module: key(name),
                test: false,
                sites: 2,
                methods_used: vec!["Б".into(), "А".into()],
                exports_total: 3,
                topics_used: vec!["Я".into(), "А".into()],
            })
            .into(),
        callees: ["Я", "А"]
            .map(|name| CalleeUsage {
                module: key(name),
                sites: 1,
            })
            .into(),
        externals: ["Я", "А"]
            .map(|name| ExternalUsage {
                module: name.into(),
                sites: 1,
            })
            .into(),
        unused_exports: ["Я", "А"]
            .map(|name| UnusedExport {
                method: name.into(),
                state: UnusedState::NoCalls,
            })
            .into(),
        ..Default::default()
    }
}

fn cycle(left: &str, right: &str) -> Cycle {
    Cycle {
        modules: vec![key(right), key(left)],
        edges: vec![
            CycleEdge {
                from: key(right),
                to: key(left),
                sites: 1,
            },
            CycleEdge {
                from: key(left),
                to: key(right),
                sites: 2,
            },
        ],
    }
}

fn assert_normalized_metrics(data: &ModuleMetrics) {
    assert_eq!(data.lcom4_groups, [vec!["А", "Б"], vec!["Я"]]);
    assert_eq!(
        data.topics,
        [
            Topic {
                name: "А".into(),
                source: TopicSource::Settings,
                methods: vec!["А".into(), "Б".into()]
            },
            Topic {
                name: "Я".into(),
                source: TopicSource::Settings,
                methods: vec!["Я".into()]
            }
        ]
    );
    assert_eq!(
        data.callers,
        ["А", "Я"].map(|name| CallerUsage {
            module: key(name),
            test: false,
            sites: 2,
            methods_used: vec!["А".into(), "Б".into()],
            exports_total: 3,
            topics_used: vec!["А".into(), "Я".into()]
        })
    );
    assert_eq!(
        data.callees,
        ["А", "Я"].map(|name| CalleeUsage {
            module: key(name),
            sites: 1
        })
    );
    assert_eq!(
        data.externals,
        ["А", "Я"].map(|name| ExternalUsage {
            module: name.into(),
            sites: 1
        })
    );
    assert_eq!(
        data.unused_exports,
        ["А", "Я"].map(|name| UnusedExport {
            method: name.into(),
            state: UnusedState::NoCalls
        })
    );
    assert_eq!((data.ce, data.ca_files, data.instability), (1, 3, Some(0.25)));
}

fn assert_normalized_cycle(data: &Cycle, left: &str, right: &str) {
    assert_eq!(data.modules, [key(left), key(right)]);
    assert_eq!(
        data.edges,
        [
            CycleEdge {
                from: key(left),
                to: key(right),
                sites: 2
            },
            CycleEdge {
                from: key(right),
                to: key(left),
                sites: 1
            }
        ]
    );
}

#[test]
fn graph_normalization_sorts_every_nested_collection() {
    let mut graph = GraphMetrics {
        components: Default::default(),
        modules: vec![metrics("Я"), metrics("А")],
        cycles: vec![cycle("Б", "Я"), cycle("А", "Б")],
        sdp_violations: ["Я", "А"]
            .map(|name| SdpViolation {
                from: key(name),
                to: key("Цель"),
                from_instability: 0.25,
                to_instability: 0.5,
            })
            .into(),
        ..Default::default()
    };
    graph.normalize();
    assert_eq!(
        graph
            .modules
            .iter()
            .map(|module| module.module.clone())
            .collect::<Vec<_>>(),
        [key("А"), key("Я")]
    );
    for data in &graph.modules {
        assert_normalized_metrics(data);
    }
    assert_normalized_cycle(&graph.cycles[0], "А", "Б");
    assert_normalized_cycle(&graph.cycles[1], "Б", "Я");
    assert_eq!(
        graph.sdp_violations,
        ["А", "Я"].map(|name| SdpViolation {
            from: key(name),
            to: key("Цель"),
            from_instability: 0.25,
            to_instability: 0.5
        })
    );
    let normalized = graph.clone();
    graph.normalize();
    assert_eq!(graph, normalized);
    assert_eq!(
        serde_json::from_str::<GraphMetrics>(&serde_json::to_string(&graph).unwrap()).unwrap(),
        graph
    );
}

fn diff_result() -> DiffResult {
    DiffResult { ..Default::default() }
}

#[test]
fn diff_normalization_sorts_changes_and_nested_metrics() {
    let mut diff = diff_result();
    diff.modules_added = vec![key("Я"), key("А")];
    diff.modules_removed = diff.modules_added.clone();
    diff.modules_changed = diff.modules_added.clone();
    for name in ["Я", "А"] {
        diff.modules_renamed.push(Renamed {
            from: key(name),
            to: key("Новое"),
            uuid: name.into(),
        });
        diff.modules_split.push(Split {
            from: key(name),
            into: vec![key("Я"), key("А")],
            methods: 2,
        });
        diff.methods_moved.push(MovedMethod {
            method: name.into(),
            from: key("Откуда"),
            to: key("Куда"),
            to_method: name.into(),
            basis: MoveBasis::NameAndBody,
            base_line: 1,
            line: 1,
        });
        diff.edges_added.push(ModuleEdgeDelta {
            from: key(name),
            to: key("Цель"),
            sites: 2,
        });
        diff.edges_removed.push(ModuleEdgeDelta {
            from: key(name),
            to: key("Цель"),
            sites: 1,
        });
        diff.metric_deltas.push(MetricDelta {
            relation: DeltaRelation::Changed,
            base_module: Some(key(name)),
            head_module: Some(key(name)),
            base: Some(metrics(name)),
            head: Some(metrics(name)),
        });
        diff.exports_changed.push(ExportChange {
            module: key(name),
            method: "Метод".into(),
            change: ExportChangeKind::BodyChanged,
            callers_head: vec![SiteRef {
                file: "head.bsl".into(),
                line: 1,
            }],
            callers_base: vec![
                SiteRef {
                    file: "z.bsl".into(),
                    line: 1,
                },
                SiteRef {
                    file: "a.bsl".into(),
                    line: 2,
                },
            ],

            compatibility: Compatibility::BodyOnly,
            ..Default::default()
        });
        diff.removed_calls.push(RemovedCall {
            kind: RemovedKind::Method,
            module: "Удалённый".into(),
            method: "Метод".into(),
            file: name.into(),
            line: 3,
            from_module: key(name),
            from_method: None,
            ..Default::default()
        });
        diff.unresolved_added.push(UnresolvedCall {
            file: name.into(),
            ..snapshot().unresolved[0].clone()
        });
    }
    diff.cycles_added = vec![cycle("Б", "Я"), cycle("А", "Б")];
    diff.cycles_removed = diff.cycles_added.clone();
    diff.normalize();
    assert_eq!(diff.modules_added, [key("А"), key("Я")]);
    assert_eq!(diff.modules_removed, [key("А"), key("Я")]);
    assert_eq!(diff.modules_changed, [key("А"), key("Я")]);
    for (index, name) in ["А", "Я"].into_iter().enumerate() {
        assert_eq!(
            diff.modules_renamed[index],
            Renamed {
                from: key(name),
                to: key("Новое"),
                uuid: name.into()
            }
        );
        assert_eq!(
            diff.modules_split[index],
            Split {
                from: key(name),
                into: vec![key("А"), key("Я")],
                methods: 2
            }
        );
        assert_eq!(diff.methods_moved[index].method, name);
        assert_eq!(
            diff.edges_added[index],
            ModuleEdgeDelta {
                from: key(name),
                to: key("Цель"),
                sites: 2
            }
        );
        assert_eq!(
            diff.edges_removed[index],
            ModuleEdgeDelta {
                from: key(name),
                to: key("Цель"),
                sites: 1
            }
        );
        assert_eq!(diff.metric_deltas[index].base_module, Some(key(name)));
        assert_normalized_metrics(diff.metric_deltas[index].base.as_ref().unwrap());
        assert_normalized_metrics(diff.metric_deltas[index].head.as_ref().unwrap());
        assert_eq!(diff.exports_changed[index].module, key(name));
        assert_eq!(
            diff.exports_changed[index].callers_base,
            [
                SiteRef {
                    file: "a.bsl".into(),
                    line: 2
                },
                SiteRef {
                    file: "z.bsl".into(),
                    line: 1
                }
            ]
        );
        assert_eq!(diff.removed_calls[index].file, name);
        assert_eq!(diff.unresolved_added[index].file, name);
    }
    for cycles in [&diff.cycles_added, &diff.cycles_removed] {
        assert_normalized_cycle(&cycles[0], "А", "Б");
        assert_normalized_cycle(&cycles[1], "Б", "Я");
    }
    let normalized = diff.clone();
    diff.normalize();
    assert_eq!(diff, normalized);
    assert_eq!(
        serde_json::from_str::<DiffResult>(&serde_json::to_string(&diff).unwrap()).unwrap(),
        diff
    );
}

#[test]
fn empty_normalization_is_safe_and_does_not_invent_data() {
    let mut graph = GraphMetrics { ..Default::default() };
    let expected_graph = graph.clone();
    graph.normalize();
    assert_eq!(graph, expected_graph);
    let mut diff = diff_result();
    let expected_diff = diff.clone();
    diff.normalize();
    assert_eq!(diff, expected_diff);
    let mut data = snapshot();
    data.projects.clear();
    data.modules.clear();
    data.edges.clear();
    data.unresolved.clear();
    data.unparsed.clear();
    data.discrepancies.clear();
    let expected_snapshot = data.clone();
    data.normalize();
    assert_eq!(data, expected_snapshot);
}

#[test]
fn project_model_and_source_results_roundtrip_contract_data() {
    let model = ProjectModel {
        subsystems: vec![],
        projects: snapshot().projects,
        objects: vec![MdObject {
            project: "Проект".into(),
            kind: "CommonModule".into(),
            name: "А".into(),
            uuid: "uuid".into(),
            belonging: Belonging::Adopted,
            common: module("А").common,
            attributes: vec!["Реквизит".into()],
            module_files: vec![ModuleFile {
                implicit_names: vec![],
                key: key("А"),
                kind: ModuleKind::CommonModule,
                part: None,
                path: "a.bsl".into(),
            }],
        }],
        metadata_refs: vec![MetadataRef {
            object: "ScheduledJob.Задание".into(),
            file: "job.mdo".into(),
            line: 5,
            handler: "А.Выполнить".into(),
        }],
        unparsed: snapshot().unparsed,
    };
    assert_eq!(
        serde_json::from_str::<ProjectModel>(&serde_json::to_string(&model).unwrap()).unwrap(),
        model
    );
    let own = OwnExtraction {
        modules: vec![module("А")],
        edges: vec![Edge {
            source: EdgeSource::Own,
            ..edge("a.bsl", 1, 0, "А")
        }],
        unresolved: snapshot().unresolved,
        unparsed: vec![],
        rejected: vec![RejectedCandidate {
            file: "a.bsl".into(),
            method_line: 1,
            method_col: 2,
            receiver: "А".into(),
            method: "Метод".into(),
            reason: RejectReason::LocalName,
        }],
        unbound_calls: vec![],
        literal_sites: vec![],
        unclassified_receivers: 1,
        ..Default::default()
    };
    assert_eq!(
        serde_json::from_str::<OwnExtraction>(&serde_json::to_string(&own).unwrap()).unwrap(),
        own
    );
    let index = LspIndex {
        server_version: "1.1.0-rc.10".into(),
        references: [(
            format!("{}#Метод", key("А")),
            vec![Location {
                file: "a.bsl".into(),
                line: 1,
                col: 2,
                end_col: 5,
            }],
        )]
        .into(),
        symbols: [(key("А").to_string(), vec!["Метод".into()])].into(),
    };
    assert_eq!(
        serde_json::from_str::<LspIndex>(&serde_json::to_string(&index).unwrap()).unwrap(),
        index
    );
}

#[test]
fn optional_fields_are_present_as_null_in_json() {
    let data = snapshot();
    let encoded = serde_json::to_value(data).unwrap();
    for (object, field) in [
        ("/revision", "sha"),
        ("/projects/0", "name_prefix"),
        ("/modules/0", "part"),
        ("/modules/0/methods/0/annotations/0", "argument"),
        ("/edges/0", "from_object"),
        ("/unresolved/0", "method"),
        ("/unresolved/0", "accessor"),
        ("/unresolved/0", "literal_module"),
        ("/discrepancies/0", "explained"),
    ] {
        assert_eq!(
            encoded.pointer(object).unwrap().as_object().unwrap().get(field),
            Some(&Value::Null),
            "{object}/{field}"
        );
    }
}

#[test]
fn enum_variants_have_snake_case_json_names() {
    fn check<T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug>(
        variants: &[(T, &str)],
    ) {
        for (variant, expected) in variants {
            assert_eq!(serde_json::to_value(variant).unwrap(), json!(expected));
            assert_eq!(serde_json::from_value::<T>(json!(expected)).unwrap(), *variant);
        }
    }
    check(&[
        (ModuleKind::CommonModule, "common_module"),
        (ModuleKind::ManagerModule, "manager_module"),
        (ModuleKind::ObjectModule, "object_module"),
        (ModuleKind::RecordSetModule, "record_set_module"),
        (ModuleKind::ValueManagerModule, "value_manager_module"),
        (ModuleKind::FormModule, "form_module"),
        (ModuleKind::CommandModule, "command_module"),
        (ModuleKind::ApplicationModule, "application_module"),
        (ModuleKind::Unknown, "unknown"),
    ]);
    check(&[
        (CallForm::CommonModule, "common_module"),
        (CallForm::Manager, "manager"),
        (CallForm::GlobalUnqualified, "global_unqualified"),
        (CallForm::Internal, "internal"),
        (CallForm::NameArgument, "name_argument"),
        (CallForm::NameProperty, "name_property"),
        (CallForm::NameLiteral, "name_literal"),
        (CallForm::NotifyDescription, "notify_description"),
        (CallForm::EventSubscription, "event_subscription"),
        (CallForm::ScheduledJob, "scheduled_job"),
        (CallForm::OtherMetadata, "other_metadata"),
        (CallForm::Unrecognized, "unrecognized"),
    ]);
    check(&[
        (ProjectRole::Production, "production"),
        (ProjectRole::Test, "test"),
    ]);
    check(&[(Belonging::Own, "own"), (Belonging::Adopted, "adopted")]);
    check(&[
        (MethodKind::Procedure, "procedure"),
        (MethodKind::Function, "function"),
    ]);
    check(&[
        (EdgeKind::Call, "call"),
        (EdgeKind::ByName, "by_name"),
        (EdgeKind::Metadata, "metadata"),
    ]);
    check(&[
        (EdgeSource::Lsp, "lsp"),
        (EdgeSource::Own, "own"),
        (EdgeSource::Both, "both"),
    ]);
    check(&[
        (UnresolvedKind::CommonModuleAccessor, "common_module_accessor"),
        (UnresolvedKind::Eval, "eval"),
        (UnresolvedKind::Execute, "execute"),
    ]);
    check(&[
        (DiscrepancyKind::LspOnly, "lsp_only"),
        (DiscrepancyKind::OwnOnly, "own_only"),
        (DiscrepancyKind::SymbolLspOnly, "symbol_lsp_only"),
        (DiscrepancyKind::SymbolOwnOnly, "symbol_own_only"),
    ]);
    check(&[
        (TopicSource::Settings, "settings"),
        (TopicSource::Split, "split"),
        (TopicSource::Lcom4, "lcom4"),
    ]);
    check(&[
        (UnusedState::NoCalls, "no_calls"),
        (UnusedState::TestsOnly, "tests_only"),
        (UnusedState::InternalOnly, "internal_only"),
    ]);
    check(&[
        (DeltaRelation::Added, "added"),
        (DeltaRelation::Removed, "removed"),
        (DeltaRelation::Renamed, "renamed"),
        (DeltaRelation::Changed, "changed"),
        (DeltaRelation::Neighbor, "neighbor"),
    ]);
    check(&[
        (RemovedKind::Module, "module"),
        (RemovedKind::Method, "method"),
        (RemovedKind::ExportRemoved, "export_removed"),
    ]);
    check(&[
        (MoveBasis::NameAndBody, "name_and_body"),
        (MoveBasis::Name, "name"),
        (MoveBasis::Similarity, "similarity"),
    ]);
    check(&[(RunMode::Warn, "warn"), (RunMode::Block, "block")]);
    check(&[
        (ReportMode::Project, "project"),
        (ReportMode::Diff, "diff"),
        (ReportMode::Query, "query"),
    ]);
    check(&[
        (Direction::Callers, "callers"),
        (Direction::Callees, "callees"),
        (Direction::Both, "both"),
    ]);

    check(&[
        (ExportChangeKind::Removed, "removed"),
        (ExportChangeKind::Moved, "moved"),
        (ExportChangeKind::SignatureChanged, "signature_changed"),
        (ExportChangeKind::BodyChanged, "body_changed"),
    ]);
    check(&[
        (Level::Info, "info"),
        (Level::Warn, "warn"),
        (Level::Block, "block"),
    ]);
    check(&[
        (RuleLevel::Off, "off"),
        (RuleLevel::Info, "info"),
        (RuleLevel::Warn, "warn"),
        (RuleLevel::Block, "block"),
    ]);
    check(&[
        (RejectReason::LocalName, "local_name"),
        (RejectReason::ModuleVar, "module_var"),
        (RejectReason::DeletedBlock, "deleted_block"),
        (RejectReason::DynamicAccessor, "dynamic_accessor"),
    ]);
    let external = Target::External {
        module: "Внешний".into(),
        method: "Метод".into(),
    };
    assert_eq!(
        serde_json::to_value(&external).unwrap(),
        json!({"external": {"module": "Внешний", "method": "Метод"}})
    );
}

#[path = "contract_tests.rs"]
mod contract;

#[test]
fn windows_relative_prefixes_are_parsed_on_every_os() {
    let suffix = "DEMOEXT/src/CommonModules/Модуль/Module.bsl";
    for root in [r"C:\repo", r"\\?\C:\repo", "c:/repo/"] {
        for prefix in [r"c:\repo\", r"\\?\C:\repo\", "C:/repo/"] {
            assert_eq!(fs::rel_path(root, format!("{prefix}{suffix}")), suffix);
        }
    }
    for root in [
        r"\\server\share\repo",
        r"\\?\UNC\server\share\repo",
        "//server/share/repo/",
    ] {
        for prefix in [
            r"\\server\share\repo\",
            r"\\?\UNC\server\share\repo\",
            "//server/share/repo/",
        ] {
            assert_eq!(fs::rel_path(root, format!("{prefix}{suffix}")), suffix);
        }
    }
    assert_eq!(
        fs::rel_path(r"\\server\share\repo", r"\\?\UNC\server\share\repo"),
        ""
    );
    assert_eq!(fs::rel_path(r"C:\repo", r"c:/repo/./А/../й.bsl"), "й.bsl");
    assert_eq!(
        fs::rel_path(r"\\server\share\repo", r"\\server\share\repo-other\Модуль.bsl"),
        "../repo-other/Модуль.bsl"
    );
    assert_eq!(
        fs::rel_path(r"C:\repo", "DEMOEXT/Module.bsl"),
        "DEMOEXT/Module.bsl"
    );
}

#[test]
fn plain_path_for_external_programs_drops_the_extended_prefix_only_on_windows() {
    use std::path::PathBuf;
    let drive = r"\\?\E:\Каталог\server.jar";
    let unc = r"\\?\UNC\сервер\ресурс\server.jar";
    if cfg!(windows) {
        // Java 21 cannot load classes from a jar given an extended path.
        assert_eq!(fs::plain(drive), PathBuf::from(r"E:\Каталог\server.jar"));
        assert_eq!(fs::plain(unc), PathBuf::from(r"\\сервер\ресурс\server.jar"));
        assert_eq!(
            fs::plain(r"E:\Каталог\server.jar"),
            PathBuf::from(r"E:\Каталог\server.jar")
        );
    } else {
        // Outside Windows the same string is an ordinary name and must remain unchanged.
        assert_eq!(fs::plain(drive), PathBuf::from(drive));
        assert_eq!(fs::plain(unc), PathBuf::from(unc));
        assert_eq!(
            fs::plain("/каталог/server.jar"),
            PathBuf::from("/каталог/server.jar")
        );
    }
}

#[test]
fn display_paths_hide_extended_prefix_and_preserve_ordinary_spelling() {
    for (path, expected) in [
        (r"\\?\C:\Каталог\Модуль.bsl", r"C:\Каталог\Модуль.bsl"),
        (r"\\?\UNC\server\share\Модуль.bsl", r"\\server\share\Модуль.bsl"),
        ("//?/UNC/server/share/Модуль.bsl", r"\\server\share\Модуль.bsl"),
        ("//?/C:/Каталог/Модуль.bsl", r"C:\Каталог\Модуль.bsl"),
        (r"\\server\share\Модуль.bsl", r"\\server\share\Модуль.bsl"),
        ("/tmp/Модуль.bsl", "/tmp/Модуль.bsl"),
        ("Каталог/Модуль.bsl", "Каталог/Модуль.bsl"),
    ] {
        assert_eq!(fs::display_path(path), expected);
    }
}

#[test]
fn pipeline_setting_roundtrips_and_saved_settings_require_the_window() {
    for pipeline in [1, 8, 32] {
        let mut settings = Settings::default();
        settings.lsp.pipeline = pipeline;
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(json["lsp"]["pipeline"], pipeline);
        assert_eq!(serde_json::from_value::<Settings>(json).unwrap(), settings);
    }
    let mut old = serde_json::to_value(Settings::default()).unwrap();
    old["lsp"].as_object_mut().unwrap().remove("pipeline");
    assert!(
        serde_json::from_value::<Settings>(old)
            .unwrap_err()
            .to_string()
            .contains("pipeline")
    );
}

#[test]
fn subsystem_types_roundtrip_and_old_snapshots_are_rejected() {
    let mut data = snapshot();
    data.subsystems = vec![Subsystem {
        project: "Проект".into(),
        path: "Корень/Лист".into(),
        name: "Лист".into(),
        parent: Some("Корень".into()),
        belonging: Belonging::Own,
        content: vec!["CommonModule.Свой".into()],
        in_command_interface: true,
        ..Default::default()
    }];
    let value = serde_json::to_value(&data).unwrap();
    assert_eq!(value["subsystems"][0]["path"], "Корень/Лист");
    assert_eq!(serde_json::from_value::<Snapshot>(value.clone()).unwrap(), data);
    for field in ["subsystems", "object_belongings"] {
        let mut old = value.clone();
        old.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<Snapshot>(old)
                .unwrap_err()
                .to_string()
                .contains(field)
        );
    }
    for (placement, text) in [
        (Placement::Placed, "placed"),
        (Placement::ContainerOnly, "container_only"),
        (Placement::AdoptedOnly, "adopted_only"),
        (Placement::None, "none"),
    ] {
        assert_eq!(serde_json::to_value(&placement).unwrap(), text);
        assert_eq!(
            serde_json::from_value::<Placement>(serde_json::json!(text)).unwrap(),
            placement
        );
    }
    assert_eq!(
        serde_json::to_value(ComponentKey::new("Проект", "Корень/Лист")).unwrap(),
        "Проект:Корень/Лист"
    );
}

#[test]
fn subsystem_normalization_preserves_case_and_canonicalizes_nested_data() {
    let mut data = snapshot();
    data.object_belongings
        .insert("Проект:Document.И\u{306}".into(), Belonging::Adopted);
    data.subsystems = vec![
        Subsystem {
            project: "Проект".into(),
            path: "Я".into(),
            name: "Я".into(),
            parent: None,
            belonging: Belonging::Adopted,
            content: vec![],
            in_command_interface: false,
            ..Default::default()
        },
        Subsystem {
            project: "Проект".into(),
            path: "И\u{306}/Лист".into(),
            name: "Лист".into(),
            parent: Some("И\u{306}".into()),
            belonging: Belonging::Own,
            content: vec![
                "Document.Я".into(),
                "CommonModule.И\u{306}".into(),
                "CommonModule.Й".into(),
            ],
            in_command_interface: true,
            ..Default::default()
        },
    ];
    data.normalize();
    assert_eq!(
        data.object_belongings,
        std::collections::BTreeMap::from([("Проект:Document.Й".into(), Belonging::Adopted)])
    );
    assert_eq!(data.subsystems[0].path, "Й/Лист");
    assert_eq!(data.subsystems[0].parent.as_deref(), Some("Й"));
    assert_eq!(data.subsystems[0].content, ["CommonModule.Й", "Document.Я"]);
    assert_eq!(data.subsystems[1].path, "Я");
    let once = data.clone();
    data.normalize();
    assert_eq!(data, once);
}

#[test]
fn method_facts_are_required_in_cache_and_keep_positional_lists() {
    let mut module = module("Факты");
    module.data_objects = vec![
        "Document.Я".into(),
        "Catalog.А".into(),
        "Document.Я".into(),
        "Catalog.а".into(),
        "Document.я".into(),
    ];
    let m = &mut module.methods[0];
    m.parameters = vec![
        Param {
            name: "Я".into(),
            by_value: true,
            default: Some("-\n1".into()),
        },
        Param {
            name: "А".into(),
            by_value: false,
            default: None,
        },
    ];
    m.regions = vec!["Public".into(), "Внутренняя".into()];
    m.loops = vec![
        Span {
            start_line: 3,
            start_col: 8,
            end_line: 3,
            end_col: 20,
        },
        Span {
            start_line: 2,
            start_col: 0,
            end_line: 4,
            end_col: 10,
        },
    ];
    let original = serde_json::to_value(&module).unwrap();
    let decoded: Module = serde_json::from_value(original.clone()).unwrap();
    assert_eq!(decoded, module);
    for field in [
        "parameters",
        "header_end_line",
        "compilation_branches",
        "regions",
        "visibility",
        "context",
        "calls_proceed",
        "complexity",
        "loops",
    ] {
        let mut old = original.clone();
        old["methods"][0].as_object_mut().unwrap().remove(field);
        assert_eq!(
            serde_json::from_value::<Module>(old).unwrap_err().to_string(),
            format!("missing field `{field}`")
        );
    }
    let mut old = original;
    old.as_object_mut().unwrap().remove("data_objects");
    assert_eq!(
        serde_json::from_value::<Module>(old).unwrap_err().to_string(),
        "missing field `data_objects`"
    );
    let mut data = snapshot();
    data.modules = vec![module];
    data.normalize();
    let m = &data.modules[0].methods[0];
    assert_eq!(
        m.parameters.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["Я", "А"]
    );
    assert_eq!(m.regions, ["Public", "Внутренняя"]);
    assert_eq!(m.loops.iter().map(|s| s.start_line).collect::<Vec<_>>(), [2, 3]);
    assert_eq!(data.modules[0].data_objects, ["Catalog.А", "Document.Я"]);
}

#[test]
fn method_fact_enums_use_contract_json_spellings() {
    for (value, expected) in [
        (Visibility::Public, "public"),
        (Visibility::Internal, "internal"),
        (Visibility::Private, "private"),
        (Visibility::Other, "other"),
        (Visibility::None, "none"),
    ] {
        assert_eq!(serde_json::to_value(&value).unwrap(), json!(expected));
        assert_eq!(
            serde_json::from_value::<Visibility>(json!(expected)).unwrap(),
            value
        );
    }
    for (value, expected) in [
        (MethodContext::Server, "server"),
        (MethodContext::ServerNoContext, "server_no_context"),
        (MethodContext::Client, "client"),
        (MethodContext::ClientAtServer, "client_at_server"),
        (
            MethodContext::ClientAtServerNoContext,
            "client_at_server_no_context",
        ),
        (MethodContext::Unspecified, "unspecified"),
    ] {
        assert_eq!(serde_json::to_value(&value).unwrap(), json!(expected));
        assert_eq!(
            serde_json::from_value::<MethodContext>(json!(expected)).unwrap(),
            value
        );
    }
}

#[test]
fn labels_translate_every_kind_and_part_without_changing_names() {
    let labels = label::LabelContext::new(&snapshot(), None);
    for (technical, expected) in [
        ("CommonModule.Имя", "Имя"),
        ("Document.Имя", "Document.Имя"),
        ("Catalog.Имя", "Catalog.Имя"),
        ("DataProcessor.Имя", "DataProcessor.Имя"),
        ("Report.Имя", "Report.Имя"),
        ("InformationRegister.Имя", "InformationRegister.Имя"),
        ("AccumulationRegister.Имя", "AccumulationRegister.Имя"),
        ("AccountingRegister.Имя", "AccountingRegister.Имя"),
        ("CalculationRegister.Имя", "CalculationRegister.Имя"),
        ("ChartOfCharacteristicTypes.Имя", "ChartOfCharacteristicTypes.Имя"),
        ("ChartOfAccounts.Имя", "ChartOfAccounts.Имя"),
        ("ChartOfCalculationTypes.Имя", "ChartOfCalculationTypes.Имя"),
        ("ExchangePlan.Имя", "ExchangePlan.Имя"),
        ("BusinessProcess.Имя", "BusinessProcess.Имя"),
        ("Task.Имя", "Task.Имя"),
        ("Enum.Имя", "Enum.Имя"),
        ("DocumentJournal.Имя", "DocumentJournal.Имя"),
        ("Constant.Имя", "Constant.Имя"),
        ("Sequence.Имя", "Sequence.Имя"),
        ("SettingsStorage.Имя", "SettingsStorage.Имя"),
        ("CommonForm.Форма", "CommonForm.Форма"),
        ("CommonCommand.Команда", "CommonCommand.Команда"),
        ("Unknown.Имя", "Unknown.Имя"),
        ("DataProcessor.Лот/Form.Форма", "DataProcessor.Лот/Form.Форма"),
        ("Document.Заказ/Command.Открыть", "Document.Заказ/Command.Открыть"),
        ("Document.Заказ/ManagerModule", "Document.Заказ/Manager"),
        ("Document.Заказ/ObjectModule", "Document.Заказ/Object"),
        (
            "InformationRegister.Регистр/RecordSetModule",
            "InformationRegister.Регистр/RecordSet",
        ),
        ("Enum.Вид/ValueManagerModule", "Enum.Вид/ValueManager"),
        ("Configuration/SessionModule", "Configuration/Session"),
        (
            "Configuration/ManagedApplicationModule",
            "Configuration/ManagedApplication",
        ),
        (
            "Configuration/OrdinaryApplicationModule",
            "Configuration/OrdinaryApplication",
        ),
        (
            "Configuration/ExternalConnectionModule",
            "Configuration/ExternalConnection",
        ),
    ] {
        assert_eq!(
            labels.module(&ModuleKey::new("Проект", technical, None)),
            expected
        );
    }
    assert_eq!(
        labels.method(
            &ModuleKey::new("Проект", "Document.Заказ", Some("ManagerModule")),
            "Заполнить"
        ),
        "Document.Заказ/Manager.Заполнить"
    );
    assert_eq!(labels.object("Проект:Document.Заказ"), "Document.Заказ");
    assert_eq!(
        labels.module(&ModuleKey::new("Проект", "Report.И\u{306}мя", None)),
        "Report.Ймя"
    );
}

#[test]
fn labels_handle_projects_case_and_collisions_in_either_revision() {
    let mut head = snapshot();
    head.modules = vec![module("Ймя")];
    head.modules[0].key = ModuleKey::new("Проект", "Document.Ймя", Some("ManagerModule"));
    let key = ModuleKey::new("Проект", "document.и\u{306}мя", Some("managermodule"));
    assert_eq!(
        label::LabelContext::new(&head, None).module(&key),
        "Document.Ймя/Manager"
    );
    let mut base = head.clone();
    base.modules[0].key = ModuleKey::new("Тесты", "document.йМЯ", Some("MANAGERMODULE"));
    for (head, base) in [(&head, &base), (&base, &head)] {
        let context = label::LabelContext::new(head, Some(base));
        assert_eq!(context.module(&key), "Проект: Document.Ймя/Manager");
        assert_eq!(context.object("Проект:Document.Ймя"), "Проект: Document.Ймя");
    }
    base.modules[0].key = ModuleKey::new("Тесты", "Document.Ймя", Some("ObjectModule"));
    assert_eq!(
        label::LabelContext::new(&head, Some(&base)).module(&key),
        "Document.Ймя/Manager"
    );
    base.modules[0].key = ModuleKey::new("Проект", "Document.ЙМЯ", Some("ObjectModule"));
    assert_eq!(
        label::LabelContext::new(&head, Some(&base)).object("Проект:document.ймя"),
        "Document.Ймя"
    );
    head.projects.push(Project {
        name: "проект".into(),
        ..head.projects[0].clone()
    });
    assert_eq!(
        label::LabelContext::new(&head, None).module(&key),
        "Проект: Document.Ймя/Manager"
    );
}

#[test]
fn cached_extraction_without_unqualified_global_calls_is_a_miss() {
    let own = OwnExtraction::default();
    let mut json = serde_json::to_value(&own).unwrap();
    assert_eq!(
        serde_json::from_value::<OwnExtraction>(json.clone()).unwrap(),
        own
    );
    json.as_object_mut().unwrap().remove("unqualified_calls");
    assert!(
        serde_json::from_value::<OwnExtraction>(json)
            .unwrap_err()
            .to_string()
            .contains("missing field `unqualified_calls`")
    );
}

#[test]
fn subsystem_uuid_and_rename_list_are_required_without_defaults() {
    let value = serde_json::to_value(Subsystem::default()).unwrap();
    let mut incomplete = value.clone();
    incomplete.as_object_mut().unwrap().remove("uuid");
    assert!(
        serde_json::from_value::<Subsystem>(incomplete)
            .unwrap_err()
            .to_string()
            .contains("uuid")
    );
    assert_eq!(serde_json::from_value::<Subsystem>(value).unwrap().uuid, "");
    let mut diff = serde_json::to_value(DiffResult::default()).unwrap();
    diff.as_object_mut().unwrap().remove("subsystems_renamed");
    assert!(
        serde_json::from_value::<DiffResult>(diff)
            .unwrap_err()
            .to_string()
            .contains("subsystems_renamed")
    );
}

#[test]
fn component_labels_use_head_spelling_and_project_ambiguity() {
    let subsystem = |project: &str, path: &str| Subsystem {
        project: project.into(),
        path: path.into(),
        ..Default::default()
    };
    let mut head = Snapshot {
        subsystems: vec![subsystem("Рабочий", "Й/Лист")],
        ..Default::default()
    };
    let base = Snapshot {
        subsystems: vec![subsystem("Рабочий", "й/лист")],
        ..Default::default()
    };
    assert_eq!(
        label::LabelContext::new(&head, Some(&base))
            .component(&ComponentKey::new("Рабочий", "и\u{306}/лист")),
        "Й/Лист"
    );
    head.subsystems.push(subsystem("Тесты", "Й/Лист"));
    assert_eq!(
        label::LabelContext::new(&head, Some(&base)).component(&ComponentKey::new("Рабочий", "Й/Лист")),
        "Рабочий: Й/Лист"
    );
    head.subsystems.pop();
    head.projects = ["Первый", "Второй"]
        .iter()
        .map(|name| Project {
            name: (*name).into(),
            ..Default::default()
        })
        .collect();
    assert_eq!(
        label::LabelContext::new(&head, None).component(&ComponentKey::new("Рабочий", "Й/Лист")),
        "Рабочий: Й/Лист"
    );
}

#[test]
fn diff_rename_list_is_required_and_normalized_without_deduplication() {
    let pair = |line| MethodChange {
        base_module: ModuleKey("Рабочий:CommonModule.А".into()),
        base_method: "Было".into(),
        base_line: line,
        module: ModuleKey("Рабочий:CommonModule.А".into()),
        method: "Стало".into(),
        line,
    };
    let mut diff = DiffResult {
        methods_renamed: vec![pair(7), pair(2), pair(2)],
        ..Default::default()
    };
    diff.normalize();
    assert_eq!(diff.methods_renamed, vec![pair(2), pair(2), pair(7)]);
    let mut value = serde_json::to_value(&diff).unwrap();
    assert_eq!(serde_json::from_value::<DiffResult>(value.clone()).unwrap(), diff);
    value.as_object_mut().unwrap().remove("methods_renamed");
    assert_eq!(
        serde_json::from_value::<DiffResult>(value)
            .unwrap_err()
            .to_string(),
        "missing field `methods_renamed`"
    );
}

#[test]
fn region_topic_counts_survive_all_metric_normalization_paths() {
    let key = ModuleKey::new("Рабочий", "CommonModule.Сервис", None);
    let before = ModuleMetrics {
        module: key.clone(),
        region_topics: 4,
        ..Default::default()
    };
    let after = ModuleMetrics {
        module: key.clone(),
        region_topics: 2,
        ..Default::default()
    };
    let mut report = Report {
        head_metrics: GraphMetrics {
            modules: vec![after.clone()],
            ..Default::default()
        },
        base_metrics: Some(GraphMetrics {
            modules: vec![before.clone()],
            ..Default::default()
        }),
        diff: Some(DiffResult {
            metric_deltas: vec![MetricDelta {
                relation: DeltaRelation::Changed,
                base_module: Some(key.clone()),
                head_module: Some(key),
                base: Some(before),
                head: Some(after),
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    report.normalize();
    let value = serde_json::to_value(report).unwrap();
    assert_eq!(
        [
            value["head_metrics"]["modules"][0]["region_topics"].clone(),
            value["base_metrics"]["modules"][0]["region_topics"].clone(),
            value["diff"]["metric_deltas"][0]["base"]["region_topics"].clone(),
            value["diff"]["metric_deltas"][0]["head"]["region_topics"].clone(),
        ],
        [
            serde_json::json!(2),
            serde_json::json!(4),
            serde_json::json!(4),
            serde_json::json!(2)
        ]
    );
}
