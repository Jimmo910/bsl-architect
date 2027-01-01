#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Check compatibility using the BSL parser.
use bsla_core::*;
use std::path::Path;

const PUBLIC: &str = "#Область ПрограммныйИнтерфейс\nПроцедура Пересчитать() Экспорт\n    Сообщить(1);\nКонецПроцедуры\n#КонецОбласти\n";
const CALLER: &str = "Процедура Запуск()\n    Пересчитать();\nКонецПроцедуры\n";

fn extract(entries: &[(&str, &str, bool, &str)]) -> (Snapshot, Vec<UnboundCall>) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-api-global/base");
    let settings = Settings::default();
    let mut model = bsla_model::load(&fixture, &settings);
    assert_eq!(model.unparsed, vec![]);
    let template = model
        .objects
        .iter()
        .find(|o| o.name == "Глобальный")
        .unwrap()
        .clone();
    let project = model.projects[0].clone();
    model.objects.clear();
    model.projects = ["Рабочий", "Тесты"]
        .into_iter()
        .map(|name| {
            let mut project = project.clone();
            project.name = name.into();
            project.role = if name == "Тесты" {
                ProjectRole::Test
            } else {
                ProjectRole::Production
            };
            project
        })
        .collect();
    let directory = tempfile::tempdir().unwrap();
    for (index, &(project, name, global, source)) in entries.iter().enumerate() {
        let mut object = template.clone();
        object.project = project.into();
        object.name = name.into();
        object.uuid = format!("{project}-{name}");
        object.common.as_mut().unwrap().global = global;
        let file = &mut object.module_files[0];
        file.key = ModuleKey::new(project, &format!("CommonModule.{name}"), None);
        // Linux limits filenames to 255 bytes. Use a short filename while retaining the long module key
        // and name for text limit tests.
        file.path = if name.len() > 200 {
            format!("{project}/long-{index}.bsl")
        } else {
            format!("{project}/{name}.bsl")
        };
        bsla_core::fs::write_text(directory.path().join(&file.path), source).unwrap();
        model.objects.push(object);
    }
    let mut own = bsla_bsl::extract(directory.path(), &model, &settings);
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

fn conditional(parameters: &[&str], exports: &[bool]) -> String {
    let mut result = "#Область ПрограммныйИнтерфейс\n".to_string();
    for (index, (parameters, export)) in parameters.iter().zip(exports).enumerate() {
        result.push_str(if index == 0 {
            "#Если Сервер Тогда\n"
        } else if index + 1 < exports.len() {
            "#ИначеЕсли Клиент Тогда\n"
        } else {
            "#Иначе\n"
        });
        result.push_str(&format!(
            "Процедура П({parameters}){}\nКонецПроцедуры\n",
            if *export { " Экспорт" } else { "" }
        ));
    }
    result.push_str("#КонецЕсли\n#КонецОбласти\n");
    result
}

#[test]
fn moved_global_target_keeps_resolved_call_and_public_break() {
    let (base, _) = extract(&[
        ("Рабочий", "Старый", true, PUBLIC),
        ("Рабочий", "Новый", true, ""),
        ("Рабочий", "Клиент", false, CALLER),
    ]);
    let (head, calls) = extract(&[
        ("Рабочий", "Старый", true, ""),
        ("Рабочий", "Новый", true, PUBLIC),
        ("Рабочий", "Клиент", false, CALLER),
    ]);
    assert_eq!(
        head.edges
            .iter()
            .filter(|e| e.form == CallForm::GlobalUnqualified)
            .map(|e| &e.to)
            .collect::<Vec<_>>(),
        vec![&Target::Internal {
            module: ModuleKey::new("Рабочий", "CommonModule.Новый", None),
            method: "Пересчитать".into()
        }]
    );
    let report = compare(base, head, &calls);
    assert_eq!(report.diff.as_ref().unwrap().methods_moved.len(), 1);
    assert_eq!(report.diff.as_ref().unwrap().removed_calls, vec![]);
    assert_eq!(
        report
            .findings
            .iter()
            .map(|f| f.rule.as_str())
            .collect::<Vec<_>>(),
        vec!["api-break"]
    );
}

