#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Parse EDT and BSL, match revisions and check moves, splits, dependencies and module shape.
mod common;
use bsla_core::*;
use common::identity::*;

#[test]
fn renamed_caller_keeps_all_three_old_violations() {
    assert_no_new_calls(
        &callers("Чужой", CALLER),
        &callers("Чужой", &CALLER.replace("Запуск", "ЗапуститьОбмен")),
    );
}

#[test]
fn extracted_caller_and_shifted_same_line_calls_keep_multiplicity() {
    let base = callers(
        "Чужой",
        &CALLER.replace(
            "Скрытый.Внутренний();",
            "Скрытый.Внутренний(); Скрытый.Внутренний();",
        ),
    );
    let head = callers(
        "Чужой",
        &format!(
            "\n\nПроцедура Запуск() Экспорт\nКонецПроцедуры\n{}",
            CALLER.replace("Запуск", "Вынесено").replace(
                "Скрытый.Внутренний();",
                "Скрытый.Внутренний(); Скрытый.Внутренний();"
            )
        ),
    );
    assert_no_new_calls(&base, &head);
}

#[test]
fn moved_caller_keeps_all_three_old_violations() {
    assert_no_new_calls(&callers("Чужой", CALLER), &callers("Перенесённый", CALLER));
}

#[test]
fn split_caller_keeps_old_calls() {
    let cancel = "Процедура Отменить() Экспорт\nСкрытый.Внутренний();\nКонецПроцедуры\n";
    let retain = "Процедура Провести() Экспорт\nСообщить(1);\nКонецПроцедуры\n";
    let print = "Процедура Напечатать() Экспорт\nСообщить(2);\nКонецПроцедуры\n";
    let s = settings();
    let base = snapshot(
        &[
            ("Продажи", &format!("{retain}{cancel}{print}")),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let head = snapshot(
        &[
            ("Продажи", retain),
            ("ПродажиОтмена", cancel),
            ("ПродажиПечать", print),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let (diff, _) = compare(&base, &head, &s);
    assert_eq!(
        diff.modules_split
            .iter()
            .map(|s| s.into.len())
            .collect::<Vec<_>>(),
        vec![2]
    );
    assert_no_new_calls(&base, &head);

    // The split also extracts a call from the moved method.
    let extracted = snapshot(
        &[
            ("Продажи", retain),
            (
                "ПродажиОтмена",
                "Процедура Отменить() Экспорт\nВынесено();\nКонецПроцедуры\nПроцедура Вынесено()\nСкрытый.Внутренний();\nКонецПроцедуры",
            ),
            ("ПродажиПечать", print),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &extracted, &s);
    // Only the internal call to the new helper is new. The external call already existed.
    assert_eq!(
        diff.sites_added,
        extracted
            .edges
            .iter()
            .filter(|e| e.from_method.as_deref() == Some("Отменить"))
            .cloned()
            .collect::<Vec<_>>()
    );
    assert_eq!(diff.sites_removed, []);
    assert_eq!(result.findings, []);
}

#[test]
fn method_pass_reserves_old_call_for_moved_declaration() {
    let s = settings();
    let moving = "Procedure Move() Export\nСкрытый.Внутренний();\nEndProcedure\n";
    let base = snapshot(
        &[
            (
                "Первый",
                &format!("{moving}Procedure Stay() Export\nMessage(1);\nEndProcedure"),
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let head = snapshot(
        &[
            (
                "Первый",
                "Procedure Stay() Export\nСкрытый.Внутренний();\nEndProcedure",
            ),
            ("Второй", moving),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let (diff, _) = compare(&base, &head, &s);
    assert_eq!(
        diff.sites_added,
        head.edges
            .iter()
            .filter(|e| e.from_method.as_deref() == Some("Stay"))
            .cloned()
            .collect::<Vec<_>>()
    );
    assert_eq!(diff.sites_removed, []);
}

#[test]
fn split_into_existing_module_keeps_its_own_calls_and_donor_calls() {
    let s = settings();
    let base = snapshot(
        &[
            (
                "Донор",
                "Процедура Отменить() Экспорт\nСкрытый.Внутренний();\nКонецПроцедуры\nПроцедура Напечатать() Экспорт\nСкрытый.Внутренний();\nКонецПроцедуры",
            ),
            (
                "Приёмник",
                "Процедура Старый()\nСкрытый.Внутренний();\nКонецПроцедуры",
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let head = snapshot(
        &[
            (
                "Приёмник",
                "Процедура Давний()\nСкрытый.Внутренний();\nКонецПроцедуры\nПроцедура Отменить() Экспорт\nВынесеноОтмена();\nКонецПроцедуры\nПроцедура ВынесеноОтмена()\nСкрытый.Внутренний();\nКонецПроцедуры",
            ),
            (
                "Часть",
                "Процедура Напечатать() Экспорт\nВынесеноПечать();\nКонецПроцедуры\nПроцедура ВынесеноПечать()\nСкрытый.Внутренний();\nКонецПроцедуры",
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(
        diff.modules_split
            .iter()
            .map(|s| s.into.len())
            .collect::<Vec<_>>(),
        vec![2]
    );
    let expected: Vec<_> = head
        .edges
        .iter()
        .filter(
            |e| matches!(&e.to, Target::Internal { module, .. } if Some(module) == e.from_module.as_ref()),
        )
        .cloned()
        .collect();
    assert_eq!(expected.len(), 2);
    assert_eq!(diff.sites_added, expected);
    assert_eq!(diff.sites_removed, []);
    assert_eq!(result.findings, []);
    let mut reversed_base = base.clone();
    let mut reversed_head = head.clone();
    reversed_base.modules.reverse();
    reversed_base.edges.reverse();
    reversed_head.modules.reverse();
    reversed_head.edges.reverse();
    assert_eq!(compare(&reversed_base, &reversed_head, &s), (diff, result));
}

#[test]
fn shared_split_part_keeps_calls_from_every_donor() {
    let s = settings();
    let base = snapshot(
        &[
            (
                "ЯДонор",
                "Процедура ОтменитьПервый() Экспорт\nСкрытый.Внутренний();\nКонецПроцедуры\nПроцедура ПечатьПервого() Экспорт\nСообщить(1);\nКонецПроцедуры",
            ),
            (
                "АДонор",
                "Процедура ОтменитьВторой() Экспорт\nСообщить(2);\nКонецПроцедуры\nПроцедура ПечатьВторого() Экспорт\nСообщить(3);\nКонецПроцедуры",
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let head = snapshot(
        &[
            (
                "ОбщаяЧасть",
                "Процедура ОтменитьПервый() Экспорт\nВынесено();\nКонецПроцедуры\nПроцедура Вынесено()\nСкрытый.Внутренний();\nКонецПроцедуры\nПроцедура ОтменитьВторой() Экспорт\nСообщить(2);\nКонецПроцедуры",
            ),
            (
                "ЧастьПервого",
                "Процедура ПечатьПервого() Экспорт\nСообщить(1);\nКонецПроцедуры",
            ),
            (
                "ЧастьВторого",
                "Процедура ПечатьВторого() Экспорт\nСообщить(3);\nКонецПроцедуры",
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(
        diff.modules_split
            .iter()
            .map(|s| s.into.len())
            .collect::<Vec<_>>(),
        vec![2, 2]
    );
    let expected: Vec<_> = head
        .edges
        .iter()
        .filter(
            |e| matches!(&e.to, Target::Internal { module, .. } if Some(module) == e.from_module.as_ref()),
        )
        .cloned()
        .collect();
    assert_eq!(expected.len(), 1);
    assert_eq!(diff.sites_added, expected);
    assert_eq!(diff.sites_removed, []);
    assert_eq!(result.findings, []);
}

#[test]
fn conditional_target_keeps_all_pairs_when_methods_join_one_module() {
    let s = settings();
    let first = "Процедура Получить() Экспорт\nСообщить(1);\nКонецПроцедуры\n";
    let second = "Процедура Получить() Экспорт\nСообщить(2);\nКонецПроцедуры\n";
    let base = snapshot(
        &[
            ("ПервыйПоставщик", first),
            ("ВторойПоставщик", second),
            (
                "Вызовы",
                "Процедура Первый()\nПервыйПоставщик.Получить();\nКонецПроцедуры\nПроцедура Второй()\nВторойПоставщик.Получить();\nКонецПроцедуры",
            ),
        ],
        &s,
    );
    let head = snapshot(
        &[
            (
                "ОбщийПоставщик",
                &format!("#Если Сервер Тогда\n{first}#Иначе\n{second}#КонецЕсли"),
            ),
            (
                "Вызовы",
                "Процедура Первый()\nОбщийПоставщик.Получить();\nКонецПроцедуры\nПроцедура Второй()\nОбщийПоставщик.Получить();\nКонецПроцедуры",
            ),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_moved.len(), 2);
    assert_eq!(diff.sites_added, []);
    assert_eq!(diff.sites_removed, []);
    assert_eq!(result.findings, []);
    let mut reordered = head.clone();
    reordered.modules.reverse();
    for module in &mut reordered.modules {
        module.methods.reverse();
    }
    reordered.edges.reverse();
    assert_eq!(compare(&base, &reordered, &s), (diff, result));
}

#[test]
fn conditional_callers_keep_positions_when_only_second_branch_gains_a_call() {
    let s = settings();
    let text = "#Если Сервер Тогда\nПроцедура Запуск()\nСкрытый.Внутренний();\nКонецПроцедуры\n#Иначе\nПроцедура Запуск()\nСкрытый.Внутренний();\nКонецПроцедуры\n#КонецЕсли";
    let base = snapshot(&[("Чужой", text), ("Скрытый", PRIVATE)], &s);
    let changed = text.replacen(
        "#Иначе\nПроцедура Запуск()\nСкрытый.Внутренний();",
        "#Иначе\nПроцедура Запуск()\nСкрытый.Внутренний(); Скрытый.Внутренний();",
        1,
    );
    let head = snapshot(&[("Чужой", &changed), ("Скрытый", PRIVATE)], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(
        diff.methods_changed
            .iter()
            .map(|c| (c.base_line, c.line))
            .collect::<Vec<_>>(),
        vec![(6, 6)]
    );
    assert_eq!(
        diff.sites_added,
        head.edges
            .iter()
            .filter(|e| e.line == 7 && e.col > 0)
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
        vec![("api-visibility", 7)]
    );
}

#[test]
fn moved_target_keeps_old_call() {
    let s = settings();
    let base = snapshot(
        &[
            (
                "Чужой",
                "Процедура Запуск()\nСкрытый.Внутренний();\nКонецПроцедуры",
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let head = snapshot(
        &[
            (
                "Чужой",
                "Процедура Запуск()\nСкрытыйРасчёт.Внутренний();\nКонецПроцедуры",
            ),
            ("СкрытыйРасчёт", PRIVATE),
        ],
        &s,
    );
    let (diff, _) = compare(&base, &head, &s);
    assert_eq!(diff.methods_moved.len(), 1);
    assert_no_new_calls(&base, &head);
}

#[test]
fn renamed_target_keeps_old_call() {
    let base = callers("Чужой", CALLER);
    let mut parsed = snapshot(
        &[
            ("Чужой", &CALLER.replace("Скрытый.", "СкрытыйНовый.")),
            ("СкрытыйНовый", PRIVATE),
            ("ОбменПереопределяемый", OVERRIDE),
        ],
        &settings(),
    );
    parsed
        .modules
        .iter_mut()
        .find(|m| m.name == "СкрытыйНовый")
        .unwrap()
        .uuid = Some("Скрытый".into());
    assert_no_new_calls(&base, &parsed);
}

#[test]
fn extra_call_in_moved_method_is_one_new_site() {
    let base = callers("Чужой", CALLER);
    let head = callers(
        "Перенесённый",
        &CALLER.replace(
            "Скрытый.Внутренний();",
            "Скрытый.Внутренний(); Скрытый.Внутренний();",
        ),
    );
    let (diff, result) = compare(&base, &head, &settings());
    let expected = head.edges.iter().find(|e| e.line == 2 && e.col > 0).unwrap();
    assert_eq!(diff.sites_added, vec![expected.clone()]);
    assert_eq!(diff.sites_removed, []);
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| f.rule.as_str())
            .collect::<Vec<_>>(),
        vec!["api-visibility"]
    );
    let (reverse, _) = compare(&head, &base, &settings());
    assert_eq!(reverse.sites_added, []);
    assert_eq!(reverse.sites_removed, vec![expected.clone()]);
}

#[test]
fn same_target_in_unrelated_module_is_added_and_removed() {
    let s = settings();
    let base = snapshot(
        &[
            (
                "Первый",
                "Процедура Запуск()\nСкрытый.Внутренний();\nКонецПроцедуры",
            ),
            ("Второй", "Процедура Другой()\nСообщить(2);\nКонецПроцедуры"),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let head = snapshot(
        &[
            ("Первый", "Процедура Запуск()\nСообщить(1);\nКонецПроцедуры"),
            (
                "Второй",
                "Процедура Другой()\nСкрытый.Внутренний();\nКонецПроцедуры",
            ),
            ("Скрытый", PRIVATE),
        ],
        &s,
    );
    let (diff, _) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, head.edges);
    assert_eq!(diff.sites_removed, base.edges);
}

#[test]
fn dependency_needs_a_new_site_after_move_from_same_family() {
    let base = callers("Обмен", CALLER);
    let head = callers("ОбменПереопределяемый", CALLER);
    let (diff, result) = compare(&base, &head, &settings());
    assert_eq!(diff.edges_added.len(), 1);
    assert_eq!(result.findings, []);
    let head = callers(
        "ОбменПереопределяемый",
        &CALLER.replace(
            "Скрытый.Внутренний();",
            "Скрытый.Внутренний();\nСкрытый.Внутренний();",
        ),
    );
    let (_, result) = compare(&base, &head, &settings());
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| f.rule.as_str())
            .collect::<Vec<_>>(),
        vec!["api-visibility", "overridable-dependency"]
    );
    assert_eq!(
        result.findings[1]
            .sites
            .iter()
            .map(|s| s.line)
            .collect::<Vec<_>>(),
        vec![5]
    );
    assert_eq!(
        result.findings[1].message,
        "Overridable module `ОбменПереопределяемый` now calls `Скрытый` (line 5)."
    );
}

#[test]
fn moved_invalid_shape_appears_in_overridable_module() {
    for text in [
        "Функция Рассчитать() Экспорт\nВозврат 1;\nКонецФункции",
        "Процедура Рассчитать()\nКонецПроцедуры",
    ] {
        let s = settings();
        let base = snapshot(&[("Печать", text), ("ОбменПереопределяемый", OVERRIDE)], &s);
        let head = snapshot(
            &[
                ("Печать", ""),
                ("ОбменПереопределяемый", &format!("{OVERRIDE}{text}")),
            ],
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
            vec![("overridable-shape", 3)]
        );
    }
}

#[test]
fn old_shape_moved_out_of_overridable_and_old_private_export_are_not_new() {
    let s = settings();
    let text = "#Область СлужебныеПроцедурыИФункции\nФункция Рассчитать() Экспорт\nВозврат 1;\nКонецФункции\n#КонецОбласти";
    let base = snapshot(&[("ОбменПереопределяемый", text), ("Печать", "")], &s);
    let head = snapshot(&[("ОбменПереопределяемый", ""), ("Печать", text)], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(
        diff.methods_moved
            .iter()
            .map(|m| m.to_method.as_str())
            .collect::<Vec<_>>(),
        vec!["Рассчитать"]
    );
    assert_eq!(diff.methods_added, []);
    assert_eq!(result.findings, []);
}

#[test]
fn shape_change_only_reports_a_new_violation() {
    let s = settings();
    for (old, new, expected) in [
        (
            "Функция Служебная()\nВозврат 1;\nКонецФункции",
            "Процедура Служебная()\nКонецПроцедуры",
            false,
        ),
        (
            "Процедура Служебная() Экспорт\nКонецПроцедуры",
            "Функция Служебная() Экспорт\nВозврат 1;\nКонецФункции",
            true,
        ),
        (
            "Процедура Служебная() Экспорт\nКонецПроцедуры",
            "Процедура Служебная()\nКонецПроцедуры",
            true,
        ),
        (
            "Функция Служебная()\nВозврат 1;\nКонецФункции",
            "Функция Служебная() Экспорт\nВозврат 2;\nКонецФункции",
            false,
        ),
    ] {
        let base = snapshot(&[("ОбменПереопределяемый", old)], &s);
        let head = snapshot(&[("ОбменПереопределяемый", new)], &s);
        let (_, result) = compare(&base, &head, &s);
        assert_eq!(
            result
                .findings
                .iter()
                .map(|f| f.rule.as_str())
                .collect::<Vec<_>>(),
            if expected {
                vec!["overridable-shape"]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn dependency_uses_first_new_textual_site_and_only_new_places() {
    let s = settings();
    let target = "Процедура Яблоко() Экспорт\nКонецПроцедуры\nПроцедура Апельсин() Экспорт\nКонецПроцедуры\n";
    let base = snapshot(&[("ОбменПереопределяемый", OVERRIDE), ("Печать", target)], &s);
    let head = snapshot(
        &[
            (
                "ОбменПереопределяемый",
                "Процедура Дополнить() Экспорт\nПечать.Яблоко();\nПечать.Апельсин();\nКонецПроцедуры",
            ),
            ("Печать", target),
        ],
        &s,
    );
    let (_, result) = compare(&base, &head, &s);
    assert_eq!(
        result.findings[0].message,
        "Overridable module `ОбменПереопределяемый` now calls `Печать` (line 2)."
    );
    assert_eq!(
        result.findings[0]
            .sites
            .iter()
            .map(|s| s.line)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
}

#[test]
fn external_check_requires_masks_and_no_new_allowed_places() {
    let text = "Процедура Запуск()\nХСлужебный.Получить();\nКонецПроцедуры";
    for (masks, allowed, old, green) in [
        (false, false, false, false),
        (true, true, false, false),
        (true, true, true, true),
        (true, false, true, true),
    ] {
        let mut s = settings();
        if !masks {
            s.boundaries.internal_modules.clear();
        }
        if allowed {
            s.boundaries.allowed = vec!["ХСлужебный".into()];
        }
        let head = snapshot(&[("Чужой", text)], &s);
        let base = if old {
            head.clone()
        } else {
            snapshot(&[("Чужой", "Процедура Запуск()\nКонецПроцедуры")], &s)
        };
        let (_, result) = compare(&base, &head, &s);
        assert_eq!(
            result.checks.iter().any(|c| c.id == "external-internal-api"),
            green,
            "masks={masks}, allowed={allowed}, old={old}"
        );
    }
}
