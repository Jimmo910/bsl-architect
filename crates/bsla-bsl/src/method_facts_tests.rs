use super::*;
use bsla_core::{MethodContext as C, Param, Span, Visibility as V};

fn methods(text: &str) -> ModuleSyntax {
    let lexed = lex(text);
    assert_eq!(lexed.errors, []);
    let syntax = parse_module(text, &lexed);
    assert_eq!(syntax.errors, []);
    syntax
}

#[test]
fn for_loop_repeated_part_starts_at_own_do_keyword() {
    // Count the prefix before the loop keyword in UTF-16 code units.
    for (body, expected) in [
        (
            "Для Каждого С Из К Цикл Работа(); КонецЦикла;",
            vec![(2, 19, 2, 44)],
        ),
        (
            "Для Каждого С\n Из К\n Цикл Работа(); КонецЦикла;",
            vec![(4, 1, 4, 26)],
        ),
        (
            "Для Каждого С Из Объект.Цикл() Цикл КонецЦикла;",
            vec![(2, 31, 2, 46)],
        ),
        (
            "Для Каждого С Из \"Цикл\" // Цикл\n Цикл КонецЦикла;",
            vec![(3, 1, 3, 16)],
        ),
        ("For Each E In C Do Work(); EndDo;", vec![(2, 16, 2, 32)]),
        (
            "Для Сч = 1 По 2 Цикл Для Каждого С Из К Цикл КонецЦикла; КонецЦикла;",
            vec![(2, 16, 2, 67), (2, 40, 2, 55)],
        ),
        ("А=\"😀\"; Для Сч = 1 По 2 Цикл КонецЦикла;", vec![(2, 24, 2, 39)]),
        ("Пока У Цикл КонецЦикла;", vec![(2, 0, 2, 22)]),
        ("While Ready Do EndDo;", vec![(2, 0, 2, 20)]),
        ("Для С = 1 По 2", vec![]),
        ("Для С = 1 По 2 КонецЦикла;", vec![]),
        (
            "Объект.Для(); Объект.Пока(); Объект.Цикл(); Объект.КонецЦикла();",
            vec![],
        ),
    ] {
        let syntax = methods(&format!("Процедура М()\n{body}\nКонецПроцедуры"));
        assert_eq!(
            syntax.methods[0]
                .loops
                .iter()
                .map(|s| (s.start_line, s.start_col, s.end_line, s.end_col))
                .collect::<Vec<_>>(),
            expected,
            "{body}"
        );
    }
}

#[test]
fn for_loop_do_follows_each_preprocessor_path() {
    for (body, expected) in [
        (
            "#Если Клиент Тогда\nДля С = 1 По 2\n#КонецЕсли\nЦикл КонецЦикла;",
            vec![(5, 0, 5, 15)],
        ),
        (
            "#Если Клиент Тогда\nДля С = 1 По 2 Цикл\n#Иначе\nДля Каждого С Из К Цикл\n#КонецЕсли\nКонецЦикла;",
            vec![(3, 15, 7, 10), (5, 19, 7, 10)],
        ),
        (
            "Для С = 1 По 2\n#Если Клиент Тогда\nЦикл\n#Иначе\n Цикл\n#КонецЕсли\nКонецЦикла;",
            vec![(4, 0, 8, 10), (6, 1, 8, 10)],
        ),
        (
            "#Если Клиент Тогда\nДля С = 1 По 2\n#Иначе\nЦикл\n#КонецЕсли\nКонецЦикла;",
            vec![],
        ),
        (
            "Для С = 1 По 2\n#Удаление\nЦикл\n#КонецУдаления\n Цикл КонецЦикла;",
            vec![(6, 1, 6, 16)],
        ),
    ] {
        let syntax = methods(&format!("Процедура М()\n{body}\nКонецПроцедуры"));
        assert_eq!(
            syntax.methods[0]
                .loops
                .iter()
                .map(|s| (s.start_line, s.start_col, s.end_line, s.end_col))
                .collect::<Vec<_>>(),
            expected,
            "{body}"
        );
    }
}

