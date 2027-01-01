use super::*;
use bsla_core::{
    Annotation, Belonging, MdObject, MethodKind, ModuleKey, ModuleKind, ModuleVar, Project, ProjectRole,
    hash, pos::LineIndex,
};

fn parsed(text: &str) -> (LexOutput, ModuleSyntax) {
    let lexed = lex(text);
    assert_eq!(lexed.errors, [], "{text}");
    let syntax = parse_module(text, &lexed);
    assert_eq!(syntax.errors, [], "{text}");
    (lexed, syntax)
}

fn token_pairs(text: &str) -> Vec<(TokenKind, &str)> {
    let output = lex(text);
    assert_eq!(output.errors, []);
    output.tokens.iter().map(|t| (t.kind, t.text(text))).collect()
}

#[test]
fn query_is_one_string_even_with_calls_comments_blank_lines_and_escaped_quotes() {
    let text = "Текст = \"ВЫБРАТЬ\r\n\t|Модуль.Метод( // запрос\r\n// \" комментарий между частями\r\n\r\n  | \"\"Поле\"\"\"; Следующий();";
    let output = lex(text);
    assert_eq!(output.errors, []);
    assert_eq!(
        output.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        [
            TokenKind::Ident,
            TokenKind::Punct(Punct::Equal),
            TokenKind::String,
            TokenKind::Punct(Punct::Semicolon),
            TokenKind::Ident,
            TokenKind::Punct(Punct::LParen),
            TokenKind::Punct(Punct::RParen),
            TokenKind::Punct(Punct::Semicolon),
        ]
    );
    let string = &output.tokens[2];
    assert_eq!(
        string.text(text),
        "\"ВЫБРАТЬ\r\n\t|Модуль.Метод( // запрос\r\n// \" комментарий между частями\r\n\r\n  | \"\"Поле\"\"\""
    );
    assert_eq!(output.tokens[4].text(text), "Следующий");
}

#[test]
fn literals_comments_labels_unicode_numbers_and_operators() {
    use Punct as P;
    use TokenKind as T;
    assert_eq!(
        token_pairs("// \"без строки\n'2024//01' \"а\"\"б\" ~Метка: _Имя2 12.50 3 <= >= <> ? [] + - * / % :"),
        [
            (T::Comment, "// \"без строки"),
            (T::Date, "'2024//01'"),
            (T::String, "\"а\"\"б\""),
            (T::Label, "~Метка:"),
            (T::Ident, "_Имя2"),
            (T::Number, "12.50"),
            (T::Number, "3"),
            (T::Punct(P::LessEqual), "<="),
            (T::Punct(P::GreaterEqual), ">="),
            (T::Punct(P::NotEqual), "<>"),
            (T::Punct(P::Question), "?"),
            (T::Punct(P::LBracket), "["),
            (T::Punct(P::RBracket), "]"),
            (T::Punct(P::Plus), "+"),
            (T::Punct(P::Minus), "-"),
            (T::Punct(P::Star), "*"),
            (T::Punct(P::Slash), "/"),
            (T::Punct(P::Percent), "%"),
            (T::Punct(P::Colon), ":"),
        ]
    );
    assert_eq!(
        token_pairs("Имя.Поле 12.Поле")
            .iter()
            .map(|p| p.0)
            .collect::<Vec<_>>(),
        [
            T::Ident,
            T::Punct(P::Dot),
            T::Ident,
            T::Number,
            T::Punct(P::Dot),
            T::Ident
        ]
    );
}

#[test]
fn all_keywords_have_both_dialects_and_case_is_ignored() {
    use Keyword::*;
    let pairs = [
        ("Процедура", "Procedure", Procedure),
        ("Функция", "Function", Function),
        ("КонецПроцедуры", "EndProcedure", EndProcedure),
        ("КонецФункции", "EndFunction", EndFunction),
        ("Экспорт", "Export", Export),
        ("Перем", "Var", Var),
        ("Новый", "New", New),
        ("Если", "If", If),
        ("Для", "For", For),
        ("Каждого", "Each", Each),
        ("Из", "In", In),
        ("По", "To", To),
        ("Пока", "While", While),
        ("Цикл", "Do", Do),
        ("Попытка", "Try", Try),
        ("Исключение", "Except", Except),
        ("Тогда", "Then", Then),
        ("Иначе", "Else", Else),
        ("ИначеЕсли", "ElsIf", ElsIf),
        ("Возврат", "Return", Return),
        ("Асинх", "Async", Async),
        ("Ждать", "Await", Await),
        ("Знач", "Val", Val),
        ("Выполнить", "Execute", Execute),
        ("Вычислить", "Eval", Eval),
        ("Перейти", "Goto", Goto),
        ("И", "And", And),
        ("Или", "Or", Or),
        ("Не", "Not", Not),
        ("Истина", "True", True),
        ("Ложь", "False", False),
        ("Неопределено", "Undefined", Undefined),
        ("Null", "NULL", Null),
        ("ДобавитьОбработчик", "AddHandler", AddHandler),
        ("УдалитьОбработчик", "RemoveHandler", RemoveHandler),
        ("ВызватьИсключение", "Raise", Raise),
        ("Прервать", "Break", Break),
        ("Продолжить", "Continue", Continue),
        ("КонецЕсли", "EndIf", EndIf),
        ("КонецЦикла", "EndDo", EndDo),
        ("КонецПопытки", "EndTry", EndTry),
    ];
    for (ru, en, keyword) in pairs {
        for spelling in [ru.to_owned(), en.to_owned(), ru.to_uppercase(), en.to_uppercase()] {
            assert_eq!(
                token_pairs(&spelling),
                [(TokenKind::Keyword(keyword), spelling.as_str())]
            );
        }
    }
    assert_eq!(
        token_pairs("Процедура1 Procedure_"),
        [(TokenKind::Ident, "Процедура1"), (TokenKind::Ident, "Procedure_")]
    );
}

