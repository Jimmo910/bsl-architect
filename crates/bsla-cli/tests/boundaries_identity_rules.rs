#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Check coordinate order, renames and conditional callers after parsing and matching EDT and BSL.
mod common;
use bsla_core::*;
use common::identity::*;
use std::collections::BTreeMap;

#[test]
fn moved_second_conditional_caller_keeps_its_old_call() {
    let s = settings();
    let first = "Процедура Запуск()\nСообщить(1);\nКонецПроцедуры\n";
    let second = "Процедура Запуск()\nСкрытый.Внутренний();\nКонецПроцедуры\n";
    let base = snapshot(
        &[
            (
                "Клиент",
                &format!("#Если Сервер Тогда\n{first}#Иначе\n{second}#КонецЕсли"),
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let head = snapshot(&[("Клиент", first), ("Обмен", second), ("Скрытый", PRIVATE)], &s);
    assert_no_new_calls(&base, &head);
}

#[test]
fn local_target_rename_keeps_the_old_private_call() {
    let s = settings();
    let old_target = PRIVATE.replace("Внутренний", "РассчитатьСумму");
    let old_caller = "Процедура Запуск()\nСкрытый.РассчитатьСумму();\nКонецПроцедуры";
    let base = snapshot(&[("Клиент", old_caller), ("Скрытый", &old_target)], &s);
    let head = snapshot(
        &[
            ("Клиент", &old_caller.replace("Сумму", "Суммы")),
            ("Скрытый", &old_target.replace("Сумму", "Суммы")),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_added, []);
    assert_eq!(diff.sites_added, []);
    assert_eq!(diff.sites_removed, []);
    // A matched rename adds no declaration. Store its location separately.
    assert_eq!(
        diff.methods_renamed
            .iter()
            .map(|m| (m.method.as_str(), m.line))
            .collect::<Vec<_>>(),
        [("РассчитатьСуммы", 2)]
    );
    assert_eq!(result.findings, []);
}

#[test]
fn local_function_rename_does_not_repeat_old_shape() {
    let s = settings();
    let text = "Функция РассчитатьСумму() Экспорт\nВозврат 1;\nКонецФункции";
    let base = snapshot(&[("ОбменПереопределяемый", text)], &s);
    let head = snapshot(&[("ОбменПереопределяемый", &text.replace("Сумму", "Суммы"))], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_added, []);
    assert_eq!(
        diff.methods_renamed
            .iter()
            .map(|m| m.method.as_str())
            .collect::<Vec<_>>(),
        ["РассчитатьСуммы"]
    );
    assert_eq!(result.findings, []);
}

#[test]
fn renamed_caller_reserves_old_coordinates_before_new_earlier_call() {
    let s = settings();
    let text = "Процедура Запуск()\n\n\n\nСкрытый.Внутренний();\nКонецПроцедуры";
    let base = snapshot(&[("Клиент", text), ("Скрытый", PRIVATE)], &s);
    let head = snapshot(
        &[
            (
                "Клиент",
                "Процедура ЗапуститьОбмен()\nСкрытый.Внутренний();\n\n\nСкрытый.Внутренний();\nКонецПроцедуры",
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(
        diff.sites_added,
        head.edges
            .iter()
            .filter(|e| e.line == 2)
            .cloned()
            .collect::<Vec<_>>()
    );
    assert_eq!(diff.sites_removed, []);
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.sites.clone()))
            .collect::<Vec<_>>(),
        [(
            "api-visibility",
            vec![SiteRef {
                file: "Рабочий/src/CommonModules/Клиент/Module.bsl".into(),
                line: 2
            }]
        )]
    );
}

#[test]
fn second_pass_reconsiders_ambiguous_target_without_losing_first_pass_pair() {
    let s = settings();
    let first = "Процедура Получить() Экспорт\nСообщить(1);\nКонецПроцедуры\n";
    let second = first.replace("(1)", "(2)");
    let third = first.replace("(1)", "(3)");
    let base = snapshot(
        &[
            (
                "А",
                &format!("#Если Сервер Тогда\n{first}#Иначе\n{second}#КонецЕсли"),
            ),
            ("Б", &third),
            (
                "Клиент",
                "Процедура Запуск()\nА.Получить();\nБ.Получить();\nКонецПроцедуры",
            ),
        ],
        &s,
    );
    let head = snapshot(
        &[
            (
                "Общий",
                &format!("#Если Сервер Тогда\n{first}#Иначе\n{third}#КонецЕсли"),
            ),
            ("Узкий", &second),
            (
                "Клиент",
                "Процедура Запуск()\nОбщий.Получить();\nПомощник();\nКонецПроцедуры\nПроцедура Помощник()\nУзкий.Получить();\nКонецПроцедуры",
            ),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_moved.len(), 3);
    assert_eq!(
        diff.sites_added,
        head.edges
            .iter()
            .filter(|e| matches!(&e.to, Target::Internal { method, .. } if method == "Помощник"))
            .cloned()
            .collect::<Vec<_>>()
    );
    assert_eq!(diff.sites_removed, []);
    assert_eq!(result.findings, []);
    let mut reversed = head;
    reversed.edges.reverse();
    assert_eq!(compare(&base, &reversed, &s), (diff, result));
}

#[test]
fn renamed_module_that_becomes_overridable_reports_existing_function() {
    let s = settings();
    let text = "Функция Рассчитать() Экспорт\nВозврат 1;\nКонецФункции";
    let base = snapshot_with_ids(&[("Обмен", text)], &s, &[("Обмен", "same-uuid")]);
    let head = snapshot_with_ids(
        &[("ОбменПереопределяемый", text)],
        &s,
        &[("ОбменПереопределяемый", "same-uuid")],
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_added, []);
    assert_eq!(diff.methods_changed, []);
    assert_eq!(diff.methods_moved, []);
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.sites[0].line))
            .collect::<Vec<_>>(),
        [("overridable-shape", 1)]
    );
}

#[test]
fn conditional_callers_do_not_exchange_calls_at_old_coordinates() {
    let s = settings();
    let base = snapshot(
        &[
            (
                "Клиент",
                "#Если Сервер Тогда\nПроцедура Запуск()\n\n\n\n\nСкрытый.Внутренний();\nКонецПроцедуры\n#Иначе\nПроцедура Запуск()\nКонецПроцедуры\n#КонецЕсли",
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let head = snapshot(
        &[
            (
                "Клиент",
                "#Если Сервер Тогда\nПроцедура Запуск()\nСкрытый.Внутренний();\nКонецПроцедуры\n#Иначе\nПроцедура Запуск()\nСкрытый.Внутренний();\nКонецПроцедуры\n#КонецЕсли",
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(
        diff.sites_added,
        head.edges
            .iter()
            .filter(|e| e.line == 7)
            .cloned()
            .collect::<Vec<_>>()
    );
    assert_eq!(diff.sites_removed, []);
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.sites[0].line))
            .collect::<Vec<_>>(),
        [("api-visibility", 7)]
    );
}

#[test]
fn boundary_report_keeps_source_order_for_two_methods_on_one_line() {
    let s = settings();
    let target = "Процедура Яблоко() Экспорт\nКонецПроцедуры\nПроцедура Апельсин() Экспорт\nКонецПроцедуры";
    let head = snapshot(
        &[
            (
                "ОбменПереопределяемый",
                "Процедура Дополнить() Экспорт\nПечать.Яблоко(); Печать.Апельсин();\nКонецПроцедуры",
            ),
            ("Печать", target),
        ],
        &s,
    );
    let metrics = bsla_graph::metrics(&head, &s, &BTreeMap::new());
    let data = serde_json::to_value(&metrics.boundaries).unwrap();
    assert_eq!(
        data["overridable_dependencies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (c["method"].as_str().unwrap(), c["line"].as_u64().unwrap()))
            .collect::<Vec<_>>(),
        [("Яблоко", 2), ("Апельсин", 2)]
    );
    let mut restored: BoundaryReport = serde_json::from_value(data.clone()).unwrap();
    restored.normalize();
    assert_eq!(serde_json::to_value(restored).unwrap(), data);
    let mut reversed = head;
    reversed.edges.reverse();
    let reordered = bsla_graph::metrics(&reversed, &s, &BTreeMap::new());
    assert_eq!(serde_json::to_value(reordered.boundaries).unwrap(), data);
}

#[test]
fn split_cause_fixture_only_lists_genuinely_new_sites() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-split-cause");
    // With the default ce threshold of 6, growth with a new dependency counts above 3. The head calls
    // four modules.
    let s = bsla_rules::load(&root.join("head"), None).unwrap().settings;
    assert_eq!(s.thresholds.ce, 6);
    let parse = |root: &std::path::Path| {
        let model = bsla_model::load(root, &s);
        let own = bsla_bsl::extract(root, &model, &s);
        assert_eq!(model.unparsed, []);
        assert_eq!(own.unparsed, []);
        let mut snapshot = Snapshot {
            projects: model.projects.clone(),
            object_belongings: model.object_belongings(),
            modules: own.modules,
            edges: own.edges,
            ..Default::default()
        };
        snapshot.normalize();
        snapshot
    };
    let base = parse(&root.join("base"));
    let head = parse(&root.join("head"));
    let (_, result) = compare(&base, &head, &s);
    let expected: serde_json::Value =
        serde_json::from_str(&fs::read_text(root.join("expected.json")).unwrap()).unwrap();
    for entry in expected["findings"].as_array().unwrap() {
        let actual = result
            .findings
            .iter()
            .find(|f| serde_json::to_value(&f.module).unwrap() == entry["module"] && f.rule == "ce")
            .unwrap();
        assert_eq!(
            serde_json::to_value(&actual.sites).unwrap(),
            entry["sites"],
            "{}",
            entry["module"]
        );
    }
    // The base calls the donor twice on lines 2 and 3 and another module on line 4. The split moves the
    // first two targets into separate modules. Of the four head dependencies, only the call on line 5 is
    // genuinely new.
    let mixed = result
        .findings
        .iter()
        .find(|f| {
            f.rule == "ce"
                && f.module
                    .as_ref()
                    .is_some_and(|m| m.0.ends_with("CommonModule.Смешанный"))
        })
        .unwrap();
    assert_eq!((mixed.base_value, mixed.value), (Some(2), Some(4)));
    assert_eq!(
        mixed.sites,
        vec![SiteRef {
            file: "Рабочий/src/CommonModules/Смешанный/Module.bsl".into(),
            line: 5
        }]
    );
}

#[test]
fn renamed_private_method_that_gains_export_is_new() {
    let s = settings();
    let old = PRIVATE
        .replace("Внутренний", "РассчитатьСумму")
        .replace(" Экспорт", "");
    let new = PRIVATE.replace("Внутренний", "РассчитатьСуммы");
    let base = snapshot(&[("Скрытый", &old)], &s);
    let head = snapshot(&[("Скрытый", &new)], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_added, []);
    assert_eq!(
        diff.methods_renamed
            .iter()
            .map(|m| (m.method.as_str(), m.line))
            .collect::<Vec<_>>(),
        [("РассчитатьСуммы", 2)]
    );
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.sites[0].line))
            .collect::<Vec<_>>(),
        [("export-outside-api", 2)]
    );
}

#[test]
fn moved_caller_reserves_old_coordinates_before_new_earlier_call() {
    let s = settings();
    let old = "Процедура Запуск()\n\n\n\nСкрытый.Внутренний();\nКонецПроцедуры";
    let new = "Процедура Запуск()\nСкрытый.Внутренний();\n\n\nСкрытый.Внутренний();\nКонецПроцедуры";
    let base = snapshot(&[("Клиент", old), ("Скрытый", PRIVATE)], &s);
    let head = snapshot(&[("Перенесённый", new), ("Скрытый", PRIVATE)], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(
        diff.sites_added,
        head.edges
            .iter()
            .filter(|e| e.line == 2)
            .cloned()
            .collect::<Vec<_>>()
    );
    assert_eq!(diff.sites_removed, []);
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.sites[0].line))
            .collect::<Vec<_>>(),
        [("api-visibility", 2)]
    );
}