#[test]
fn alternative_loop_starts_and_ends_follow_conditional_branches() {
    for (start, end, first, second) in [
        (
            "Процедура М()",
            "КонецПроцедуры",
            "Для Сч = 1 По 2 Цикл",
            "Пока Готово Цикл",
        ),
        (
            "Procedure M()",
            "EndProcedure",
            "For I = 1 To 2 Do",
            "While Ready Do",
        ),
    ] {
        let text = format!(
            "{start}\n#Если Клиент Тогда\n{first}\n#Иначе\n{second}\n#КонецЕсли\nРабота(); КонецЦикла; Другое();\n{end}"
        );
        let syntax = methods(&text);
        assert_eq!(
            syntax.methods[0].loops,
            [
                Span {
                    start_line: 3,
                    start_col: if first.starts_with("Для") { 16 } else { 15 },
                    end_line: 7,
                    end_col: 20
                },
                Span {
                    start_line: 5,
                    start_col: 0,
                    end_line: 7,
                    end_col: 20
                },
            ]
        );
    }
    let syntax = methods(
        "Процедура М()\nДля Сч = 1 По 2 Цикл\n#Если Клиент Тогда\nПока Готово Цикл\nКонецЦикла;\n#Иначе\nКонецЦикла;\n#КонецЕсли\nКонецЦикла;\nКонецПроцедуры",
    );
    assert_eq!(
        syntax.methods[0].loops,
        [
            Span {
                start_line: 2,
                start_col: 16,
                end_line: 7,
                end_col: 10
            },
            Span {
                start_line: 2,
                start_col: 16,
                end_line: 9,
                end_col: 10
            },
            Span {
                start_line: 4,
                start_col: 0,
                end_line: 5,
                end_col: 10
            },
        ]
    );
}

#[test]
fn invalid_region_names_report_the_directive_without_inventing_a_region() {
    for directive in [
        "#Область // комментарий",
        "#Region",
        "#Область 123",
        "#Region !name",
    ] {
        let text = format!(
            "#Область Public\n{directive}\nПроцедура М()\nКонецПроцедуры\n#КонецОбласти\nПроцедура Н()\nКонецПроцедуры\n#КонецОбласти"
        );
        let syntax = parse_module(&text, &lex(&text));
        assert_eq!(
            syntax
                .errors
                .iter()
                .map(|e| (e.line, e.message.as_str()))
                .collect::<Vec<_>>(),
            [(2, "Expected a region name")]
        );
        assert_eq!(syntax.methods[0].regions, ["Public"]);
        assert_eq!(syntax.methods[1].regions, ["Public"]);
        assert_eq!(syntax.methods[0].visibility, V::Public);
    }
}

#[test]
fn regions_follow_text_across_conditional_branches_and_use_outermost_standard_region() {
    let text = "#оБлАсТь Обертка // хвост\n#Если Сервер Тогда\n#Область пРОГРАММНЫЙиНТЕРФЕЙС\n#Иначе\n#Область Private\n#КонецЕсли\n&НаСервере\nПроцедура Один() Экспорт\nКонецПроцедуры\n#КонецОбласти\n#КонецОбласти\n#КонецОбласти\nПроцедура Два()\nКонецПроцедуры";
    let syntax = methods(text);
    assert_eq!(
        syntax.methods[0].regions,
        ["Обертка", "пРОГРАММНЫЙиНТЕРФЕЙС", "Private"]
    );
    assert_eq!(syntax.methods[0].visibility, V::Public);
    assert_eq!(syntax.methods[1].regions, Vec::<String>::new());
    assert_eq!(syntax.methods[1].visibility, V::None);
}

#[test]
fn english_regions_other_visibility_and_regions_inside_body_do_not_retroactively_change_method() {
    let syntax = methods(
        "#Region Internal\n#Region Public\nProcedure First()\n#Region Inner\n#EndRegion\nEndProcedure\n#EndRegion\n#EndRegion\n#Region EventHandlers\nProcedure Second()\nEndProcedure\n#EndRegion",
    );
    assert_eq!(syntax.methods[0].regions, ["Internal", "Public"]);
    assert_eq!(syntax.methods[0].visibility, V::Internal);
    assert_eq!(syntax.methods[1].regions, ["EventHandlers"]);
    assert_eq!(syntax.methods[1].visibility, V::Other);
}