#[test]
fn directive_lines_and_deleted_ranges_are_exact_and_nested() {
    use Directive::*;
    let directives = [
        ("Если", "If", If),
        ("ИначеЕсли", "ElsIf", ElsIf),
        ("Иначе", "Else", Else),
        ("КонецЕсли", "EndIf", EndIf),
        ("Область", "Region", Region),
        ("КонецОбласти", "EndRegion", EndRegion),
        ("Вставка", "Insert", Insert),
        ("КонецВставки", "EndInsert", EndInsert),
        ("Использовать", "Use", Use),
        ("Неизвестно", "Unknown", Other),
    ];
    for (ru, en, kind) in directives {
        for word in [ru, en] {
            let text = format!("#{} Условие // \"\rОстаток", word.to_uppercase());
            let output = lex(&text);
            assert_eq!(output.errors, []);
            assert_eq!(output.tokens[0].kind, TokenKind::Preprocessor(kind));
            assert_eq!(output.tokens[0].text(&text), text.split('\r').next().unwrap());
            assert_eq!(output.tokens[1].text(&text), "Остаток");
        }
    }
    let text = "#Удаление\nА();\n#Delete\nБ();\n#EndDelete\n#КонецУдаления\n#Вставка\nВ();\n#КонецВставки";
    let output = lex(text);
    assert_eq!(output.errors, []);
    let range = text.find('\n').unwrap()..text.find("#КонецУдаления").unwrap();
    assert_eq!(output.deleted.as_slice(), std::slice::from_ref(&range));
    assert_eq!(&text[range], "\nА();\n#Delete\nБ();\n#EndDelete\n");
    let names: Vec<_> = output
        .tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Ident && !output.is_deleted(t))
        .map(|t| t.text(text))
        .collect();
    assert_eq!(names, ["В"]);
}

#[test]
fn annotations_are_single_tokens_with_decoded_arguments() {
    let text = "&Вместо (\"Имя\"\"Метода\") &НаСервере &Before(\"M\") &Параметр(Функция(1))";
    let output = lex(text);
    assert_eq!(output.errors, []);
    assert_eq!(output.tokens.len(), 4);
    assert_eq!(
        output
            .tokens
            .iter()
            .map(|t| t.annotation(text))
            .collect::<Vec<_>>(),
        [
            Some(Annotation {
                name: "Вместо".into(),
                argument: Some("Имя\"Метода".into())
            }),
            Some(Annotation {
                name: "НаСервере".into(),
                argument: None
            }),
            Some(Annotation {
                name: "Before".into(),
                argument: Some("M".into())
            }),
            Some(Annotation {
                name: "Параметр".into(),
                argument: Some("Функция(1)".into())
            }),
        ]
    );
    assert_eq!(
        Token {
            kind: TokenKind::Ident,
            start: 0,
            end: 1
        }
        .annotation(text),
        None
    );
}

#[test]
fn russian_structure_params_async_annotations_and_module_initialization() {
    let text = "Перем А, Б Экспорт;\n#Если Сервер Тогда\n&НаСервере\n&ИзменениеИКонтроль(\"Базовый\")\nАсинх Функция Тест(Знач П = \"а,б\",\n#Если Клиент Тогда\n В = '20240101',\n#КонецЕсли\n Последний = Неопределено) Экспорт\n Перем Локальная;\n А = Ждать Получить();\n Возврат Б;\nКонецФункции\n#КонецЕсли\nА = 1;";
    let (lexed, syntax) = parsed(text);
    assert_eq!(
        syntax.module_vars,
        [
            ModuleVar {
                name: "А".into(),
                export: false,
                line: 1
            },
            ModuleVar {
                name: "Б".into(),
                export: true,
                line: 1
            }
        ]
    );
    assert_eq!(syntax.methods.len(), 1);
    let method = &syntax.methods[0];
    assert_eq!(
        (
            &method.name,
            &method.kind,
            method.export,
            method.is_async,
            method.extension_hook
        ),
        (&"Тест".to_owned(), &MethodKind::Function, true, true, true)
    );
    assert_eq!(
        (
            method.line_start,
            method.line_end,
            method.name_line,
            method.name_col
        ),
        (5, 13, 5, 14)
    );
    assert_eq!(method.params, ["П", "В", "Последний"]);
    assert_eq!(
        method.annotations,
        [
            Annotation {
                name: "НаСервере".into(),
                argument: None
            },
            Annotation {
                name: "ИзменениеИКонтроль".into(),
                argument: Some("Базовый".into())
            }
        ]
    );
    assert_eq!(method.module_vars_used, ["А", "Б"]);
    assert_eq!(
        normalized_tokens(text, &lexed, method.body.clone()),
        [
            "перем",
            "локальная",
            ";",
            "а",
            "=",
            "ждать",
            "получить",
            "(",
            ")",
            ";",
            "возврат",
            "б",
            ";"
        ]
    );
    assert_eq!(
        normalized_tokens(text, &lexed, syntax.body.clone().unwrap()),
        ["а", "=", "1", ";"]
    );
}

