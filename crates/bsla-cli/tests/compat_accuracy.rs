#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Check compatibility through BSL parsing, comparison, rules and comment rendering.
use bsla_core::*;
use std::path::Path;

fn module(name: &str, source: &str) -> Module {
    let parsed = bsla_bsl::parse_module(source, &bsla_bsl::lex(source));
    assert_eq!(parsed.errors, vec![]);
    Module {
        key: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
        project: "Рабочий".into(),
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        path: format!("Рабочий/{name}.bsl"),
        kind: ModuleKind::CommonModule,
        methods: parsed.methods.into_iter().map(|m| m.method).collect(),
        ..Default::default()
    }
}
fn compare(base: Snapshot, head: Snapshot, calls: &[UnboundCall]) -> Report {
    let settings = Settings::default();
    let graph = GraphMetrics::default();
    let diff = bsla_diff::diff(&base, &graph, &head, &graph, calls);
    let evaluation = bsla_rules::evaluate(&bsla_rules::RuleInput {
        head: &head,
        head_metrics: &graph,
        base: Some((&base, &graph)),
        diff: Some(&diff),
        settings: &settings,
        history: None,
        history_changed_modules: None,
    });
    Report {
        mode: ReportMode::Diff,
        head,
        base: Some(base),
        diff: Some(diff),
        findings: evaluation.findings,
        checks: evaluation.checks,
        ..Default::default()
    }
}
fn snapshots(base: Module, head: Module) -> Report {
    compare(
        Snapshot {
            modules: vec![base],
            ..Default::default()
        },
        Snapshot {
            modules: vec![head],
            ..Default::default()
        },
        &[],
    )
}
fn load(root: &Path) -> (Snapshot, Vec<UnboundCall>) {
    let settings = Settings::default();
    let model = bsla_model::load(root, &settings);
    assert_eq!(model.unparsed, vec![]);
    let mut own = bsla_bsl::extract(root, &model, &settings);
    assert_eq!(own.unparsed, vec![]);
    own.unbound_calls.extend(own.unqualified_calls);
    (
        Snapshot {
            modules: own.modules,
            edges: own.edges,
            ..Default::default()
        },
        own.unbound_calls,
    )
}
fn render(report: &Report) -> String {
    bsla_report::render_comment(
        report,
        &bsla_report::CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    )
}
fn pair(single: &str) -> String {
    format!("#Если Сервер Тогда\n{single}#Иначе\n{single}#КонецЕсли\n")
}
#[test]
fn collapsed_and_expanded_conditional_exports_are_not_removed_or_added() {
    let single = "Процедура Обновить() Экспорт\nКонецПроцедуры\n";
    let public = |source: &str| {
        module(
            "Сервис",
            &format!("#Область ПрограммныйИнтерфейс\n{source}#КонецОбласти\n"),
        )
    };
    for (old, new) in [(pair(single), single.into()), (single.into(), pair(single))] {
        let report = snapshots(public(&old), public(&new));
        assert_eq!(report.diff.unwrap().exports_changed, vec![]);
        assert_eq!(report.findings, vec![]);
    }
    let changed = single.replace("Обновить()", "Обновить(Добавленный)");
    for (old, new) in [(pair(single), changed.clone()), (single.into(), pair(&changed))] {
        let report = snapshots(public(&old), public(&new));
        let changes = &report.diff.as_ref().unwrap().exports_changed;
        assert_eq!(changes.len(), 2);
        assert!(
            changes
                .iter()
                .all(|c| c.change == ExportChangeKind::SignatureChanged
                    && c.compatibility == Compatibility::Incompatible)
        );
        assert_eq!(
            report.findings.iter().filter(|f| f.rule == "api-break").count(),
            1
        );
    }
}
#[test]
fn unpaired_export_branch_is_compared_with_the_remaining_export_not_the_first_branch() {
    let private = "Процедура Обновить()\nКонецПроцедуры\n";
    let export = "Процедура Обновить() Экспорт\nКонецПроцедуры\n";
    let public = |source: &str| {
        module(
            "Сервис",
            &format!("#Область ПрограммныйИнтерфейс\n{source}#КонецОбласти\n"),
        )
    };
    // Three branches collapse into two. The first remains private and the second exported. The third
    // exported base branch has no positional match.
    let base = public(&format!(
        "#Если Сервер Тогда\n{private}#ИначеЕсли Клиент Тогда\n{export}#Иначе\n{export}#КонецЕсли\n"
    ));
    let head = public(&format!(
        "#Если Сервер Тогда\n{private}#Иначе\n{export}#КонецЕсли\n"
    ));
    // Compare the unmatched base declaration with the remaining exported head declaration of the same
    // name. Matching signatures produce no entry. ExportRemoved requires that no export of that name
    // remains.
    let report = snapshots(base, head);
    assert_eq!(report.diff.unwrap().exports_changed, vec![]);
    assert_eq!(report.findings, vec![]);
}
#[test]
fn renamed_module_breaks_its_public_interface_without_callers() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-api-module-renamed");
    let (base, _) = load(&root.join("base"));
    let (head, calls) = load(&root.join("head"));
    let report = compare(base, head, &calls);
    let changes = &report.diff.as_ref().unwrap().exports_changed;
    assert_eq!(changes.len(), 1);
    assert_eq!(
        (&changes[0].method, &changes[0].change, &changes[0].compatibility),
        (
            &"Рассчитать".to_string(),
            &ExportChangeKind::Moved,
            &Compatibility::Incompatible
        )
    );
    let finding = report.findings.iter().find(|f| f.rule == "api-break").unwrap();
    assert_eq!(
        finding.message,
        "Breaking public interface change: module renamed from `СтарыйСервис` to `НовыйСервис`. Public methods: 1. Old qualified names are no longer available. Customer extensions in other repositories may call them."
    );
}
#[test]
fn test_only_signature_callers_count_on_both_sides() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-api-compat");
    let (base, _) = load(&root.join("base"));
    let (mut head, calls) = load(&root.join("head"));
    let target = head.modules.iter_mut().find(|m| m.name == "ТолькоТесты").unwrap();
    target.methods[0].export = true;
    target.methods[0].parameters.push(Param {
        name: "Добавленный".into(),
        ..Default::default()
    });
    target.methods[0].signature_hash = "changed".into();
    let report = compare(base, head, &calls);
    let change = report
        .diff
        .as_ref()
        .unwrap()
        .exports_changed
        .iter()
        .find(|c| c.module.owner() == "CommonModule.ТолькоТесты")
        .unwrap();
    assert_eq!((change.callers_base.len(), change.callers_head.len()), (1, 1));
    let api = report
        .findings
        .iter()
        .find(|f| f.rule == "api-break" && f.module.as_ref() == Some(&change.module))
        .unwrap();
    assert!(
        api.message
            .contains("call sites in base: 1, in tests: 1, in head: 1, in tests: 1"),
        "{}",
        api.message
    );
    assert_eq!(
        report
            .findings
            .iter()
            .filter(|f| f.rule == "api-break" && f.module.as_ref() == Some(&change.module))
            .count(),
        1
    );
}
#[test]
fn hook_target_keeps_source_spelling_and_case_change_is_not_new() {
    let source = "&Вместо(\"ТиповойМетод\")\nПроцедура Перехват()\nКонецПроцедуры\n";
    let target = module("Сервис", source);
    let report = snapshots(module("Сервис", ""), target.clone());
    assert_eq!(
        report.diff.as_ref().unwrap().hooks_changed[0]
            .head
            .target
            .as_deref(),
        Some("ТиповойМетод")
    );
    assert!(render(&report).contains("`Сервис.ТиповойМетод`"));
    let report = snapshots(
        target,
        module("Сервис", &source.replace("ТиповойМетод", "ТИПОВОЙМЕТОД")),
    );
    assert_eq!(report.diff.unwrap().hooks_changed, vec![]);
    assert_eq!(report.findings, vec![]);
}
#[test]
fn removed_export_text_names_export_not_deleted_method() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-api-compat");
    let (base, _) = load(&root.join("base"));
    let (head, calls) = load(&root.join("head"));
    let report = compare(base, head, &calls);
    let finding = report
        .findings
        .iter()
        .find(|f| {
            f.rule == "removed-call"
                && f.module
                    .as_ref()
                    .is_some_and(|m| m.owner() == "CommonModule.Доступность")
        })
        .unwrap();
    assert_eq!(
        finding.message,
        "This MR stops exporting `Доступность.Закрыт`, but other modules still call it:"
    );
    assert_eq!(
        finding.advice.as_deref(),
        Some("restore Export or fix these calls.")
    );
}
#[test]
fn api_method_overflow_is_a_separate_sentence() {
    let old = format!(
        "#Область ПрограммныйИнтерфейс\n{}#КонецОбласти\n",
        (0..7)
            .map(|n| format!("Процедура Метод{n}() Экспорт\nКонецПроцедуры\n"))
            .collect::<String>()
    );
    let report = snapshots(module("Сервис", &old), module("Сервис", ""));
    let finding = report.findings.iter().find(|f| f.rule == "api-break").unwrap();
    assert!(
        finding
            .message
            .contains("`Метод0`, `Метод1`, `Метод2` and 4 more"),
        "{}",
        finding.message
    );
}
#[test]
fn informational_export_sites_have_one_shared_limit_and_preserve_multiplicity() {
    let target = module("Сервис", "Процедура Метод() Экспорт\nКонецПроцедуры\n");
    let caller = module("Клиент", "");
    let sites: Vec<_> = (0..11)
        .map(|n| Edge {
            from_module: Some(caller.key.clone()),
            to: Target::Internal {
                module: target.key.clone(),
                method: "Метод".into(),
            },
            file: caller.path.clone(),
            line: n / 2 + 1,
            col: n % 2,
            method_line: n / 2 + 1,
            method_col: n % 2,
            kind: EdgeKind::Call,
            form: CallForm::CommonModule,
            source: EdgeSource::Own,
            from_method: None,
            from_object: None,
            method_end_col: n % 2 + 1,
        })
        .collect();
    let base = Snapshot {
        modules: vec![target.clone(), caller.clone()],
        edges: sites.clone(),
        ..Default::default()
    };
    let mut head = base.clone();
    head.modules[0].methods[0].body_hash = "changed body".into();
    for site in &mut head.edges {
        site.line += 20;
        site.method_line += 20;
    }
    let report = compare(base, head, &[]);
    let finding = report
        .findings
        .iter()
        .find(|f| f.rule == "export-changed")
        .unwrap();
    let json = serde_json::to_value(finding).unwrap();
    let expected: Vec<_> = (0..11)
        .map(|n| serde_json::json!({"file": caller.path, "line": n / 2 + 21}))
        .collect();
    assert_eq!(json["sites"], serde_json::json!(expected));
    assert!(!finding.message.contains("line"), "{}", finding.message);
    let text = render(&report);
    assert_eq!(text.matches("line ").count(), 10, "{text}");
    for line in 21..=25 {
        assert_eq!(
            text.matches(&format!("`Клиент`, line {line}")).count(),
            2,
            "{text}"
        );
    }
    assert!(!text.contains("line 26"), "{text}");
    assert!(text.contains(&finding.message), "{text}");
    assert_eq!(
        text.matches("and 1 more - see the full architecture map").count(),
        1,
        "{text}"
    );
    for level in [Level::Warn, Level::Block] {
        let mut changed = report.clone();
        changed
            .findings
            .iter_mut()
            .find(|f| f.rule == "export-changed")
            .unwrap()
            .level = level;
        let text = render(&changed);
        assert_eq!(text.matches("line ").count(), 10, "{text}");
        assert_eq!(
            text.matches("and 1 more - see the full architecture map").count(),
            1,
            "{text}"
        );
    }
    let mut other = report.clone();
    other
        .findings
        .iter_mut()
        .find(|f| f.rule == "export-changed")
        .unwrap()
        .rule = "hotspot".into();
    let text = render(&other);
    assert_eq!(text.matches("line ").count(), 0, "{text}");
    assert!(text.contains(&finding.message), "{text}");
}
#[test]
fn deleted_and_renamed_globals_keep_unqualified_calls_but_not_deleted_sites() {
    for fixture in ["diff-api-global-removed", "diff-api-global-renamed"] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(fixture);
        let (base, _) = load(&root.join("base"));
        let (head, calls) = load(&root.join("head"));
        assert_eq!(
            calls
                .iter()
                .map(|c| (c.method.as_str(), c.line))
                .collect::<Vec<_>>(),
            vec![("Пересчитать", 2)]
        );
        let report = compare(base.clone(), head.clone(), &calls);
        let removed = &report.diff.as_ref().unwrap().removed_calls;
        assert_eq!(
            removed
                .iter()
                .map(|c| (&c.kind, c.method.as_str(), c.line))
                .collect::<Vec<_>>(),
            vec![(&RemovedKind::Method, "Пересчитать", 2)]
        );
        assert_eq!(
            report
                .findings
                .iter()
                .filter(|f| f.rule == "removed-call" && f.level == Level::Block)
                .count(),
            1
        );
        assert_eq!(compare(base, head, &[]).diff.unwrap().removed_calls, vec![]);
    }
}
#[test]
fn compact_unqualified_cache_rejects_old_even_empty_arrays_and_round_trips() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-api-global/head");
    let settings = Settings::default();
    let mut own = bsla_bsl::extract(&root, &bsla_model::load(&root, &settings), &settings);
    own.normalize();
    let value = serde_json::to_value(&own).unwrap();
    assert!(value["unqualified_calls"].is_object(), "{value}");
    let restored: OwnExtraction = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(restored, own);
    for old in [
        serde_json::json!([]),
        serde_json::json!([{"from_module": "Рабочий:CommonModule.Клиент", "from_method": "Запуск", "receiver": "", "method": "Пересчитать", "file": "Рабочий/Клиент.bsl", "line": 2, "col": 4, "missing_method": true}]),
    ] {
        let mut legacy = value.clone();
        legacy["unqualified_calls"] = old;
        assert!(serde_json::from_value::<OwnExtraction>(legacy).is_err());
    }
    let cache_dir = tempfile::tempdir().unwrap();
    let key = bsla_cli::cache::CacheKey::new(&"a".repeat(40), "0.2.0-cli-r5", "rc.10", &settings).unwrap();
    let pair = bsla_cli::cache::CachedRevision {
        own,
        lsp: LspIndex {
            server_version: "rc.10".into(),
            references: Default::default(),
            symbols: Default::default(),
        },
    };
    let cache = bsla_cli::cache::Cache::new(Some(cache_dir.path()));
    cache.store(&key, false, &pair).unwrap();
    assert_eq!(cache.load(&key, false), Some(pair));
}
#[test]
fn unchanged_hook_moved_or_module_renamed_keeps_its_existing_violation() {
    let source = "&Вместо(\"Типовой\")\nПроцедура Перехват()\n    Значение = 1;\n    Сообщить(Значение);\nКонецПроцедуры\n";
    for source in [
        source.to_string(),
        source.replace("Значение = 1;", "ПродолжитьВызов();"),
        source.replace("&Вместо(", "&ИзменениеИКонтроль("),
    ] {
        let old = module("Сервис", &source);
        let moved = module("ДругойСервис", &source);
        let renamed_base = Module {
            uuid: Some("same uuid".into()),
            ..old.clone()
        };
        let renamed_head = Module {
            uuid: renamed_base.uuid.clone(),
            ..moved.clone()
        };
        for (base, head) in [(old, moved), (renamed_base, renamed_head)] {
            let report = snapshots(base, head);
            assert_eq!(report.diff.as_ref().unwrap().hooks_changed, vec![]);
            assert_eq!(report.findings, vec![]);
        }
    }
}
#[test]
fn unqualified_candidates_include_unknown_and_bound_globals_but_not_own_or_shadowed_calls() {
    let directory = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-api-global/base");
    let settings = Settings::default();
    let model = bsla_model::load(&root, &settings);
    for object in &model.objects {
        for file in &object.module_files {
            let path = directory.path().join(&file.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let source = if object.name == "Клиент" {
                "Процедура Запуск()\n    Пересчитать(); СовсемНеизвестный();\n    Перем Локальный;\n    Локальный();\n    Свой();\nКонецПроцедуры\nПроцедура Свой()\nКонецПроцедуры\n".into()
            } else {
                bsla_core::fs::read_text(root.join(&file.path)).unwrap()
            };
            bsla_core::fs::write_text(&path, &source).unwrap();
        }
    }
    let own = bsla_bsl::extract(directory.path(), &model, &settings);
    assert_eq!(own.unparsed, vec![]);
    assert_eq!(
        own.unqualified_calls
            .iter()
            .map(|c| (c.method.as_str(), c.line))
            .collect::<Vec<_>>(),
        vec![("Пересчитать", 2), ("СовсемНеизвестный", 2)]
    );
    assert_eq!(
        own.edges
            .iter()
            .filter(|e| e.form == CallForm::GlobalUnqualified)
            .count(),
        1
    );
}
#[test]
fn public_reordered_or_shifted_parameters_break_without_repository_callers() {
    let source = |parameters: &str| {
        format!(
            "#Область ПрограммныйИнтерфейс\nФункция Остаток({parameters}) Экспорт\n    Возврат Неопределено;\nКонецФункции\n#КонецОбласти\n"
        )
    };
    for (old, new) in [
        (
            "Склад, Номенклатура, Дата",
            "Номенклатура, Склад, Характеристика = Неопределено",
        ),
        ("Парам1, Парам2", "Парам2, Добавленный = Неопределено"),
    ] {
        let report = snapshots(
            module("Интерфейс", &source(old)),
            module("Интерфейс", &source(new)),
        );
        let changes = &report.diff.as_ref().unwrap().exports_changed;
        assert_eq!(changes.len(), 1);
        assert_eq!(
            (&changes[0].change, &changes[0].compatibility, changes[0].public),
            (
                &ExportChangeKind::SignatureChanged,
                &Compatibility::Incompatible,
                true
            )
        );
        assert_eq!(
            (&changes[0].callers_base, &changes[0].callers_head),
            (&vec![], &vec![])
        );
        assert_eq!(
            report
                .findings
                .iter()
                .map(|f| (f.rule.as_str(), &f.level))
                .collect::<Vec<_>>(),
            vec![("api-break", &Level::Warn)]
        );
        assert!(
            report.findings[0]
                .message
                .contains("Customer extensions in other repositories may call it")
        );
    }
}