#[test]
fn regions_in_strings_comments_and_deleted_blocks_are_ignored() {
    let syntax = methods(
        "// #Область Private\n#Удаление\n#Область Private\n#КонецУдаления\nПроцедура М()\nТекст = \"#Область Private\";\nКонецПроцедуры",
    );
    assert_eq!(syntax.methods[0].regions, Vec::<String>::new());
    assert_eq!(syntax.methods[0].visibility, V::None);
}

#[test]
fn unpaired_regions_report_their_lines_and_keep_actual_stack() {
    let text = "#КонецОбласти\n#Область Private\nПроцедура М()\nКонецПроцедуры";
    let syntax = parse_module(text, &lex(text));
    assert_eq!(
        syntax
            .errors
            .iter()
            .map(|e| (e.line, e.message.as_str()))
            .collect::<Vec<_>>(),
        [(1, "unmatched region"), (2, "unmatched region")]
    );
    assert_eq!(syntax.methods[0].regions, ["Private"]);
    assert_eq!(syntax.methods[0].visibility, V::Private);
}

#[test]
fn regions_are_nfc_and_sampled_before_first_annotation() {
    let syntax = methods("#Область И\u{306}мя\n&Вместо(\"М\")\n#КонецОбласти\nПроцедура М()\nКонецПроцедуры");
    assert_eq!(syntax.methods[0].regions, ["Ймя"]);
    assert_eq!(syntax.methods[0].visibility, V::Other);
}

#[test]
fn structured_parameters_keep_names_order_and_normalized_signature_tokens() {
    let text = "Асинх Функция М(Знач Число = - 12.50, Плюс = +3,\n// между параметрами\nСтрока = \"а\"\"б\", Дата = '20261205', Да = ИСТИНА, Нет = Ложь, Пусто = Неопределено, Нуль = NULL, Обязательный) Экспорт\nКонецФункции";
    let syntax = methods(text);
    let m = &syntax.methods[0];
    let names = [
        "Число",
        "Плюс",
        "Строка",
        "Дата",
        "Да",
        "Нет",
        "Пусто",
        "Нуль",
        "Обязательный",
    ];
    assert_eq!(m.params, names);
    let defaults = [
        Some("-\n12.50"),
        Some("+\n3"),
        Some("\"а\"\"б\""),
        Some("'20261205'"),
        Some("истина"),
        Some("ложь"),
        Some("неопределено"),
        Some("null"),
        None,
    ];
    assert_eq!(
        m.parameters,
        names
            .into_iter()
            .zip(defaults)
            .enumerate()
            .map(|(i, (name, default))| Param {
                name: name.into(),
                by_value: i == 0,
                default: default.map(str::to_owned)
            })
            .collect::<Vec<_>>()
    );
    assert_eq!(
        (m.kind.clone(), m.export, m.is_async),
        (bsla_core::MethodKind::Function, true, true)
    );
    let english = methods(
        "Async Function М(Val Число = - 12.50, Плюс = +3, Строка = \"а\"\"б\", Дата = '20261205', Да = True, Нет = False, Пусто = Undefined, Нуль = Null, Обязательный) Export\nEndFunction",
    );
    assert_eq!(english.methods[0].parameters, m.parameters);
    assert_eq!(english.methods[0].signature_hash, m.signature_hash);
    assert_eq!(methods("Процедура М()\nКонецПроцедуры").methods[0].parameters, []);
}

#[test]
fn all_compilation_contexts_in_both_dialects() {
    for (ru, en, expected) in [
        ("НаСервере", "AtServer", C::Server),
        ("НаСервереБезКонтекста", "AtServerNoContext", C::ServerNoContext),
        ("НаКлиенте", "AtClient", C::Client),
        ("НаКлиентеНаСервере", "AtClientAtServer", C::ClientAtServer),
        (
            "НаКлиентеНаСервереБезКонтекста",
            "AtClientAtServerNoContext",
            C::ClientAtServerNoContext,
        ),
    ] {
        for directive in [ru.to_owned(), en.to_uppercase()] {
            let syntax = methods(&format!("&{directive}\nПроцедура М()\nКонецПроцедуры"));
            assert_eq!(syntax.methods[0].context, expected, "{directive}");
        }
    }
    assert_eq!(
        methods("&Вместо(\"М\")\nПроцедура М()\nКонецПроцедуры").methods[0].context,
        C::Unspecified
    );
}