#[test]
fn moved_second_conditional_shape_does_not_mark_the_retained_first() {
    let s = settings();
    let old = "Функция Получить() Экспорт\nВозврат 1;\nКонецФункции\n";
    for (moving, expected) in [
        (
            "Процедура Получить() Экспорт\nСообщить(2);\nКонецПроцедуры\n",
            vec![],
        ),
        (
            "Функция Получить() Экспорт\nВозврат 2;\nКонецФункции\n",
            vec![("overridable-shape", 6)],
        ),
    ] {
        let base = snapshot(
            &[
                (
                    "ОбменПереопределяемый",
                    &format!("#Если Сервер Тогда\n{old}#КонецЕсли"),
                ),
                ("Донор", moving),
            ],
            &s,
        );
        let head = snapshot(
            &[(
                "ОбменПереопределяемый",
                &format!("#Если Сервер Тогда\n{old}#Иначе\n{moving}#КонецЕсли"),
            )],
            &s,
        );
        let (diff, result) = compare(&base, &head, &s);
        assert_eq!(diff.methods_moved.len(), 1);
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
fn moved_old_shape_debt_does_not_cover_the_new_declaration_of_another_branch() {
    let s = settings();
    let old = "Функция Получить() Экспорт\nВозврат 1;\nКонецФункции\n";
    let new = "Функция Получить() Экспорт\nВозврат 2;\nКонецФункции\n";
    let base = snapshot(
        &[
            ("ОбменПереопределяемый", OVERRIDE),
            ("ДонорПереопределяемый", old),
        ],
        &s,
    );
    let head = snapshot(
        &[
            (
                "ОбменПереопределяемый",
                &format!("{OVERRIDE}#Если Сервер Тогда\n{old}#Иначе\n{new}#КонецЕсли"),
            ),
            ("ДонорПереопределяемый", ""),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    let exchange = ModuleKey::new("Рабочий", "CommonModule.ОбменПереопределяемый", None);
    assert_eq!(
        diff.methods_moved
            .iter()
            .map(|m| (m.from.clone(), m.to.clone(), m.line))
            .collect::<Vec<_>>(),
        [(
            ModuleKey::new("Рабочий", "CommonModule.ДонорПереопределяемый", None),
            exchange.clone(),
            4
        )]
    );
    assert_eq!(
        diff.methods_added,
        [MethodRef {
            module: exchange,
            method: "Получить".into(),
            line: 8,
        }]
    );
    // The function on line 4 already violated the shape rule in the overridable donor. Line 8 has no
    // base match. Debt in one conditional branch cannot suppress a finding for the same name in another
    // branch.
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.sites[0].line))
            .collect::<Vec<_>>(),
        [("overridable-shape", 8)]
    );
}