#[test]
fn resolved_call_on_same_line_does_not_hide_another_broken_global_call() {
    let (base, _) = extract(&[
        ("Рабочий", "Старый", true, PUBLIC),
        ("Рабочий", "Новый", false, ""),
        ("Рабочий", "Клиент", false, CALLER),
    ]);
    let (head, calls) = extract(&[
        ("Рабочий", "Старый", true, ""),
        ("Рабочий", "Новый", false, PUBLIC),
        (
            "Рабочий",
            "Клиент",
            false,
            "Процедура Запуск()\n    Пересчитать(); Новый.Пересчитать();\nКонецПроцедуры\n",
        ),
    ]);
    let report = compare(base, head, &calls);
    let removed = &report.diff.as_ref().unwrap().removed_calls;
    assert_eq!(
        removed
            .iter()
            .map(|c| (c.module.as_str(), c.file.as_str(), c.line))
            .collect::<Vec<_>>(),
        vec![("Старый", "Рабочий/Клиент.bsl", 2)]
    );
}

#[test]
fn moved_global_caller_keeps_broken_call_at_head_address() {
    let (base, _) = extract(&[
        ("Рабочий", "Сервис", true, PUBLIC),
        ("Рабочий", "Клиент", false, CALLER),
        ("Рабочий", "НовыйКлиент", false, ""),
    ]);
    let (head, calls) = extract(&[
        ("Рабочий", "Сервис", true, ""),
        ("Рабочий", "Клиент", false, ""),
        ("Рабочий", "НовыйКлиент", false, &format!("\n\n{CALLER}")),
    ]);
    let report = compare(base, head, &calls);
    assert_eq!(
        report
            .diff
            .as_ref()
            .unwrap()
            .methods_moved
            .iter()
            .map(|m| m.method.as_str())
            .collect::<Vec<_>>(),
        vec!["Запуск"]
    );
    let removed = &report.diff.as_ref().unwrap().removed_calls;
    assert_eq!(
        removed
            .iter()
            .map(|c| (
                c.from_module.0.as_str(),
                c.file.as_str(),
                c.line,
                c.method.as_str()
            ))
            .collect::<Vec<_>>(),
        vec![(
            "Рабочий:CommonModule.НовыйКлиент",
            "Рабочий/НовыйКлиент.bsl",
            4,
            "Пересчитать"
        )]
    );
    let finding = report.findings.iter().find(|f| f.rule == "removed-call").unwrap();
    assert_eq!(
        (&finding.level, &finding.sites),
        (
            &Level::Block,
            &vec![SiteRef {
                file: "Рабочий/НовыйКлиент.bsl".into(),
                line: 4
            }]
        )
    );
}

#[test]
fn unmatched_global_caller_keeps_the_base_module_target() {
    let (base, _) = extract(&[
        ("Рабочий", "Сервис", true, PUBLIC),
        ("Рабочий", "Клиент", false, CALLER),
    ]);
    let renamed = CALLER.replace("Запуск", "НовыйЗапуск");
    let (head, calls) = extract(&[
        ("Рабочий", "Сервис", true, ""),
        ("Рабочий", "Клиент", false, &renamed),
    ]);
    let report = compare(base, head, &calls);
    assert_eq!(
        report
            .diff
            .as_ref()
            .unwrap()
            .removed_calls
            .iter()
            .map(|c| (c.module.as_str(), c.file.as_str(), c.line))
            .collect::<Vec<_>>(),
        vec![("Сервис", "Рабочий/Клиент.bsl", 2)]
    );
}

#[test]
fn collapsed_branch_loses_last_export_at_qualified_site() {
    let old = conditional(&["", ""], &[false, true]);
    let caller = "Процедура Запуск()\n    Сервис.П();\nКонецПроцедуры\n";
    let (base, _) = extract(&[
        ("Рабочий", "Сервис", false, &old),
        ("Рабочий", "Клиент", false, caller),
    ]);
    let (head, calls) = extract(&[
        ("Рабочий", "Сервис", false, "Процедура П()\nКонецПроцедуры\n"),
        ("Рабочий", "Клиент", false, caller),
    ]);
    let report = compare(base, head, &calls);
    let removed = &report.diff.as_ref().unwrap().removed_calls;
    assert_eq!(
        removed
            .iter()
            .map(|c| (&c.kind, c.file.as_str(), c.line))
            .collect::<Vec<_>>(),
        vec![(&RemovedKind::ExportRemoved, "Рабочий/Клиент.bsl", 2)]
    );
    let finding = report.findings.iter().find(|f| f.rule == "removed-call").unwrap();
    assert_eq!(
        finding.module,
        Some(ModuleKey::new("Рабочий", "CommonModule.Сервис", None))
    );
    assert_eq!(finding.level, Level::Block);
    assert!(finding.message.contains("stops exporting"), "{}", finding.message);
}