#[test]
fn proceed_requires_a_free_call_in_live_code() {
    for (body, expected) in [
        ("ПродолжитьВызов();", true),
        ("PROCEEDWITHCALL ();", true),
        ("// ПродолжитьВызов();", false),
        ("С = \"ПродолжитьВызов()\";", false),
        ("Объект.ПродолжитьВызов();", false),
        ("П = ПродолжитьВызов;", false),
        ("#Удаление\nПродолжитьВызов();\n#КонецУдаления", false),
    ] {
        let syntax = methods(&format!(
            "&Вместо(\"Типовой\")\nПроцедура М()\n{body}\nКонецПроцедуры"
        ));
        assert_eq!(syntax.methods[0].calls_proceed, expected, "{body}");
    }
}

#[test]
fn every_complexity_construct_and_non_construct_in_both_dialects() {
    for (ru, en, increment) in [
        ("Если А Тогда КонецЕсли;", "If A Then EndIf;", 1),
        (
            "Если А Тогда ИначеЕсли Б Тогда КонецЕсли;",
            "If A Then ElsIf B Then EndIf;",
            2,
        ),
        ("Если А Тогда Иначе КонецЕсли;", "If A Then Else EndIf;", 2),
        ("А = ?(Б, В, Г);", "A = ?(B, C, D);", 1),
        ("Для Сч = 1 По 2 Цикл КонецЦикла;", "For I = 1 To 2 Do EndDo;", 1),
        (
            "Для Каждого Э Из К Цикл КонецЦикла;",
            "For Each E In C Do EndDo;",
            1,
        ),
        ("Пока А Цикл КонецЦикла;", "While A Do EndDo;", 1),
        ("Попытка Исключение КонецПопытки;", "Try Except EndTry;", 1),
        ("Перейти ~Метка; ~Метка:", "Goto ~Label; ~Label:", 1),
        ("А = Б И В;", "A = B And C;", 1),
        ("А = Б ИЛИ В;", "A = B Or C;", 1),
        ("М();", "М();", 1),
        ("Возврат;", "Return;", 0),
        ("Прервать;", "Break;", 0),
        ("Продолжить;", "Continue;", 0),
        ("А = НЕ Б;", "A = Not B;", 0),
        ("#Если Сервер Тогда\n#КонецЕсли", "#If Server Then\n#EndIf", 0),
        ("ЭтотОбъект.М();", "ThisObject.М();", 0),
        ("Новый М();", "New М();", 0),
        ("// Если И ИЛИ М()", "// If And Or М()", 0),
        ("А = \"Если И Или М()\";", "A = \"If And Or М()\";", 0),
        ("#Удаление\nМ();\n#КонецУдаления", "#Delete\nМ();\n#EndDelete", 0),
        ("А = Б И (В ИЛИ Г);", "A = B And (C Or D);", 2),
    ] {
        for body in [ru, en] {
            let syntax = methods(&format!("Процедура М()\n{body}\nКонецПроцедуры"));
            assert_eq!(syntax.methods[0].complexity, 1 + increment, "{body}");
        }
    }
}

#[test]
fn logical_operator_counts_once_at_any_grouping_depth_and_in_call_parentheses() {
    // Each And/Or adds one regardless of grouping depth. BSL LS counts k+1 for k enclosing groups.
    for (ru, en, increment) in [
        ("А = Б И В;", "A = B And C;", 1),
        ("А = (Б И В);", "A = (B And C);", 1),
        ("А = ((Б ИЛИ В));", "A = ((B Or C));", 1),
        ("А = (((Б И В)));", "A = (((B And C)));", 1),
        ("А = (Б ИЛИ В) И (Г ИЛИ Д);", "A = (B Or C) And (D Or E);", 3),
        ("А = Б И (В ИЛИ (Г И Д));", "A = B And (C Or (D And E));", 3),
        ("Ф(Б ИЛИ В);", "F(B Or C);", 1),
        ("Ф(Б, (В И Г));", "F(B, (C And D));", 1),
        ("Ф(Б, Ф(В ИЛИ Г) И Д);", "F(B, F(C Or D) And E);", 2),
        ("А = ?(Б И В, Г, Д);", "A = ?(B And C, D, E);", 2),
    ] {
        for body in [ru, en] {
            let syntax = methods(&format!("Процедура М()\n{body}\nКонецПроцедуры"));
            assert_eq!(syntax.methods[0].complexity, 1 + increment, "{body}");
        }
    }
}

