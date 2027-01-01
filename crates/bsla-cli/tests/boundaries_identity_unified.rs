#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Check unified matching and local renames through EDT and BSL parsing and rule evaluation.
mod common;
use bsla_core::*;
use common::identity::*;
use std::collections::BTreeMap;

#[test]
fn unified_renamed_target_with_changed_body_keeps_the_old_private_call() {
    let s = settings();
    let old_target = PRIVATE.replace("Внутренний", "РассчитатьСумму");
    let caller = "Процедура Запуск()\nСкрытый.РассчитатьСумму();\nКонецПроцедуры";
    let base = snapshot(&[("Клиент", caller), ("Скрытый", &old_target)], &s);
    let new_target = old_target
        .replace("Сумму", "Суммы")
        .replace("КонецПроцедуры", "Сообщить(1);\nКонецПроцедуры");
    let head = snapshot(
        &[
            ("Клиент", &caller.replace("Сумму", "Суммы")),
            ("Скрытый", &new_target),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_added, []);
    assert_eq!(
        diff.methods_renamed
            .iter()
            .map(|m| (m.base_line, m.line))
            .collect::<Vec<_>>(),
        [(2, 2)]
    );
    assert_eq!(diff.methods_changed.len(), 2);
    assert_eq!(diff.sites_added, []);
    assert_eq!(diff.sites_removed, []);
    assert_eq!(result.findings, []);
}

#[test]
fn unified_server_name_with_a_renamed_export_branch_is_old_but_added_name_is_new() {
    let mut s = Settings::default();
    s.rules.retain(|r, _| r == "server-api");
    // Two close candidates make NearName ambiguous. A long body still qualifies for Similarity.
    let old = "Процедура РассчитатьСумму() Экспорт\nА = 1; Б = 2; В = 3; Г = 4; Д = 5;\nКонецПроцедуры\n";
    let base = snapshot(&[("Серверный", old)], &s);
    let renamed = old.replace("Сумму", "Суммы");
    for (text, expected) in [
        (renamed.clone(), vec![]),
        (
            format!(
                "#Если Сервер Тогда\n{renamed}#Иначе\nПроцедура РассчитатьСуммы() Экспорт\nСообщить(2);\nКонецПроцедуры\n#КонецЕсли"
            ),
            vec![],
        ),
        (
            format!("{renamed}Процедура НовыйМетод() Экспорт\nСообщить(9);\nКонецПроцедуры"),
            vec![("server-api", 4)],
        ),
    ] {
        let mut base = base.clone();
        base.modules[0].common.as_mut().unwrap().server_call = true;
        let mut head = snapshot(&[("Серверный", &text)], &s);
        head.modules[0].common.as_mut().unwrap().server_call = true;
        let (diff, result) = compare(&base, &head, &s);
        assert_eq!(diff.methods_renamed.len(), 1);
        assert_eq!(
            result
                .findings
                .iter()
                .map(|f| (f.rule.as_str(), f.sites[0].line))
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn unified_local_export_rename_keeps_removed_call_and_name_based_export_summary() {
    let s = Settings::default();
    let target = "#Область ПрограммныйИнтерфейс\nПроцедура РассчитатьСумму() Экспорт\nСообщить(1);\nКонецПроцедуры\n#КонецОбласти";
    let caller = "Процедура Запуск()\nСкрытый.РассчитатьСумму();\nКонецПроцедуры";
    let base = snapshot(&[("Скрытый", target), ("Клиент", caller)], &s);
    let (head, unbound) = snapshot_and_unbound(
        &[("Скрытый", &target.replace("Сумму", "Суммы")), ("Клиент", caller)],
        &s,
        &[],
    );
    let diff = bsla_diff::diff(
        &base,
        &GraphMetrics::default(),
        &head,
        &GraphMetrics::default(),
        &unbound,
    );
    assert_eq!(diff.methods_added, []);
    assert_eq!(diff.methods_changed, []);
    assert_eq!(diff.methods_renamed.len(), 1);
    assert_eq!(
        diff.removed_calls
            .iter()
            .map(|c| (c.method.as_str(), c.line, c.kind.clone()))
            .collect::<Vec<_>>(),
        [("РассчитатьСумму", 2, RemovedKind::Method)]
    );
    assert_eq!(
        diff.exports_changed
            .iter()
            .map(|c| (c.method.as_str(), c.change.clone(), c.base_line, c.head_line))
            .collect::<Vec<_>>(),
        [
            ("РассчитатьСумму", ExportChangeKind::Removed, Some(2), None),
            ("РассчитатьСуммы", ExportChangeKind::Added, None, Some(2))
        ]
    );
    let graph = GraphMetrics::default();
    let result = bsla_rules::evaluate(&bsla_rules::RuleInput {
        head: &head,
        head_metrics: &graph,
        base: Some((&base, &graph)),
        diff: Some(&diff),
        settings: &s,
        history: None,
        history_changed_modules: None,
    });
    assert_eq!(
        result
            .findings
            .iter()
            .filter(|f| f.rule == "removed-call")
            .map(|f| (f.level.clone(), f.sites.clone()))
            .collect::<Vec<_>>(),
        [(
            Level::Block,
            vec![SiteRef {
                file: "Рабочий/src/CommonModules/Клиент/Module.bsl".into(),
                line: 2
            }]
        )]
    );
}

#[test]
fn unified_renamed_invalid_shape_keeps_old_debt_even_when_signature_changes() {
    let s = settings();
    for (old, new) in [
        (
            "Функция РассчитатьСумму() Экспорт\nВозврат 1;\nКонецФункции",
            "Функция РассчитатьСуммы(Сумма = 0) Экспорт\nВозврат 2;\nКонецФункции",
        ),
        (
            "Функция РассчитатьСумму()\nВозврат 1;\nКонецФункции",
            "Процедура РассчитатьСуммы()\nСообщить(2);\nКонецПроцедуры",
        ),
    ] {
        let base = snapshot(&[("ОбменПереопределяемый", old)], &s);
        let head = snapshot(&[("ОбменПереопределяемый", new)], &s);
        let (diff, result) = compare(&base, &head, &s);
        assert_eq!(diff.methods_added, []);
        let pair = MethodChange {
            base_module: ModuleKey::new("Рабочий", "CommonModule.ОбменПереопределяемый", None),
            base_method: "РассчитатьСумму".into(),
            base_line: 1,
            module: ModuleKey::new("Рабочий", "CommonModule.ОбменПереопределяемый", None),
            method: "РассчитатьСуммы".into(),
            line: 1,
        };
        assert_eq!(diff.methods_renamed, vec![pair.clone()]);
        assert_eq!(diff.methods_changed, vec![pair]);
        assert_eq!(result.findings, []);
    }
}

#[test]
fn unified_move_between_overridable_modules_keeps_old_shape_debt() {
    let s = settings();
    for source in ["Обмен", "ОбменПереопределяемый"] {
        for text in [
            "Функция Рассчитать() Экспорт\nВозврат 1;\nКонецФункции",
            "Процедура Рассчитать()\nСообщить(1);\nКонецПроцедуры",
        ] {
            let base = snapshot(&[(source, text), ("ДругойПереопределяемый", "")], &s);
            let head = snapshot(&[(source, ""), ("ДругойПереопределяемый", text)], &s);
            let (diff, result) = compare(&base, &head, &s);
            assert_eq!(diff.methods_added, []);
            assert_eq!(diff.methods_changed, []);
            assert_eq!(diff.methods_renamed, []);
            assert_eq!(
                diff.methods_moved,
                vec![MovedMethod {
                    from: ModuleKey::new("Рабочий", &format!("CommonModule.{source}"), None),
                    method: "Рассчитать".into(),
                    to: ModuleKey::new("Рабочий", "CommonModule.ДругойПереопределяемый", None),
                    to_method: "Рассчитать".into(),
                    basis: MoveBasis::NameAndBody,
                    base_line: 1,
                    line: 1,
                }]
            );
            assert_eq!(
                result
                    .findings
                    .iter()
                    .map(|f| (f.rule.as_str(), f.sites[0].line))
                    .collect::<Vec<_>>(),
                if source == "Обмен" {
                    vec![("overridable-shape", 1)]
                } else {
                    vec![]
                }
            );
        }
    }
}

#[test]
fn split_overridable_module_inherits_both_invalid_shapes() {
    let s = settings();
    let function = "Функция Рассчитать() Экспорт\nВозврат 1;\nКонецФункции\n";
    let procedure = "Процедура Подготовить()\nСообщить(2);\nКонецПроцедуры\n";
    let base = snapshot(
        &[("ОбменПереопределяемый", &format!("{function}{procedure}"))],
        &s,
    );
    let head = snapshot(
        &[
            ("РасчётПереопределяемый", function),
            ("ПодготовкаПереопределяемый", procedure),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    // The split carries over both kinds of existing debt.
    assert_eq!(
        diff.modules_split,
        vec![Split {
            from: ModuleKey::new("Рабочий", "CommonModule.ОбменПереопределяемый", None),
            into: vec![
                ModuleKey::new("Рабочий", "CommonModule.ПодготовкаПереопределяемый", None),
                ModuleKey::new("Рабочий", "CommonModule.РасчётПереопределяемый", None)
            ],
            methods: 2,
        }]
    );
    assert_eq!(diff.methods_added, []);
    assert_eq!(diff.methods_changed, []);
    assert_eq!(result.findings, []);
    let hm = bsla_graph::metrics(&head, &s, &BTreeMap::new());
    assert_eq!(
        hm.boundaries
            .overridable_shape
            .iter()
            .map(|m| (m.method.as_str(), m.line))
            .collect::<Vec<_>>(),
        [("Подготовить", 1), ("Рассчитать", 1)]
    );
}

#[test]
fn moved_valid_shape_becomes_invalid_only_in_overridable_destination() {
    let s = settings();
    let valid = "Процедура Рассчитать() Экспорт\nСообщить(1);\nКонецПроцедуры\n";
    let invalid = "Функция Рассчитать() Экспорт\nСообщить(1);\nКонецФункции\n";
    for destination in ["ДругойПереопределяемый", "Другой"] {
        let base = snapshot(&[("ОбменПереопределяемый", valid)], &s);
        let head = snapshot(&[(destination, invalid)], &s);
        let (diff, result) = compare(&base, &head, &s);
        assert_eq!(
            diff.methods_moved,
            vec![MovedMethod {
                from: ModuleKey::new("Рабочий", "CommonModule.ОбменПереопределяемый", None),
                method: "Рассчитать".into(),
                to: ModuleKey::new("Рабочий", &format!("CommonModule.{destination}"), None),
                to_method: "Рассчитать".into(),
                basis: MoveBasis::NameAndBody,
                base_line: 1,
                line: 1,
            }]
        );
        assert_eq!(
            diff.methods_changed
                .iter()
                .map(|m| (m.base_line, m.line))
                .collect::<Vec<_>>(),
            [(1, 1)]
        );
        assert_eq!(
            result
                .findings
                .iter()
                .map(|f| (f.rule.as_str(), f.module.clone(), f.sites.clone()))
                .collect::<Vec<_>>(),
            if destination == "ДругойПереопределяемый" {
                vec![(
                    "overridable-shape",
                    Some(ModuleKey::new(
                        "Рабочий",
                        "CommonModule.ДругойПереопределяемый",
                        None,
                    )),
                    vec![SiteRef {
                        file: "Рабочий/src/CommonModules/ДругойПереопределяемый/Module.bsl".into(),
                        line: 1,
                    }],
                )]
            } else {
                vec![]
            }
        );
    }
    // The existing exported function also falls outside the rule's scope.
    let base = snapshot(&[("ОбменПереопределяемый", invalid)], &s);
    let head = snapshot(&[("Другой", invalid)], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_moved.len(), 1);
    assert_eq!(result.findings, []);
}

#[test]
fn old_call_moved_out_of_family_is_debt_but_not_a_new_site() {
    let s = settings();
    let caller = "Процедура Подготовить() Экспорт\nОбмен.Внутренний();\nКонецПроцедуры\n";
    let base = snapshot(&[("Обмен", PRIVATE), ("ОбменСлужебный", caller)], &s);
    let head = snapshot(&[("Обмен", PRIVATE), ("Продажи", caller)], &s);
    let bm = bsla_graph::metrics(&base, &s, &BTreeMap::new());
    let hm = bsla_graph::metrics(&head, &s, &BTreeMap::new());
    let key = |name: &str| ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None);
    assert_eq!(
        bm.boundaries.private_calls,
        [BoundaryCall {
            from: key("ОбменСлужебный"),
            to: key("Обмен"),
            method: "Внутренний".into(),
            file: "Рабочий/src/CommonModules/ОбменСлужебный/Module.bsl".into(),
            line: 2,
            test: false,
            exempt: Some("family".into()),
        }]
    );
    let expected = BoundaryCall {
        from: key("Продажи"),
        to: key("Обмен"),
        method: "Внутренний".into(),
        file: "Рабочий/src/CommonModules/Продажи/Module.bsl".into(),
        line: 2,
        test: false,
        exempt: None,
    };
    assert_eq!(
        hm.boundaries.private_calls.as_slice(),
        std::slice::from_ref(&expected)
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(
        diff.methods_moved,
        [MovedMethod {
            method: "Подготовить".into(),
            from: key("ОбменСлужебный"),
            to: key("Продажи"),
            to_method: "Подготовить".into(),
            basis: MoveBasis::NameAndBody,
            base_line: 1,
            line: 1,
        }]
    );
    // The move makes an existing site a new violation. Report it separately and retain it in the full
    // head debt.
    assert_eq!(diff.sites_added, []);
    assert_eq!(diff.sites_removed, []);
    assert_eq!(
        result.findings,
        [Finding {
            rule: "api-visibility".into(),
            level: Level::Warn,
            module: Some(key("Обмен")),
            title: "call to an internal method of another module".into(),
            message: "Internal method `Обмен.Внутренний` is in region `СлужебныеПроцедурыИФункции`. An existing call from another module became a violation in this MR. A caller or callee moved, a module was renamed, or a method region or subsystem membership changed.".into(),
            advice: Some("move the method to the public interface or remove these calls.".into()),
            sites: vec![SiteRef {
                file: "Рабочий/src/CommonModules/Продажи/Module.bsl".into(),
                line: 2,
            }],
            ..Default::default()
        }]
    );
    let report = Report {
        mode: ReportMode::Diff,
        head,
        head_metrics: hm,
        base: Some(base),
        base_metrics: Some(bm),
        diff: Some(diff),
        ..Default::default()
    };
    let json = bsla_report::render_json(&report);
    let data: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        data["head_metrics"]["boundaries"]["private_calls"],
        serde_json::to_value([expected]).unwrap()
    );
}

const LONG_SIMILARITY_BODY: &str = "А = 1; Б = 2; В = 3; Г = 4; Д = 5; Возврат Истина;";

#[test]
fn local_similarity_guard_keeps_short_additions_and_long_renames() {
    for (body, sketch_len, renamed) in [("Возврат Истина;", 1, false), (LONG_SIMILARITY_BODY, 21, true)]
    {
        for server in [false, true] {
            let mut s = settings();
            s.rules.insert("server-api".into(), RuleLevel::Info);
            let module_name = if server {
                "Расчёты"
            } else {
                "РасчётыПереопределяемый"
            };
            let declaration = if server { "() Экспорт" } else { "()" };
            let mut base = snapshot(
                &[(
                    module_name,
                    &format!("Функция Старая{declaration}\n{body}\nКонецФункции\n"),
                )],
                &s,
            );
            let mut head = snapshot(
                &[(
                    module_name,
                    &format!("Функция НоваяПроверка{declaration}\n{body}\nКонецФункции\n"),
                )],
                &s,
            );
            if server {
                base.modules[0].common.as_mut().unwrap().server_call = true;
                head.modules[0].common.as_mut().unwrap().server_call = true;
            }
            assert_eq!(base.modules[0].methods[0].body_sketch.len(), sketch_len);
            assert_eq!(head.modules[0].methods[0].body_sketch.len(), sketch_len);
            let (diff, result) = compare(&base, &head, &s);
            let pair = MethodChange {
                base_module: base.modules[0].key.clone(),
                base_method: "Старая".into(),
                base_line: 1,
                module: head.modules[0].key.clone(),
                method: "НоваяПроверка".into(),
                line: 1,
            };
            assert_eq!(diff.methods_renamed, if renamed { vec![pair] } else { vec![] });
            assert_eq!(
                diff.methods_added,
                if renamed {
                    vec![]
                } else {
                    vec![MethodRef {
                        module: head.modules[0].key.clone(),
                        method: "НоваяПроверка".into(),
                        line: 1,
                    }]
                }
            );
            assert_eq!(diff.methods_changed, []);
            assert_eq!(diff.methods_moved, []);
            let findings: Vec<_> = result
                .findings
                .iter()
                .map(|f| (f.rule.as_str(), f.module.clone(), f.sites.clone()))
                .collect();
            assert_eq!(
                findings,
                if renamed {
                    vec![]
                } else {
                    vec![(
                        if server { "server-api" } else { "overridable-shape" },
                        Some(head.modules[0].key.clone()),
                        vec![SiteRef {
                            file: head.modules[0].path.clone(),
                            line: 1,
                        }],
                    )]
                }
            );
        }
    }
}

fn assert_parsed_rename_signature(head_declaration: &str, changed: bool) {
    let s = settings();
    let base = snapshot(
        &[(
            "Расчёты",
            "Процедура РассчитатьСумму(Сумма = 0) Экспорт\nА = 1;\nКонецПроцедуры\n",
        )],
        &s,
    );
    let head = snapshot(&[("Расчёты", head_declaration)], &s);
    let (diff, _) = compare(&base, &head, &s);
    let expected = MethodChange {
        base_module: base.modules[0].key.clone(),
        base_method: "РассчитатьСумму".into(),
        base_line: 1,
        module: head.modules[0].key.clone(),
        method: "РассчитатьСуммы".into(),
        line: 1,
    };
    assert_eq!(diff.methods_renamed, vec![expected.clone()]);
    assert_eq!(diff.methods_added, []);
    assert_eq!(diff.methods_moved, []);
    assert_eq!(
        diff.methods_changed,
        if changed { vec![expected] } else { vec![] }
    );
}

#[test]
fn local_rename_with_changed_default_is_a_changed_method() {
    // The signature includes default values and excludes the method name when matching renames.
    assert_parsed_rename_signature(
        "Процедура РассчитатьСуммы(Сумма = 1) Экспорт\nА = 1;\nКонецПроцедуры\n",
        true,
    );
}

#[test]
fn local_rename_compares_signature_except_method_name_and_parameter_case() {
    for declaration in [
        "Процедура РассчитатьСуммы(Знач Сумма = 0) Экспорт\nА = 1;\nКонецПроцедуры\n",
        "Процедура РассчитатьСуммы(Сумма = 0, Режим = 0) Экспорт\nА = 1;\nКонецПроцедуры\n",
        "Функция РассчитатьСуммы(Сумма = 0) Экспорт\nА = 1;\nКонецФункции\n",
        "Процедура РассчитатьСуммы(Сумма = 0)\nА = 1;\nКонецПроцедуры\n",
    ] {
        assert_parsed_rename_signature(declaration, true);
    }
    for declaration in [
        "Процедура РассчитатьСуммы(Сумма = 0) Экспорт\nА = 1;\nКонецПроцедуры\n",
        "Процедура РассчитатьСуммы(СУММА = 0) Экспорт\nА = 1;\nКонецПроцедуры\n",
    ] {
        assert_parsed_rename_signature(declaration, false);
    }
}