#[test]
fn english_module_and_all_extension_hooks() {
    let text = "Var State Export;\n#If Server Then\n&AtServer\nAsync Function Fetch(Val Input = Undefined, Flag = True) Export\n Var Other;\n State = Await Request(Input);\n Return State;\nEndFunction\n#EndIf\nProcedure Reset()\n State = False;\nEndProcedure\nReset();";
    let (lexed, syntax) = parsed(text);
    assert_eq!(
        syntax.module_vars,
        [ModuleVar {
            name: "State".into(),
            export: true,
            line: 1
        }]
    );
    assert_eq!(
        syntax
            .methods
            .iter()
            .map(|m| (
                m.name.as_str(),
                m.line_start,
                m.line_end,
                m.export,
                m.is_async,
                m.params.len()
            ))
            .collect::<Vec<_>>(),
        [("Fetch", 4, 8, true, true, 2), ("Reset", 10, 12, false, false, 0)]
    );
    assert_eq!(syntax.methods[0].module_vars_used, ["State"]);
    assert!(!syntax.methods[0].extension_hook);
    assert_eq!(syntax.methods[0].params, ["Input", "Flag"]);
    assert_eq!(syntax.methods[1].params, Vec::<String>::new());
    assert_eq!(
        normalized_tokens(text, &lexed, syntax.body.clone().unwrap()),
        ["reset", "(", ")", ";"]
    );
    for hook in [
        "Перед",
        "После",
        "Вместо",
        "ИзменениеИКонтроль",
        "Before",
        "After",
        "Around",
        "ChangeAndValidate",
    ] {
        let (_, syntax) = parsed(&format!(
            "&{}(\"Базовый\")\nПроцедура П()\nКонецПроцедуры",
            hook.to_uppercase()
        ));
        assert!(syntax.methods[0].extension_hook, "{hook}");
    }
}

#[test]
fn assignments_do_not_shadow_module_variables_but_parameters_and_local_vars_do() {
    let text = "Перем Состояние, Параметр, Локальная, Свойство, НеИспользуется;\nПроцедура П(ПАРАМЕТР)\n#Удаление\nПерем Состояние;\nНеИспользуется = 0;\n#КонецУдаления\nПерем ЛОКАЛЬНАЯ;\nсостояние = 1;\nПараметр = 2; Локальная = 3; Объект.Свойство = 4;\nТекст = \"НеИспользуется\"; // НеИспользуется\nКонецПроцедуры";
    let (_, syntax) = parsed(text);
    assert_eq!(syntax.methods[0].module_vars_used, ["Состояние"]);
}

#[test]
fn deleted_declarations_methods_and_fake_strings_do_not_affect_structure() {
    let text = "#Delete\nПерем Лишняя;\nПроцедура Лишний()\nКонецПроцедуры\n#EndDelete\n#Insert\nПерем А;\n#EndInsert\nПроцедура П()\nТекст = \"Процедура Ложная() КонецПроцедуры\";\n// Функция Ложная()\n#Удаление\nА = 1;\n#КонецУдаления\nКонецПроцедуры";
    let (_, syntax) = parsed(text);
    assert_eq!(
        syntax.module_vars,
        [ModuleVar {
            name: "А".into(),
            export: false,
            line: 7
        }]
    );
    assert_eq!(
        syntax.methods.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
        ["П"]
    );
    assert_eq!(syntax.methods[0].module_vars_used, Vec::<String>::new());
    assert_eq!(syntax.body, None);
}

#[test]
fn hash_uses_exact_normalized_body_and_signature_tokens() {
    let text = "Процедура П(Знач А = 1) Экспорт\n#Область Тело\nА = 1; // комментарий\n#Удаление\nБ = 2;\n#КонецУдаления\n#КонецОбласти\nКонецПроцедуры";
    let (_, syntax) = parsed(text);
    assert_eq!(
        syntax.methods[0].body_hash,
        hash::sha256_hex(&["а", "=", "1", ";"])
    );
    assert_eq!(
        syntax.methods[0].signature_hash,
        hash::sha256_hex(&["процедура", "п", "(", "знач", "а", "=", "1", ")", "экспорт"])
    );
    let (_, reformatted) = parsed("ПРОЦЕДУРА п (знач а=1) ЭКСПОРТ\n а=1;\nКОНЕЦПРОЦЕДУРЫ");
    assert_eq!(syntax.methods[0].body_hash, reformatted.methods[0].body_hash);
    assert_eq!(
        syntax.methods[0].signature_hash,
        reformatted.methods[0].signature_hash
    );
    let (_, changed) = parsed("Процедура П(А = 1) Экспорт\nА = 2;\nКонецПроцедуры");
    assert_ne!(syntax.methods[0].body_hash, changed.methods[0].body_hash);
    assert_ne!(
        syntax.methods[0].signature_hash,
        changed.methods[0].signature_hash
    );
    for header in [
        "Функция П(Знач А = 1) Экспорт",
        "Процедура Д(Знач А = 1) Экспорт",
        "Процедура П(Знач А = 2) Экспорт",
        "Процедура П(Знач А = 1)",
        "Асинх Процедура П(Знач А = 1) Экспорт",
    ] {
        let end = if header.starts_with("Функция") {
            "КонецФункции"
        } else {
            "КонецПроцедуры"
        };
        let (_, variant) = parsed(&format!("{header}\nА = 1;\n{end}"));
        assert_ne!(
            syntax.methods[0].signature_hash, variant.methods[0].signature_hash,
            "{header}"
        );
    }
}