#[test]
fn branches_inside_deleted_block_are_not_counted() {
    // Exclude deleted code from complexity.
    for (ru, en, expected) in [
        // Only one conditional remains outside the block, giving 1 + 1.
        (
            "#Удаление\nЕсли А Тогда\nДля Каждого Э Из К Цикл\nЕсли Б И В Тогда КонецЕсли;\nКонецЦикла;\nКонецЕсли;\n#КонецУдаления\nЕсли Г Тогда КонецЕсли;",
            "#Delete\nIf A Then\nFor Each E In C Do\nIf B And D Then EndIf;\nEndDo;\nEndIf;\n#EndDelete\nIf G Then EndIf;",
            2,
        ),
        // A fully deleted method contributes only its initial unit.
        (
            "#Удаление\nЕсли А Тогда Иначе КонецЕсли;\nПока А ИЛИ Б Цикл КонецЦикла;\n#КонецУдаления",
            "#Delete\nIf A Then Else EndIf;\nWhile A Or B Do EndDo;\n#EndDelete",
            1,
        ),
    ] {
        for body in [ru, en] {
            let syntax = methods(&format!("Процедура М()\n{body}\nКонецПроцедуры"));
            assert_eq!(syntax.methods[0].complexity, expected, "{body}");
        }
    }
}

#[test]
fn branches_inside_inserted_block_are_counted() {
    // Inserted code counts normally. If and For each add one.
    for body in [
        "#Вставка\nЕсли А Тогда\nДля Сч = 1 По 2 Цикл КонецЦикла;\nКонецЕсли;\n#КонецВставки",
        "#Insert\nIf A Then\nFor I = 1 To 2 Do EndDo;\nEndIf;\n#EndInsert",
    ] {
        let syntax = methods(&format!("Процедура М()\n{body}\nКонецПроцедуры"));
        assert_eq!(syntax.methods[0].complexity, 3, "{body}");
    }
}

#[test]
fn change_and_control_method_counts_inserted_code_and_skips_deleted_code() {
    // The extension inserts If and Or (+1 each). Ignore the deleted branch.
    let syntax = methods(
        "&ИзменениеИКонтроль(\"Типовой\")\nПроцедура М()\n#Удаление\nЕсли А Тогда КонецЕсли;\n#КонецУдаления\n#Вставка\nЕсли Б ИЛИ В Тогда КонецЕсли;\n#КонецВставки\nКонецПроцедуры",
    );
    assert_eq!(syntax.methods[0].complexity, 3);
}

#[test]
fn nested_loop_spans_use_utf16_and_exclude_following_call_on_same_line() {
    let syntax = methods(
        "Процедура М()\nДля Сч = 1 По 2 Цикл\n Пока Истина Цикл Работа(); КонецЦикла; Другое();\nКонецЦикла; Еще();\nКонецПроцедуры",
    );
    assert_eq!(
        syntax.methods[0].loops,
        [
            Span {
                start_line: 2,
                start_col: 16,
                end_line: 4,
                end_col: 10
            },
            Span {
                start_line: 3,
                start_col: 1,
                end_line: 3,
                end_col: 38
            },
        ]
    );
    let syntax = methods("Procedure M()\nFor I = 1 To 2 Do Work(); EndDo; Other();\nEndProcedure");
    assert_eq!(
        syntax.methods[0].loops,
        [Span {
            start_line: 2,
            start_col: 15,
            end_line: 2,
            end_col: 31
        }]
    );
}

#[test]
fn documentation_branch_tree_has_complexity_twelve() {
    // The diagnostic example has seven branches, three ternary operators and one Or.
    // https://1c-syntax.github.io/bsl-language-server/diagnostics/CyclomaticComplexity/
    let syntax = methods(
        "Функция Проверить(Имя)\nЕсли Части.Количество() = 2 Тогда\nЕсли Вид = 1 Тогда\nЕсли Найден Тогда Значение = Истина; КонецЕсли;\nИначеЕсли Вид = 2 Тогда\nЕсли Найден Тогда Значение = Истина; КонецЕсли;\nИначе Значение = Ложь; КонецЕсли; КонецЕсли;\nЕсли НЕ Значение Тогда ВызватьИсключение Имя; КонецЕсли;\nА = ?(Условие, Истина, Неопределено);\nБ = ?(Условие, Истина, ?(Другое, Ложь, Неопределено));\nВ = Истина ИЛИ 7; Возврат В;\nКонецФункции",
    );
    assert_eq!(syntax.methods[0].complexity, 12);
}