#[test]
fn paired_second_branch_gaining_export_does_not_change_signature() {
    let old = conditional(&["А", "А, Б"], &[true, false]);
    let new = conditional(&["А", "А, Б"], &[true, true]);
    let (base, _) = extract(&[("Рабочий", "Сервис", false, &old)]);
    let (head, calls) = extract(&[("Рабочий", "Сервис", false, &new)]);
    let report = compare(base, head, &calls);
    assert_eq!(
        report
            .diff
            .as_ref()
            .unwrap()
            .methods_changed
            .iter()
            .map(|m| (m.method.as_str(), m.base_line, m.line))
            .collect::<Vec<_>>(),
        vec![("П", 6, 6)]
    );
    assert_eq!(report.diff.as_ref().unwrap().exports_changed, vec![]);
    assert_eq!(report.findings, vec![]);
}

#[test]
fn conditional_collapse_and_expansion_retain_each_distinct_signature() {
    let two = conditional(&["", "А"], &[true, true]);
    let three = conditional(&["", "А", "А"], &[true, true, true]);
    for (old, new) in [(&two, &three), (&three, &two)] {
        let (base, _) = extract(&[("Рабочий", "Сервис", false, old)]);
        let (head, calls) = extract(&[("Рабочий", "Сервис", false, new)]);
        let report = compare(base, head, &calls);
        assert_eq!(report.diff.as_ref().unwrap().exports_changed, vec![]);
        assert_eq!(report.findings, vec![]);
    }
}

#[test]
fn global_base_target_survives_same_name_test_module() {
    let (base, _) = extract(&[
        ("Рабочий", "Сервис", true, PUBLIC),
        ("Тесты", "Сервис", false, ""),
        ("Тесты", "Клиент", false, CALLER),
    ]);
    let (head, calls) = extract(&[
        ("Рабочий", "Сервис", true, ""),
        ("Тесты", "Сервис", false, ""),
        ("Тесты", "Клиент", false, CALLER),
    ]);
    let report = compare(base, head, &calls);
    let target = ModuleKey::new("Рабочий", "CommonModule.Сервис", None);
    let wrong = ModuleKey::new("Тесты", "CommonModule.Сервис", None);
    let removed = &report.diff.as_ref().unwrap().removed_calls;
    assert_eq!(removed.len(), 1);
    assert_eq!(serde_json::to_value(&removed[0]).unwrap()["module"], "Сервис");
    assert_eq!(
        serde_json::to_value(&removed[0]).unwrap()["target"],
        "Рабочий:CommonModule.Сервис"
    );
    assert_eq!(
        bsla_core::label::removed_call_target(report.base.as_ref().unwrap(), &removed[0]),
        Some(target.clone())
    );
    let changes = &report.diff.as_ref().unwrap().exports_changed;
    assert_eq!(
        changes
            .iter()
            .map(|c| (&c.module, c.callers_base.len(), c.callers_head.len()))
            .collect::<Vec<_>>(),
        vec![(&target, 1, 1)]
    );
    let finding = report.findings.iter().find(|f| f.rule == "removed-call").unwrap();
    assert_eq!(finding.module, Some(target));
    assert_ne!(finding.module, Some(wrong));
    assert_eq!(finding.level, Level::Block);
    assert_eq!(
        finding.message,
        "This MR removes or renames `Рабочий: Сервис.Пересчитать`, but these calls remain:"
    );
}