#[test]
fn sketch_uses_low_sha256_bits_of_triples_deduplicates_and_caps_at_32() {
    let (_, empty) = parsed("Процедура П()\nКонецПроцедуры");
    assert_eq!(
        empty.methods[0].body_hash,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(empty.methods[0].body_sketch, Vec::<u32>::new());
    let (_, short) = parsed("Процедура П()\nВозврат;\nКонецПроцедуры");
    assert_eq!(short.methods[0].body_sketch, Vec::<u32>::new());
    let (_, single) = parsed("Процедура П()\nА = 1\nКонецПроцедуры");
    let digest = hash::sha256_hex(&["а", "=", "1"]);
    let expected = u32::from_str_radix(&digest[56..], 16).unwrap();
    assert_eq!(single.methods[0].body_sketch, [expected]);
    let mut body = String::new();
    let mut expected = std::collections::BTreeSet::new();
    let mut tokens = Vec::new();
    for n in 0..50 {
        body.push_str(&format!("А = {n};\n"));
        tokens.extend(["а".to_owned(), "=".into(), n.to_string(), ";".into()]);
    }
    for triple in tokens.windows(3) {
        let digest = hash::sha256_hex(&triple.iter().map(String::as_str).collect::<Vec<_>>());
        expected.insert(u32::from_str_radix(&digest[56..], 16).unwrap());
    }
    let (_, syntax) = parsed(&format!("Процедура П()\n{body}КонецПроцедуры"));
    assert_eq!(
        syntax.methods[0].body_sketch,
        expected.into_iter().take(32).collect::<Vec<_>>()
    );
}

#[test]
fn empty_file_line_endings_bom_eof_and_utf16_positions() {
    let (_, empty) = parsed("");
    assert_eq!(empty, ModuleSyntax::default());
    for newline in ["\n", "\r\n", "\r"] {
        let text =
            format!("// заголовок{newline}Асинх Функция Имя(Знач П){newline}Возврат П;{newline}КонецФункции");
        let (lexed, syntax) = parsed(&text);
        let method = &syntax.methods[0];
        assert_eq!(
            (
                method.line_start,
                method.line_end,
                method.name_line,
                method.name_col
            ),
            (2, 4, 2, 14)
        );
        let token = lexed.tokens.iter().find(|t| t.text(&text) == "Имя").unwrap();
        assert_eq!(token.position(&LineIndex::new(&text)), Some((2, 14)));
        assert_eq!(LineIndex::new(&text).line_count(), 4);
    }
    let (_, bom) = parsed("\u{feff}Процедура П() КонецПроцедуры");
    assert_eq!(bom.methods[0].name, "П");
    let text = "\tПроцедура\u{2003}Имя() КонецПроцедуры";
    let (_, syntax) = parsed(text);
    assert_eq!((syntax.methods[0].name_line, syntax.methods[0].name_col), (1, 11));
    let text = "&Перед(\"😀\") Процедура Имя() КонецПроцедуры";
    let (lexed, syntax) = parsed(text);
    assert_eq!((syntax.methods[0].name_line, syntax.methods[0].name_col), (1, 23));
    let token = lexed.tokens.iter().find(|t| t.text(text) == "Имя").unwrap();
    assert_eq!(token.position(&LineIndex::new(text)), Some((1, 23)));
}

#[test]
fn lexical_errors_have_positions_and_recovery_retains_following_code() {
    let text = "// строка\r  \"незакрытая\rПроцедура П()\rКонецПроцедуры";
    let lexed = lex(text);
    assert_eq!(
        lexed.errors,
        [LexError {
            offset: text.find('"').unwrap(),
            line: 2,
            col: 2,
            message: "Unterminated string literal".into()
        }]
    );
    let syntax = parse_module(text, &lexed);
    assert_eq!(syntax.errors, []);
    assert_eq!(syntax.methods[0].name, "П");
    for (text, message) in [
        ("\"", "Unterminated string literal"),
        ("'20240101", "Unterminated date literal"),
        ("&Вместо(\"Имя\"", "Unclosed annotation argument"),
        ("#Delete\nА();", "Unclosed deletion block"),
        ("#EndDelete", "End of deletion block without a matching start"),
        ("💥", "Unknown BSL character"),
    ] {
        let output = lex(text);
        assert_eq!(output.errors.len(), 1, "{text}");
        assert_eq!(output.errors[0].message, message);
        assert!(
            output
                .tokens
                .iter()
                .all(|t| t.end <= text.len() && t.start < t.end)
        );
    }
}

#[test]
fn unfinished_methods_and_headers_are_reported_and_recovered() {
    let text = "Процедура П()\nА = 1;\n";
    let lexed = lex(text);
    let syntax = parse_module(text, &lexed);
    assert_eq!(syntax.errors.len(), 1);
    assert_eq!(
        (
            syntax.errors[0].offset,
            syntax.errors[0].line,
            syntax.errors[0].col
        ),
        (0, 1, 0)
    );
    assert_eq!(
        (syntax.methods[0].name.as_str(), syntax.methods[0].line_end),
        ("П", 2)
    );
    let text = "Процедура П(\nКонецПроцедуры\nФункция Ф()\nКонецФункции";
    let syntax = parse_module(text, &lex(text));
    assert_eq!(syntax.errors.len(), 1);
    assert_eq!(
        syntax
            .methods
            .iter()
            .map(|m| (m.name.as_str(), m.line_end))
            .collect::<Vec<_>>(),
        [("П", 2), ("Ф", 4)]
    );
    for text in [
        "Процедура",
        "Асинх",
        "Перем ;",
        "КонецФункции",
        "Процедура П() КонецФункции",
        "Процедура П(А,) КонецПроцедуры",
    ] {
        let syntax = parse_module(text, &lex(text));
        assert_eq!(syntax.errors.len(), 1, "{text}");
    }
}

#[test]
fn build_module_preserves_model_and_uses_physical_line_count() {
    let file = bsla_core::ModuleFile {
        implicit_names: vec![],
        key: ModuleKey::new("П", "CommonModule.М", None),
        kind: ModuleKind::CommonModule,
        part: None,
        path: "П/src/CommonModules/М/Module.bsl".into(),
    };
    let object = MdObject {
        project: "П".into(),
        kind: "CommonModule".into(),
        name: "М".into(),
        uuid: "uuid".into(),
        belonging: Belonging::Adopted,
        common: None,
        attributes: vec![],
        module_files: vec![file.clone()],
    };
    let project = Project {
        name: "П".into(),
        role: ProjectRole::Test,
        configuration_name: "Тест".into(),
        uuid: "project".into(),
        is_extension: true,
        name_prefix: Some("П_".into()),
    };
    let text = "Перем А;\rПроцедура П()\rКонецПроцедуры\rП();\r";
    let (lexed, syntax) = parsed(text);
    let module = build_module(&file, &object, &project, text, &lexed, &syntax);
    assert_eq!(
        module,
        bsla_core::Module {
            key: file.key.clone(),
            project: "П".into(),
            role: ProjectRole::Test,
            kind: ModuleKind::CommonModule,
            owner: "CommonModule.М".into(),
            name: "М".into(),
            path: file.path.clone(),
            uuid: Some("uuid".into()),
            belonging: Belonging::Adopted,
            lines: 4,
            methods: vec![syntax.methods[0].method.clone()],
            module_vars: syntax.module_vars.clone(),
            has_body: true,
            ..Default::default()
        }
    );
    let (empty_lexed, empty_syntax) = parsed("");
    let empty = build_module(&file, &object, &project, "", &empty_lexed, &empty_syntax);
    assert_eq!(
        (empty.lines, empty.has_body, empty.methods, empty.module_vars),
        (0, false, vec![], vec![])
    );
    let manager = bsla_core::ModuleFile {
        implicit_names: vec![],
        key: ModuleKey::new("П", "Document.Д", Some("ManagerModule")),
        kind: ModuleKind::ManagerModule,
        part: Some("ManagerModule".into()),
        path: "П/src/Documents/Д/ManagerModule.bsl".into(),
    };
    let object = MdObject {
        kind: "Document".into(),
        name: "Д".into(),
        ..object
    };
    let module = build_module(&manager, &object, &project, "", &empty_lexed, &empty_syntax);
    assert_eq!(
        (
            module.owner.as_str(),
            module.name.as_str(),
            module.part.as_deref()
        ),
        ("Document.Д", "Document.Д/ManagerModule", Some("ManagerModule"))
    );
}

#[test]
fn every_character_prefix_of_conditional_fragments_is_safe() {
    // Short examples of conditional declarations.
    let sources = [
        "Текст = \"ВЫБРАТЬ\n|Документ.ЗаказКлиента.Товары КАК Товары\n|ГДЕ Ссылка = &Ссылка\";",
        "&ИзменениеИКонтроль(\"МаксимальноеКоличествоЗначенийСписка\")\nФункция ПадьЛуг_МаксимальноеКоличествоЗначенийСписка()\n#Удаление\nВозврат 500;\n#КонецУдаления\nКонецФункции",
        "Асинх Процедура КалендарьОткрытие(Элемент)\nРезультат = Ждать Диалог.ОткрытьАсинх();\nКонецПроцедуры",
        "#Если Клиент Тогда\nПроцедура П(Знач А)\n#Иначе\nПроцедура П(А)\n#КонецЕсли\nА();\nКонецПроцедуры",
        "&А('2024//01//01')\nПроцедура П()\n#Если Сервер Тогда\nЭкспорт\n#КонецЕсли\nКонецПроцедуры",
    ];
    for text in sources {
        for end in text
            .char_indices()
            .map(|(at, _)| at)
            .chain(std::iter::once(text.len()))
        {
            let prefix = &text[..end];
            let lexed = lex(prefix);
            let syntax = parse_module(prefix, &lexed);
            assert!(lexed.tokens.iter().all(|t| t.start < t.end
                && t.end <= end
                && prefix.is_char_boundary(t.start)
                && prefix.is_char_boundary(t.end)));
            assert!(
                syntax
                    .methods
                    .iter()
                    .all(|m| m.body.start <= m.body.end && m.body.end <= lexed.tokens.len())
            );
        }
    }
}

#[test]
fn keyword_members_do_not_start_or_end_methods() {
    // Member names can coincide with declaration keywords.
    let text = "Процедура П()\nИмя = КлючЗаписи.Процедура;\nЕсли СтруктураДД.Функция <> \"АБВ\" Тогда\nОбъект.КонецПроцедуры();\nОбъект.Асинх();\nКонецЕсли;\nКонецПроцедуры\nФункция Ф()\nВозврат 1;\nКонецФункции";
    let (_, syntax) = parsed(text);
    assert_eq!(
        syntax
            .methods
            .iter()
            .map(|m| (m.name.as_str(), m.line_start, m.line_end))
            .collect::<Vec<_>>(),
        [("П", 1, 7), ("Ф", 8, 10)]
    );
}

#[test]
fn module_body_ranges_preserve_chains_across_comments_and_exclude_methods() {
    let text = "Модуль // перенос\n.Метод();\nПроцедура П()\nКонецПроцедуры\n#Если Клиент Тогда\nКлюч.Процедура = 1;\n#КонецЕсли";
    let (lexed, syntax) = parsed(text);
    assert_eq!(syntax.methods.len(), 1);
    assert_eq!(syntax.body_ranges.len(), 2);
    assert_eq!(
        normalized_tokens(text, &lexed, syntax.body_ranges[0].clone()),
        ["модуль", ".", "метод", "(", ")", ";"]
    );
    assert_eq!(
        normalized_tokens(text, &lexed, syntax.body_ranges[1].clone()),
        ["ключ", ".", "процедура", "=", "1", ";"]
    );
}

#[test]
fn header_defaults_keep_nested_commas_and_literal_spelling() {
    let text = "Процедура П(Знач А = ?(Истина, 1, 2), Б = \"А\"\"Б,В\", В = '20240101')\nКонецПроцедуры";
    let (_, syntax) = parsed(text);
    assert_eq!(syntax.methods[0].params, ["А", "Б", "В"]);
    assert_eq!(
        syntax.methods[0].signature_hash,
        hash::sha256_hex(&[
            "процедура",
            "п",
            "(",
            "знач",
            "а",
            "=",
            "?",
            "(",
            "истина",
            ",",
            "1",
            ",",
            "2",
            ")",
            ",",
            "б",
            "=",
            "\"А\"\"Б,В\"",
            ",",
            "в",
            "=",
            "'20240101'",
            ")"
        ])
    );
}

#[test]
fn embedded_forms_commands_and_missing_uuids_keep_model_identity() {
    let project = Project {
        name: "П".into(),
        role: ProjectRole::Production,
        configuration_name: "Расширение".into(),
        uuid: "project".into(),
        is_extension: true,
        name_prefix: None,
    };
    let (lexed, syntax) = parsed("");
    for (part_kind, kind) in [
        ("Form", ModuleKind::FormModule),
        ("Command", ModuleKind::CommandModule),
    ] {
        for uuid in ["", "own-uuid"] {
            let part = format!("{part_kind}.Основная");
            let file = bsla_core::ModuleFile {
                implicit_names: vec![],
                key: ModuleKey::new("П", "Document.Заказ", Some(&part)),
                kind: kind.clone(),
                part: Some(part.clone()),
                path: format!("П/src/Documents/Заказ/{part}/Module.bsl"),
            };
            // Built-in object format returned by the parser.
            let object = MdObject {
                project: "П".into(),
                kind: format!("Document.Заказ/{part_kind}"),
                name: "Основная".into(),
                uuid: uuid.into(),
                belonging: Belonging::Own,
                common: None,
                attributes: vec![],
                module_files: vec![file.clone()],
            };
            let module = build_module(&file, &object, &project, "", &lexed, &syntax);
            assert_eq!(module.owner, "Document.Заказ");
            assert_eq!(module.name, format!("Document.Заказ/{part}"));
            assert_eq!(module.part, Some(part));
            assert_eq!(
                module.uuid.as_deref(),
                if uuid.is_empty() { None } else { Some(uuid) }
            );
        }
    }
}

#[test]
fn alternative_headers_share_body_without_unclosed_method_errors() {
    for text in [
        "#Если Клиент Тогда\nПроцедура П(Знач А)\n#Иначе\nПроцедура П(А)\n#КонецЕсли\nРезультат = А;\nКонецПроцедуры",
        "#If Client Then\nProcedure П(Val А)\n#Else\nProcedure П(А)\n#EndIf\nРезультат = А;\nEndProcedure",
    ] {
        let (lexed, syntax) = parsed(text);
        assert_eq!(syntax.errors, []);
        assert_eq!(syntax.methods.len(), 1);
        assert_eq!(syntax.body, None);
        let method = &syntax.methods[0];
        assert_eq!(
            (method.name.as_str(), method.line_start, method.line_end),
            ("П", 2, 7)
        );
        assert_eq!(method.params, ["А"]);
        assert_eq!(
            normalized_tokens(text, &lexed, method.body.clone()),
            ["результат", "=", "а", ";"]
        );
    }
    let (_, separate) = parsed(
        "#Если Клиент Тогда\nПроцедура П()\nА();\nКонецПроцедуры\n#Иначе\nПроцедура П()\nБ();\nКонецПроцедуры\n#КонецЕсли",
    );
    assert_eq!(separate.methods.len(), 2);
    assert_eq!(separate.methods[0].line_end, 4);
    assert_eq!(separate.methods[1].line_end, 8);
    assert_ne!(separate.methods[0].body_hash, separate.methods[1].body_hash);
    let text = "#Если Сервер Тогда\n#Если Клиент Тогда\n&НаКлиенте\nАсинх Функция П(Знач А) Экспорт\n#ИначеЕсли Сервер Тогда\n&НаСервере\nФункция П(А)\n#Иначе\nФункция П()\n#КонецЕсли\nВозврат 1;\nКонецФункции\n#КонецЕсли";
    let (lexed, syntax) = parsed(text);
    assert_eq!(syntax.methods.len(), 1);
    assert_eq!(syntax.body, None);
    assert_eq!(syntax.methods[0].params, ["А"]);
    assert!(syntax.methods[0].is_async);
    assert!(syntax.methods[0].export);
    assert_eq!(syntax.methods[0].annotations[0].name, "НаКлиенте");
    for method in &syntax.methods {
        assert_eq!(method.line_end, 12);
        assert_eq!(
            normalized_tokens(text, &lexed, method.body.clone()),
            ["возврат", "1", ";"]
        );
    }
}

#[test]
fn constructors_do_not_read_module_variables_but_arguments_and_regular_reads_do() {
    for constructor in ["Новый Массив", "Новый Массив()", "New Массив", "New Массив()"]
    {
        let (_, syntax) = parsed(&format!(
            "Перем Массив;\nПроцедура П()\nРезультат = {constructor};\nКонецПроцедуры"
        ));
        assert_eq!(
            syntax.methods[0].module_vars_used,
            Vec::<String>::new(),
            "{constructor}"
        );
    }
    for expression in ["Массив", "Новый Массив(Массив)", "New Массив(Массив)"]
    {
        let (_, syntax) = parsed(&format!(
            "Перем Массив;\nПроцедура П()\nРезультат = {expression};\nКонецПроцедуры"
        ));
        assert_eq!(syntax.methods[0].module_vars_used, ["Массив"], "{expression}");
    }
}

#[test]
fn signature_service_words_are_independent_of_dialect() {
    for (ru, en, end_ru, end_en) in [
        (
            "Процедура П(Знач А) Экспорт",
            "Procedure П(Val А) Export",
            "КонецПроцедуры",
            "EndProcedure",
        ),
        (
            "Асинх Функция П(Знач А = Истина, Б = Неопределено) Экспорт",
            "Async Function П(Val А = True, Б = Undefined) Export",
            "КонецФункции",
            "EndFunction",
        ),
    ] {
        let (_, russian) = parsed(&format!("{ru}\n{end_ru}"));
        let (_, english) = parsed(&format!("{en}\n{end_en}"));
        assert_eq!(
            russian.methods[0].signature_hash,
            english.methods[0].signature_hash
        );
    }
    let (_, ru_literal) = parsed("Процедура П(А = \"Истина\") КонецПроцедуры");
    let (_, en_literal) = parsed("Procedure П(А = \"True\") EndProcedure");
    assert_ne!(
        ru_literal.methods[0].signature_hash,
        en_literal.methods[0].signature_hash
    );
}

#[test]
fn annotation_dates_preserve_comment_markers_and_parentheses() {
    for date in ["'2024//01//01'", "'2024)//01'", "'20240101'"] {
        let text = format!("&А({date}) // настоящий комментарий\nПроцедура П()\nКонецПроцедуры");
        let (lexed, syntax) = parsed(&text);
        assert_eq!(lexed.tokens[0].text(&text), format!("&А({date})"));
        assert_eq!(syntax.methods.len(), 1);
        assert_eq!(syntax.methods[0].name, "П");
        assert_eq!(
            syntax.methods[0].annotations,
            [Annotation {
                name: "А".into(),
                argument: Some(date.into())
            }]
        );
    }
    let text = "&А('2024//01\n)\nПроцедура П() КонецПроцедуры";
    let lexed = lex(text);
    assert_eq!(lexed.errors.len(), 1);
    assert_eq!(lexed.errors[0].message, "Unterminated date literal");
    assert_eq!(parse_module(text, &lexed).methods[0].name, "П");
}

#[test]
fn malformed_parameters_report_missing_names_and_separators_and_keep_methods() {
    for (header, params, at, col, message) in [
        (
            "Процедура П(А Б)",
            vec!["А"],
            "Б",
            14,
            "Expected a comma, a default value or the end of the parameter list",
        ),
        (
            "Процедура П(Знач)",
            vec![],
            ")",
            16,
            "Expected a parameter name after Val",
        ),
        (
            "Процедура П(Знач А, Знач)",
            vec!["А"],
            ")",
            24,
            "Expected a parameter name after Val",
        ),
        (
            "Procedure П(Val)",
            vec![],
            ")",
            15,
            "Expected a parameter name after Val",
        ),
    ] {
        let text = format!("{header}\nКонецПроцедуры\nПроцедура Следующая()\nКонецПроцедуры");
        let lexed = lex(&text);
        let syntax = parse_module(&text, &lexed);
        assert_eq!(syntax.errors.len(), 1, "{header}");
        assert_eq!(syntax.errors[0].offset, text.find(at).unwrap());
        assert_eq!((syntax.errors[0].line, syntax.errors[0].col), (1, col));
        assert_eq!(syntax.errors[0].message, message);
        assert_eq!(
            syntax.methods.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
            ["П", "Следующая"]
        );
        assert_eq!(syntax.methods[0].params, params);
        assert_eq!(syntax.methods[0].line_end, 2);
    }
}

#[test]
fn conditional_header_closures_are_excluded_but_body_conditions_are_hashed() {
    for text in [
        "Процедура П()\n#Если Сервер Тогда\nЭкспорт\n#КонецЕсли\nКонецПроцедуры",
        "Процедура П()\n#Если Сервер Тогда\n#Если Клиент Тогда\nЭкспорт\n#КонецЕсли\n#КонецЕсли\nКонецПроцедуры",
        "Procedure П()\n#If Server Then\nExport\n#EndIf\nEndProcedure",
    ] {
        let (lexed, syntax) = parsed(text);
        assert!(syntax.methods[0].export);
        assert_eq!(
            normalized_tokens(text, &lexed, syntax.methods[0].body.clone()),
            Vec::<String>::new()
        );
        assert_eq!(
            syntax.methods[0].body_hash,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
    let (_, body_condition) = parsed("Процедура П()\n#Если Сервер Тогда\nА();\n#КонецЕсли\nКонецПроцедуры");
    assert_eq!(
        body_condition.methods[0].body_hash,
        hash::sha256_hex(&["#если сервер тогда", "а", "(", ")", ";", "#конецесли"])
    );
}

#[test]
fn conditional_parameter_alternatives_do_not_require_a_comma_between_branches() {
    for text in [
        "Процедура П(\n#Если Клиент Тогда\nЗнач А\n#Иначе\nБ\n#КонецЕсли\n, В)\nКонецПроцедуры",
        "Процедура П(\n#Если Клиент Тогда\nА = ?(Истина, 1, 2)\n#Иначе\nБ = 3\n#КонецЕсли\n, В)\nКонецПроцедуры",
    ] {
        let (_, syntax) = parsed(text);
        assert_eq!(syntax.methods[0].params, ["А", "В"]);
        assert_eq!(syntax.methods[0].line_end, 8);
    }
    let (_, value) =
        parsed("Процедура П(А =\n#Если Клиент Тогда\n1\n#Иначе\n2\n#КонецЕсли\n) КонецПроцедуры");
    assert_eq!(value.methods[0].params, ["А"]);
    assert_eq!(value.methods[0].parameters[0].default.as_deref(), Some("1"));
    assert_eq!(
        value.methods[0].signature_hash,
        hash::sha256_hex(&["процедура", "п", "(", "а", "=", "1", ")"])
    );
}

#[test]
fn directive_hashes_ignore_comments_case_and_spacing() {
    let first = "Процедура П()\n#Если Сервер Тогда\nА();\n#КонецЕсли\nКонецПроцедуры";
    let second =
        "Процедура П()\n#еСлИ   СЕРВЕР\t Тогда // пояснение\nА();\n#кОнЕцЕсЛи // другое\nКонецПроцедуры";
    let (_, a) = parsed(first);
    let (_, b) = parsed(second);
    assert_eq!(a.errors, []);
    assert_eq!(b.errors, []);
    assert_eq!(
        a.methods[0].body_hash,
        hash::sha256_hex(&["#если сервер тогда", "а", "(", ")", ";", "#конецесли"])
    );
    assert_eq!(a.methods[0].body_hash, b.methods[0].body_hash);
    assert_eq!(a.methods[0].body_sketch, b.methods[0].body_sketch);
    assert_eq!(a.methods[0].signature_hash, b.methods[0].signature_hash);
    let (_, changed) = parsed(&first.replace("Сервер", "Клиент"));
    assert_ne!(a.methods[0].body_hash, changed.methods[0].body_hash);
}

#[test]
fn alternative_method_kinds_and_paired_ends_use_first_header() {
    for text in [
        "#Если Сервер Тогда\nПроцедура П2(А) Экспорт\n#Иначе\nФункция П2(Б)\n#КонецЕсли\nСервис.М();\nКонецПроцедуры",
        "#If Server Then\nProcedure П2(А) Export\n#Else\nFunction П2(Б)\n#EndIf\nСервис.М();\n#If Server Then\nEndProcedure\n#Else\nEndFunction\n#EndIf",
    ] {
        let (lexed, syntax) = parsed(text);
        assert_eq!(syntax.errors, []);
        assert_eq!(syntax.methods.len(), 1);
        assert_eq!(syntax.methods[0].kind, MethodKind::Procedure);
        assert_eq!(syntax.methods[0].params, ["А"]);
        assert!(syntax.methods[0].export);
        assert_eq!(syntax.body, None);
        assert_eq!(
            normalized_tokens(text, &lexed, syntax.methods[0].body.clone())
                .iter()
                .filter(|s| *s == "сервис")
                .count(),
            1
        );
    }
}

#[test]
fn parameter_lists_with_branch_commas_keep_only_first_branch() {
    let (_, syntax) =
        parsed("Процедура П(\n#Если Сервер Тогда\nА,\n#Иначе\nБ,\n#КонецЕсли\nВ)\nКонецПроцедуры");
    assert_eq!(syntax.errors, []);
    assert_eq!(syntax.methods[0].params, ["А", "В"]);
    let (_, first) = parsed("Процедура П(А, В)\nКонецПроцедуры");
    assert_eq!(syntax.methods[0].signature_hash, first.methods[0].signature_hash);
}

#[test]
fn hashes_sketches_and_lines_ignore_source_line_endings_and_bom() {
    // Significant tokens stay the same across line endings and BOM variants.
    let text = "Функция Запросить(Знач Текст = \"ВЫБРАТЬ\n|1\") Экспорт\nЗапрос = \"ВЫБРАТЬ\n|Ссылка\n|ИЗ Справочник.Товары\";\nВозврат Сервис.\nВыполнить(\nЗапрос);\nКонецФункции\nПроцедура Проверить()\nЗапросить();\nКонецПроцедуры\n";
    let (_, canonical) = parsed(text);
    assert_eq!(canonical.methods.len(), 2);
    let file = bsla_core::ModuleFile {
        implicit_names: vec![],
        key: ModuleKey::new("П", "CommonModule.М", None),
        kind: ModuleKind::CommonModule,
        part: None,
        path: "П/src/CommonModules/М/Module.bsl".into(),
    };
    let object = MdObject {
        project: "П".into(),
        kind: "CommonModule".into(),
        name: "М".into(),
        uuid: "uuid".into(),
        belonging: Belonging::Own,
        common: None,
        attributes: vec![],
        module_files: vec![file.clone()],
    };
    let project = Project {
        name: "П".into(),
        role: ProjectRole::Production,
        configuration_name: "П".into(),
        uuid: "п".into(),
        is_extension: true,
        name_prefix: None,
    };
    for ending in ["\n", "\r\n", "\r"] {
        for bom in ["", "\u{feff}"] {
            let variant = format!("{bom}{}", text.replace('\n', ending));
            let (lexed, syntax) = parsed(&variant);
            let actual = build_module(&file, &object, &project, &variant, &lexed, &syntax);
            assert_eq!(actual.lines, 12);
            assert_eq!(actual.methods.len(), 2);
            for (a, b) in actual.methods.iter().zip(&canonical.methods) {
                assert_eq!(a.body_hash, b.body_hash);
                assert_eq!(a.signature_hash, b.signature_hash);
                assert_eq!(a.body_sketch, b.body_sketch);
            }
        }
    }
    let (_, changed) = parsed(&text.replace("Ссылка", "Наименование"));
    assert_ne!(canonical.methods[0].body_hash, changed.methods[0].body_hash);
    assert_ne!(canonical.methods[0].body_sketch, changed.methods[0].body_sketch);
    let (_, changed) = parsed(&text.replacen("|1", "|2", 1));
    assert_ne!(
        canonical.methods[0].signature_hash,
        changed.methods[0].signature_hash
    );
}