#[test]
fn parameters_of_conditional_headers_follow_the_same_branch_as_legacy_names() {
    let syntax = methods(
        "Процедура М(\n#Если Сервер Тогда\nЗнач А = -1\n#Иначе\nБ = Истина\n#КонецЕсли\n, В = Ложь)\nКонецПроцедуры",
    );
    assert_eq!(syntax.methods[0].params, ["А", "В"]);
    assert_eq!(
        syntax.methods[0].parameters,
        [
            Param {
                name: "А".into(),
                by_value: true,
                default: Some("-\n1".into())
            },
            Param {
                name: "В".into(),
                by_value: false,
                default: Some("ложь".into())
            }
        ]
    );
}

#[test]
fn loop_columns_count_supplementary_characters_as_two_utf16_units() {
    let syntax = methods("Процедура М()\nА=\"😀\"; Пока Истина Цикл КонецЦикла;\nКонецПроцедуры");
    assert_eq!(
        syntax.methods[0].loops,
        [Span {
            start_line: 2,
            start_col: 8,
            end_line: 2,
            end_col: 35
        }]
    );
}

#[test]
fn region_directives_allow_whitespace_after_hash() {
    let syntax = methods("# Область Public\nПроцедура М()\nКонецПроцедуры\n# КонецОбласти");
    assert_eq!(syntax.methods[0].regions, ["Public"]);
    assert_eq!(syntax.methods[0].visibility, V::Public);
}

macro_rules! complexity_case {
    ($name:ident, $ru:literal, $en:literal, $expected:literal) => {
        #[test]
        fn $name() {
            for body in [$ru, $en] {
                let syntax = methods(&format!("Процедура М()\n{body}\nКонецПроцедуры"));
                assert_eq!(syntax.methods[0].complexity, $expected, "{body}");
            }
        }
    };
}
complexity_case!(complexity_if, "Если А Тогда КонецЕсли", "If A Then EndIf", 2);
complexity_case!(
    complexity_elsif,
    "Если А Тогда ИначеЕсли Б Тогда КонецЕсли",
    "If A Then ElsIf B Then EndIf",
    3
);
complexity_case!(
    complexity_else,
    "Если А Тогда Иначе КонецЕсли",
    "If A Then Else EndIf",
    3
);
complexity_case!(complexity_ternary, "А = ?(Б, В, Г);", "A = ?(B, C, D);", 2);
complexity_case!(
    complexity_for,
    "Для Сч = 1 По 2 Цикл КонецЦикла",
    "For I = 1 To 2 Do EndDo",
    2
);
complexity_case!(
    complexity_foreach,
    "Для Каждого Э Из К Цикл КонецЦикла",
    "For Each E In C Do EndDo",
    2
);
complexity_case!(
    complexity_while,
    "Пока Истина Цикл КонецЦикла",
    "While True Do EndDo",
    2
);
complexity_case!(
    complexity_except,
    "Попытка Исключение КонецПопытки",
    "Try Except EndTry",
    2
);
complexity_case!(complexity_goto, "Перейти ~Конец; ~Конец:", "Goto ~End; ~End:", 2);
complexity_case!(complexity_and, "А = Б И В;", "A = B And C;", 2);
complexity_case!(complexity_or, "А = Б ИЛИ В;", "A = B Or C;", 2);
complexity_case!(complexity_recursive_call, "м();", "м();", 2);
complexity_case!(complexity_ignores_return, "Возврат;", "Return;", 1);
complexity_case!(complexity_ignores_break, "Прервать;", "Break;", 1);
complexity_case!(complexity_ignores_continue, "Продолжить;", "Continue;", 1);
complexity_case!(complexity_ignores_not, "А = НЕ Б;", "A = Not B;", 1);
complexity_case!(
    complexity_ignores_preprocessor_if,
    "#Если Сервер Тогда\n#КонецЕсли",
    "#If Server Then\n#EndIf",
    1
);