#[test]
fn qualified_removed_call_preserves_receiver_and_base_target() {
    let caller = "Процедура Запуск()\n    Сервис.Пересчитать();\nКонецПроцедуры\n";
    for (retained, kind) in [(false, "module"), (true, "method")] {
        let (base, _) = extract(&[
            ("Рабочий", "Сервис", false, PUBLIC),
            ("Тесты", "Сервис", false, PUBLIC),
            ("Тесты", "Клиент", false, caller),
        ]);
        let entries = if retained {
            vec![
                ("Рабочий", "Сервис", false, ""),
                ("Тесты", "Сервис", false, ""),
                ("Тесты", "Клиент", false, caller),
            ]
        } else {
            vec![("Тесты", "Клиент", false, caller)]
        };
        let (head, calls) = extract(&entries);
        let report = compare(base, head, &calls);
        let removed = &report.diff.as_ref().unwrap().removed_calls;
        assert_eq!(removed.len(), 1);
        let value = serde_json::to_value(&removed[0]).unwrap();
        assert_eq!(value["kind"], kind);
        assert_eq!(value["module"], "Сервис");
        assert_eq!(value["target"], "Тесты:CommonModule.Сервис");
        let finding = report.findings.iter().find(|f| f.rule == "removed-call").unwrap();
        assert_eq!(
            finding.module,
            Some(ModuleKey::new("Тесты", "CommonModule.Сервис", None))
        );
        assert!(finding.message.contains("`Тесты: Сервис"), "{}", finding.message);
    }
}

#[test]
fn expanded_signature_break_keeps_physical_call_multiplicity() {
    let old = conditional(&[""], &[true]);
    let new = conditional(&["А", "А"], &[true, true]);
    for count in [1, 2] {
        let caller = format!(
            "Процедура Запуск()\n    {}\nКонецПроцедуры\n",
            "Сервис.П(); ".repeat(count)
        );
        let (base, _) = extract(&[
            ("Рабочий", "Сервис", false, &old),
            ("Рабочий", "Клиент", false, &caller),
        ]);
        let (head, calls) = extract(&[
            ("Рабочий", "Сервис", false, &new),
            ("Рабочий", "Клиент", false, &caller),
        ]);
        let report = compare(base, head, &calls);
        assert_eq!(report.diff.as_ref().unwrap().exports_changed.len(), 2);
        let finding = report.findings.iter().find(|f| f.rule == "api-break").unwrap();
        assert!(
            finding.message.contains(&format!(
                "call sites in base: {count}, in head: {count}, in tests: 0"
            )),
            "{}",
            finding.message
        );
        assert_eq!(
            finding.sites,
            vec![
                SiteRef {
                    file: "Рабочий/Клиент.bsl".into(),
                    line: 2
                };
                count
            ]
        );
    }
}

#[test]
fn collapsed_exports_become_one_export_removed_or_removed() {
    let old = conditional(&["", ""], &[true, true]);
    for (source, kind) in [
        ("Процедура П()\nКонецПроцедуры\n", ExportChangeKind::ExportRemoved),
        ("", ExportChangeKind::Removed),
    ] {
        for caller in ["", "Процедура Запуск()\n    Сервис.П();\nКонецПроцедуры\n"]
        {
            let (base, _) = extract(&[
                ("Рабочий", "Сервис", false, &old),
                ("Рабочий", "Клиент", false, caller),
            ]);
            let (head, calls) = extract(&[
                ("Рабочий", "Сервис", false, source),
                ("Рабочий", "Клиент", false, caller),
            ]);
            let report = compare(base, head, &calls);
            let changes = &report.diff.as_ref().unwrap().exports_changed;
            let count = if kind == ExportChangeKind::Removed { 2 } else { 1 };
            assert_eq!(
                changes.iter().map(|c| &c.change).collect::<Vec<_>>(),
                vec![&kind; count]
            );
            if caller.is_empty() {
                let api = report.findings.iter().find(|f| f.rule == "api-break").unwrap();
                assert_eq!(api.message.matches("`П`").count(), count);
                assert_eq!(
                    api.message.contains("removed 2 methods"),
                    kind == ExportChangeKind::Removed
                );
                assert_eq!(
                    api.message.contains("stopped exporting"),
                    kind == ExportChangeKind::ExportRemoved
                );
            } else {
                assert_eq!(
                    report
                        .findings
                        .iter()
                        .map(|f| f.rule.as_str())
                        .collect::<Vec<_>>(),
                    if kind == ExportChangeKind::Removed {
                        vec!["removed-call", "export-changed", "export-changed"]
                    } else {
                        vec!["removed-call", "export-changed"]
                    }
                );
                let removed = &report.diff.as_ref().unwrap().removed_calls;
                assert_eq!(removed.len(), 1);
                assert_eq!(
                    removed[0].kind,
                    if kind == ExportChangeKind::Removed {
                        RemovedKind::Method
                    } else {
                        RemovedKind::ExportRemoved
                    }
                );
                let info = report
                    .findings
                    .iter()
                    .find(|f| f.rule == "export-changed")
                    .unwrap();
                let block = report.findings.iter().find(|f| f.rule == "removed-call").unwrap();
                assert_eq!(
                    block.message.contains("stops exporting"),
                    kind == ExportChangeKind::ExportRemoved
                );
                assert_eq!(
                    info.message.contains("no longer exported"),
                    kind == ExportChangeKind::ExportRemoved
                );
            }
        }
    }
}

#[test]
fn renamed_module_keeps_export_removal_and_signature_details() {
    let old = "#Область ПрограммныйИнтерфейс\nПроцедура БезИзменений() Экспорт\nКонецПроцедуры\nПроцедура Закрыт() Экспорт\nКонецПроцедуры\nПроцедура Сигнатура() Экспорт\nКонецПроцедуры\n#КонецОбласти\n";
    let new = old
        .replace("Закрыт() Экспорт", "Закрыт()")
        .replace("Сигнатура()", "Сигнатура(Параметр)");
    for caller in ["", "Процедура Запуск()\n    Новый.Закрыт();\nКонецПроцедуры\n"]
    {
        let (base, _) = extract(&[
            ("Рабочий", "Старый", false, old),
            ("Рабочий", "Клиент", false, &caller.replace("Новый", "Старый")),
        ]);
        let (mut head, calls) = extract(&[
            ("Рабочий", "Новый", false, &new),
            ("Рабочий", "Клиент", false, caller),
        ]);
        head.modules.iter_mut().find(|m| m.name == "Новый").unwrap().uuid = base
            .modules
            .iter()
            .find(|m| m.name == "Старый")
            .unwrap()
            .uuid
            .clone();
        let report = compare(base, head, &calls);
        let changes = &report.diff.as_ref().unwrap().exports_changed;
        assert_eq!(
            changes
                .iter()
                .map(|c| (c.method.as_str(), &c.change, c.details.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("БезИзменений", &ExportChangeKind::Moved, vec![]),
                ("Закрыт", &ExportChangeKind::ExportRemoved, vec![]),
                (
                    "Сигнатура",
                    &ExportChangeKind::Moved,
                    vec![SignatureChange::ParamAdded {
                        name: "Параметр".into(),
                        index: 0,
                        optional: false
                    }]
                ),
            ]
        );
        let api = report.findings.iter().find(|f| f.rule == "api-break").unwrap();
        let prefix = "Breaking public interface change: module renamed from `Старый` to `Новый`. Public methods: 3. Old qualified names are no longer available; ";
        let closed = if caller.is_empty() {
            "stopped exporting 1 method: `Закрыт`; call sites in base: 0; before: `Procedure() Export`, after: `Procedure()`; "
        } else {
            ""
        };
        assert_eq!(
            api.message,
            format!(
                "{prefix}{closed}signature changed for 1 method: `Сигнатура`; call sites in base: 0; before: `Procedure() Export`, after: `Procedure(Параметр) Export`. Customer extensions in other repositories may call them."
            )
        );
        assert_eq!(
            report
                .findings
                .iter()
                .filter(|f| f.rule == "removed-call")
                .count(),
            usize::from(!caller.is_empty())
        );
    }
}

#[test]
fn export_changed_sites_only_describe_head_revision() {
    for removed in [false, true] {
        let source = "Процедура Метод() Экспорт\n    Сообщить(1);\nКонецПроцедуры\n";
        let caller = "Процедура Запуск()\n\n\n\n    Сервис.Метод();\nКонецПроцедуры\n";
        let (base, _) = extract(&[
            ("Рабочий", "Сервис", false, source),
            ("Рабочий", "Клиент", false, caller),
        ]);
        let changed = source.replace("Сообщить(1)", "Сообщить(2)");
        let shifted = format!("\n{caller}");
        let (head, calls) = extract(&[
            ("Рабочий", "Сервис", false, if removed { "" } else { &changed }),
            ("Рабочий", "Клиент", false, if removed { "" } else { &shifted }),
        ]);
        let report = compare(base, head, &calls);
        let change = &report.diff.as_ref().unwrap().exports_changed[0];
        assert_eq!(
            change.callers_base,
            vec![SiteRef {
                file: "Рабочий/Клиент.bsl".into(),
                line: 5
            }]
        );
        let expected = if removed {
            vec![]
        } else {
            vec![SiteRef {
                file: "Рабочий/Клиент.bsl".into(),
                line: 6,
            }]
        };
        assert_eq!(change.callers_head, expected);
        let info = report
            .findings
            .iter()
            .find(|f| f.rule == "export-changed")
            .unwrap();
        assert_eq!(info.sites, expected);
        assert!(
            info.message
                .contains(&format!("in head: {}", usize::from(!removed)))
        );
        let text = bsla_report::render_comment(
            &report,
            &bsla_report::CommentOptions {
                artifacts_url: None,
                max_chars: 60_000,
            },
        );
        assert!(!text.contains("line 5"), "{text}");
        assert_eq!(text.matches("`Клиент`, line 6").count(), usize::from(!removed));
    }
}

#[test]
fn renamed_module_removed_method_takes_precedence_over_move() {
    let old = "#Область ПрограммныйИнтерфейс\nПроцедура Удалённый() Экспорт\nКонецПроцедуры\n#КонецОбласти\n";
    let (base, _) = extract(&[("Рабочий", "Старый", false, old)]);
    let (mut head, calls) = extract(&[("Рабочий", "Новый", false, "")]);
    head.modules[0].uuid = base.modules[0].uuid.clone();
    let report = compare(base, head, &calls);
    let changes = &report.diff.as_ref().unwrap().exports_changed;
    assert_eq!(changes.len(), 1);
    assert_eq!(
        (&changes[0].change, &changes[0].compatibility),
        (&ExportChangeKind::Removed, &Compatibility::Incompatible)
    );
    assert_eq!(
        report.findings[0].message,
        "Breaking public interface change: module renamed from `Старый` to `Новый`. Public methods: 1. Old qualified names are no longer available; removed 1 method: `Удалённый`; call sites in base: 0. Customer extensions in other repositories may call them."
    );
}

#[test]
fn renamed_conditional_branch_does_not_remove_remaining_closed_name() {
    let old = conditional(&["", ""], &[true, true]).replace("П(", "ОбновитьДанные(");
    let new = "#Область ПрограммныйИнтерфейс\nПроцедура ОбновитьДанные()\nКонецПроцедуры\nПроцедура ОбновитьДанных() Экспорт\nКонецПроцедуры\n#КонецОбласти\n";
    let (base, _) = extract(&[("Рабочий", "Сервис", false, &old)]);
    let (head, calls) = extract(&[("Рабочий", "Сервис", false, new)]);
    let report = compare(base, head, &calls);
    assert_eq!(
        report
            .diff
            .as_ref()
            .unwrap()
            .exports_changed
            .iter()
            .map(|c| (c.method.as_str(), &c.change))
            .collect::<Vec<_>>(),
        vec![
            ("ОбновитьДанные", &ExportChangeKind::ExportRemoved),
            ("ОбновитьДанных", &ExportChangeKind::Added),
        ]
    );
    assert_eq!(report.findings[0].message.matches("stopped exporting").count(), 1);
    assert!(!report.findings[0].message.contains("removed "));
}

#[test]
fn compatible_export_groups_use_typed_classes_even_when_defaults_contain_class_words() {
    let base_text = "Процедура А() Экспорт\nКонецПроцедуры\nПроцедура Б() Экспорт\nКонецПроцедуры\n";
    let head_text = "Процедура А(Текст = \"only the body changed\") Экспорт\nКонецПроцедуры\nПроцедура Б(Текст = \"only the body changed\") Экспорт\nКонецПроцедуры\n";
    let caller = "Процедура Запуск()\nСервис.А(); Сервис.Б();\nКонецПроцедуры\n";
    let (base, _) = extract(&[
        ("Рабочий", "Сервис", false, base_text),
        ("Рабочий", "Клиент", false, caller),
    ]);
    let (head, calls) = extract(&[
        ("Рабочий", "Сервис", false, head_text),
        ("Рабочий", "Клиент", false, caller),
    ]);
    let report = compare(base, head, &calls);
    assert_eq!(
        report
            .diff
            .as_ref()
            .unwrap()
            .exports_changed
            .iter()
            .map(|c| (&c.change, &c.compatibility, c.base_line, c.head_line))
            .collect::<Vec<_>>(),
        vec![
            (
                &ExportChangeKind::SignatureChanged,
                &Compatibility::Compatible,
                Some(1),
                Some(1)
            ),
            (
                &ExportChangeKind::SignatureChanged,
                &Compatibility::Compatible,
                Some(3),
                Some(3)
            )
        ]
    );
    assert_eq!(
        report
            .findings
            .iter()
            .filter(|f| f.rule == "export-changed")
            .count(),
        2
    );
    let before = bsla_report::render_json(&report);
    let output = bsla_report::render_comment(
        &report,
        &bsla_report::CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    );
    assert!(output.contains("For information: 1"), "{output}");
    assert!(output.contains("In `Сервис`, 2 exported methods (compatible signature change): `А`, `Б`. Call sites in base: 2 (tests: 0), in head: 2"), "{output}");
    assert_eq!(bsla_report::render_json(&report), before);
}

#[test]
fn signature_groups_attach_each_signature_to_its_own_method() {
    let old = "#Область ПрограммныйИнтерфейс\nПроцедура А() Экспорт\nКонецПроцедуры\nПроцедура Б(Код) Экспорт\nКонецПроцедуры\n#КонецОбласти\n";
    let new = old.replace("А()", "А(Дата)").replace("Б(Код)", "Б()");
    let (base, _) = extract(&[("Рабочий", "Сервис", false, old)]);
    let (head, calls) = extract(&[("Рабочий", "Сервис", false, &new)]);
    let report = compare(base, head, &calls);
    let api = report.findings.iter().find(|f| f.rule == "api-break").unwrap();
    assert!(
        api.message
            .contains("`А` (before: `Procedure() Export`, after: `Procedure(Дата) Export`)"),
        "{}",
        api.message
    );
    assert!(
        api.message
            .contains("`Б` (before: `Procedure(Код) Export`, after: `Procedure() Export`)"),
        "{}",
        api.message
    );
    assert_eq!(
        api.message
            .matches("Customer extensions in other repositories may call them")
            .count(),
        1
    );
    assert!(api.message.chars().count() <= 600);
}

#[test]
fn long_cycle_names_keep_the_exact_remainder_through_evaluate_and_comment() {
    let names = (0..4)
        .map(|i| format!("М{i}{}", "Я".repeat(208)))
        .collect::<Vec<_>>();
    let entries = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            (
                "Рабочий",
                name.as_str(),
                false,
                format!(
                    "Процедура П() Экспорт\n{}.П();\nКонецПроцедуры\n",
                    names[(i + 1) % 4]
                ),
            )
        })
        .collect::<Vec<_>>();
    let borrowed = entries
        .iter()
        .map(|(p, n, g, s)| (*p, *n, *g, s.as_str()))
        .collect::<Vec<_>>();
    let (head, _) = extract(&borrowed);
    let settings = Settings::default();
    let graph = bsla_graph::metrics(&head, &settings, &Default::default());
    assert_eq!(graph.cycles.len(), 1);
    let evaluation = bsla_rules::evaluate(&bsla_rules::RuleInput {
        head: &head,
        head_metrics: &graph,
        base: None,
        diff: None,
        settings: &settings,
        history: None,
        history_changed_modules: None,
    });
    let cycle = evaluation
        .findings
        .iter()
        .find(|f| f.rule == "new-cycle")
        .unwrap();
    assert_eq!(cycle.value, Some(4));
    assert!(cycle.message.ends_with("and 2 more."), "{}", cycle.message);
    let report = Report {
        head,
        head_metrics: graph,
        findings: evaluation.findings,
        ..Default::default()
    };
    let output = bsla_report::render_comment(
        &report,
        &bsla_report::CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    );
    let row = output
        .lines()
        .find(|l| l.starts_with("- 🟡 Dependency cycle"))
        .unwrap();
    assert!(row.contains(&names[0]) && row.contains(&names[1]));
    assert!(row.contains("and 2 more."), "{row}");
}

#[test]
fn moved_old_calls_increase_coupling_without_naming_a_new_dependency() {
    let moved = "Процедура Переносимый()\nСервис.П();\nКонецПроцедуры\n";
    let service = "Процедура П() Экспорт\nКонецПроцедуры\n";
    let receiver = "Процедура Остаётся()\nСообщить(1);\nКонецПроцедуры\n";
    let (base, _) = extract(&[
        ("Рабочий", "Донор", false, moved),
        ("Рабочий", "Приёмник", false, receiver),
        ("Рабочий", "Сервис", false, service),
    ]);
    let (head, calls) = extract(&[
        ("Рабочий", "Донор", false, ""),
        ("Рабочий", "Приёмник", false, &format!("{receiver}{moved}")),
        ("Рабочий", "Сервис", false, service),
    ]);
    let settings = Settings::default();
    let bm = bsla_graph::metrics(&base, &settings, &Default::default());
    let hm = bsla_graph::metrics(&head, &settings, &Default::default());
    let diff = bsla_diff::diff(&base, &bm, &head, &hm, &calls);
    assert_eq!(diff.methods_moved.len(), 1);
    assert_eq!(diff.sites_added, vec![]);
    let evaluation = bsla_rules::evaluate(&bsla_rules::RuleInput {
        head: &head,
        head_metrics: &hm,
        base: Some((&base, &bm)),
        diff: Some(&diff),
        settings: &settings,
        history: None,
        history_changed_modules: None,
    });
    // Growth without a new dependency at a new call site produces no ce finding.
    let receiver_key = ModuleKey::new("Рабочий", "CommonModule.Приёмник", None);
    assert_eq!(
        hm.modules.iter().find(|m| m.module == receiver_key).map(|m| m.ce),
        Some(1)
    );
    assert!(
        !evaluation
            .findings
            .iter()
            .any(|f| f.rule == "ce" && f.module.as_ref() == Some(&receiver_key)),
        "{:?}",
        evaluation.findings
    );
}

#[test]
fn hidden_signature_details_have_an_exact_count() {
    let a = format!("А{}", "Я".repeat(170));
    let b = format!("Б{}", "Я".repeat(170));
    let old = format!(
        "#Область ПрограммныйИнтерфейс\nПроцедура {a}() Экспорт\nКонецПроцедуры\nПроцедура {b}() Экспорт\nКонецПроцедуры\n#КонецОбласти\n"
    );
    let new = old.replace("()", "(Дата)");
    let (base, _) = extract(&[("Рабочий", "Сервис", false, &old)]);
    let (head, calls) = extract(&[("Рабочий", "Сервис", false, &new)]);
    let report = compare(base, head, &calls);
    let api = report.findings.iter().find(|f| f.rule == "api-break").unwrap();
    assert_eq!(api.message.matches("(before:").count(), 0, "{}", api.message);
    assert!(api.message.contains(&format!("`{a}`")), "{}", api.message);
    assert!(api.message.contains(&format!("`{b}`")), "{}", api.message);
    assert!(
        api.message
            .ends_with("See the architecture map for signatures of 2 declarations."),
        "{}",
        api.message
    );
    assert!(api.message.chars().count() <= 600);
}

#[test]
fn cycle_list_reserves_the_final_markdown_marker_budget() {
    // With 270 characters per label, two labels plus the introduction and remainder take 596 characters.
    // The warning marker and trailing newline need more space.
    let modules = (0..4)
        .map(|i| {
            let name = format!("М{i}{}", "Я".repeat(268));
            Module {
                key: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
                name,
                kind: ModuleKind::CommonModule,
                path: format!("М{i}.bsl"),
                ..Default::default()
            }
        })
        .collect::<Vec<_>>();
    let graph = GraphMetrics {
        cycles: vec![Cycle {
            modules: modules.iter().map(|m| m.key.clone()).collect(),
            edges: vec![],
        }],
        ..Default::default()
    };
    let head = Snapshot {
        modules,
        ..Default::default()
    };
    let settings = Settings::default();
    let evaluated = bsla_rules::evaluate(&bsla_rules::RuleInput {
        head: &head,
        head_metrics: &graph,
        base: None,
        diff: None,
        settings: &settings,
        history: None,
        history_changed_modules: None,
    });
    let cycle = evaluated.findings.iter().find(|f| f.rule == "new-cycle").unwrap();
    assert!(cycle.message.ends_with("and 3 more."), "{}", cycle.message);
    let report = Report {
        head,
        head_metrics: graph,
        findings: evaluated.findings,
        ..Default::default()
    };
    let output = bsla_report::render_comment(
        &report,
        &bsla_report::CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    );
    let row = output
        .lines()
        .find(|l| l.starts_with("- 🟡 Dependency cycle"))
        .unwrap();
    assert!(row.ends_with("and 3 more."), "{row}");
    assert!(row.chars().count() <= 600);
}
