#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use bsla_core::*;
use std::path::Path;

struct Fixture {
    dir: tempfile::TempDir,
    model: ProjectModel,
}
impl Fixture {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            model: ProjectModel {
                subsystems: vec![],
                projects: vec![],
                objects: vec![],
                metadata_refs: vec![],
                unparsed: vec![],
            },
        }
    }
    fn add(&mut self, project: &str, kind: ModuleKind, owner: &str, source: &str) {
        if !self.model.projects.iter().any(|p| p.name == project) {
            self.model.projects.push(Project {
                name: project.into(),
                role: if project == "tests" {
                    ProjectRole::Test
                } else {
                    ProjectRole::Production
                },
                configuration_name: project.into(),
                uuid: "id".into(),
                is_extension: true,
                name_prefix: None,
            });
        }
        let (md_kind, name) = owner.split_once('.').unwrap();
        let part = (kind != ModuleKind::CommonModule).then_some(format!("{kind:?}"));
        let path = format!("{project}/{owner}/{}.bsl", part.as_deref().unwrap_or("Module"));
        fs::write_text(self.dir.path().join(&path), source).unwrap();
        self.model.objects.push(MdObject {
            project: project.into(),
            kind: md_kind.into(),
            name: name.into(),
            uuid: owner.into(),
            belonging: Belonging::Own,
            common: None,
            attributes: vec![],
            module_files: vec![ModuleFile {
                implicit_names: vec![],
                key: ModuleKey::new(project, owner, part.as_deref()),
                kind,
                part,
                path,
            }],
        });
    }
    fn run(&self) -> OwnExtraction {
        bsla_bsl::extract(self.dir.path(), &self.model, &Settings::default())
    }
    fn standard(source: &str) -> Self {
        let mut f = Self::new();
        f.add("app", ModuleKind::CommonModule, "CommonModule.Сервис", "Процедура Метод() Экспорт\nКонецПроцедуры\nПроцедура Закрытый()\nКонецПроцедуры\n&Вместо(\"Метод\")\nПроцедура Перехват() Экспорт\nКонецПроцедуры");
        f.add("app", ModuleKind::CommonModule, "CommonModule.Клиент", source);
        f
    }
}
fn targets(result: &OwnExtraction) -> Vec<(CallForm, String, String)> {
    result
        .edges
        .iter()
        .map(|e| match &e.to {
            Target::Internal { module, method } => (e.form.clone(), module.0.clone(), method.clone()),
            Target::External { module, method } => (e.form.clone(), module.clone(), method.clone()),
        })
        .collect()
}
fn internal(form: CallForm, owner: &str, method: &str) -> (CallForm, String, String) {
    (form, format!("app:{owner}"), method.into())
}

#[test]
fn direct_internal_calls_to_extension_hooks_remain_calls() {
    for (annotation, declaration, end, call) in [
        (
            "&После(\"ПриНачалеРаботыСистемы\")",
            "Процедура",
            "КонецПроцедуры",
            "ЭтотОбъект.Перехват",
        ),
        ("&After(\"OnStart\")", "Procedure", "EndProcedure", "Перехват"),
    ] {
        let source = format!(
            "{annotation}\n{declaration} Перехват()\n{end}\n{declaration} Проверить()\n{call}();\n{end}"
        );
        let result = Fixture::standard(&source).run();
        // Explicit calls within the same module create internal edges.
        assert_eq!(
            targets(&result),
            vec![internal(CallForm::Internal, "CommonModule.Клиент", "Перехват")]
        );
        assert_eq!(result.edges[0].from_method.as_deref(), Some("Проверить"));
    }
}

#[test]
fn multiline_comments_and_call_result() {
    let result =
        Fixture::standard("Процедура Тест()\n Сервис // пояснение\n .мЕтОд().Другое();\nКонецПроцедуры")
            .run();
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
    );
    let e = &result.edges[0];
    assert_eq!(
        (e.line, e.col, e.method_line, e.method_col, e.method_end_col),
        (2, 1, 3, 2, 7)
    );
    assert_eq!(e.from_method.as_deref(), Some("Тест"));
}
#[test]
fn comments_strings_queries_new_values_and_property_chains_are_not_calls() {
    let result = Fixture::standard("Процедура Тест()\n// Сервис.Метод(); См. Сервис.Метод\nТекст = \"Сервис.Метод()\";\nЗапрос = Новый Запрос(\"ВЫБРАТЬ\n|Сервис.Метод()\");\nНовый Сервис.Метод();\nСервис.Свойство.Метод();\nХ = Сервис.Метод; Х = Сервис;\nКонецПроцедуры").run();
    assert_eq!(result.edges, vec![]);
    assert_eq!(result.unresolved, vec![]);
}
#[test]
fn local_parameters_declarations_assignments_loops_and_module_vars_shadow() {
    for (prefix, header, body, reason) in [
        ("", "Сервис", "Сервис.Метод();", RejectReason::LocalName),
        ("", "", "Перем Сервис; Сервис.Метод();", RejectReason::LocalName),
        ("", "", "Сервис.Метод(); Сервис = 1;", RejectReason::LocalName),
        (
            "",
            "",
            "Для Каждого Сервис Из Массив Цикл Сервис.Метод(); КонецЦикла;",
            RejectReason::LocalName,
        ),
        (
            "",
            "",
            "Для Сервис = 1 По 2 Цикл Сервис.Метод(); КонецЦикла;",
            RejectReason::LocalName,
        ),
        (
            "Перем Сервис;\n",
            "",
            "Сервис = 1; Сервис.Метод();",
            RejectReason::ModuleVar,
        ),
        (
            "",
            "",
            "Если Истина Тогда Сервис = 1; КонецЕсли; Сервис.Метод();",
            RejectReason::LocalName,
        ),
        (
            "",
            "",
            "~Метка: Сервис = 1; Сервис.Метод();",
            RejectReason::LocalName,
        ),
    ] {
        let result = Fixture::standard(&format!(
            "{prefix}Процедура Тест({header})\n{body}\nКонецПроцедуры"
        ))
        .run();
        assert_eq!(result.edges, vec![], "{body}");
        assert_eq!(
            result
                .rejected
                .iter()
                .map(|r| (&r.receiver, &r.method, &r.reason))
                .collect::<Vec<_>>(),
            vec![(&"Сервис".to_string(), &"Метод".to_string(), &reason)]
        );
        if !prefix.is_empty() {
            assert_eq!(
                result
                    .modules
                    .iter()
                    .find(|m| m.name == "Клиент")
                    .unwrap()
                    .methods[0]
                    .module_vars_used,
                vec!["Сервис"]
            );
        }
    }
}
#[test]
fn assignment_in_condition_is_not_local_but_all_statement_boundaries_are() {
    let result = Fixture::standard(
        "Процедура Тест()\nЕсли Сервис = Неопределено Тогда\nСервис.Метод();\nКонецЕсли;\nКонецПроцедуры",
    )
    .run();
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
    );
    for boundary in ["Иначе", "Цикл", "Попытка", "Исключение"] {
        let result = Fixture::standard(&format!(
            "Процедура Тест()\n{boundary} Сервис = 1; Сервис.Метод();\nКонецПроцедуры"
        ))
        .run();
        assert_eq!(result.edges, vec![]);
        assert_eq!(result.rejected[0].reason, RejectReason::LocalName);
    }
}
#[test]
fn deleted_assignments_do_not_shadow_live_code() {
    let result = Fixture::standard("Процедура Тест()\n#Удаление\nСервис = 0; Сервис.Метод();\n#КонецУдаления\nСервис.Метод();\nКонецПроцедуры").run();
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
    );
    assert_eq!(
        (result.rejected[0].method_line, result.rejected[0].reason.clone()),
        (3, RejectReason::DeletedBlock)
    );
}
#[test]
fn missing_own_method_hook_and_adopted_method() {
    let mut f = Fixture::standard(
        "Процедура Тест()\nСервис.Нет(); Сервис.Перехват(); Сервис.Закрытый();\nКонецПроцедуры",
    );
    let result = f.run();
    assert_eq!(
        targets(&result),
        vec![internal(
            CallForm::CommonModule,
            "CommonModule.Сервис",
            "Закрытый"
        )]
    );
    assert_eq!(
        result
            .unbound_calls
            .iter()
            .map(|c| (c.method.as_str(), c.missing_method))
            .collect::<Vec<_>>(),
        vec![("Нет", true), ("Перехват", true)]
    );
    f.model.objects[0].belonging = Belonging::Adopted;
    assert_eq!(
        targets(&f.run()),
        vec![
            (CallForm::CommonModule, "Сервис".into(), "Нет".into()),
            (CallForm::CommonModule, "Сервис".into(), "Перехват".into()),
            internal(CallForm::CommonModule, "CommonModule.Сервис", "Закрытый")
        ]
    );
}
#[test]
fn internal_this_object_global_and_initialization() {
    let mut f = Fixture::standard(
        "Процедура Тест()\nТест(); ЭтотОбъект.Тест(); ЭтотОбъект.Глобальный(); Глобальный();\nКонецПроцедуры\nСервис.Метод();",
    );
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.ГлобальныйМодуль",
        "Процедура Глобальный() Экспорт\nКонецПроцедуры",
    );
    f.model.objects.last_mut().unwrap().common = Some(CommonModuleProps {
        server: true,
        client_managed: false,
        client_ordinary: false,
        external_connection: false,
        server_call: false,
        global: true,
        privileged: false,
        return_values_reuse: "DontUse".into(),
    });
    let result = f.run();
    assert_eq!(
        targets(&result),
        vec![
            internal(CallForm::Internal, "CommonModule.Клиент", "Тест"),
            internal(CallForm::Internal, "CommonModule.Клиент", "Тест"),
            internal(
                CallForm::GlobalUnqualified,
                "CommonModule.ГлобальныйМодуль",
                "Глобальный"
            ),
            internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")
        ]
    );
    assert_eq!(result.edges.last().unwrap().from_method, None);
}
#[test]
fn managers_custom_platform_and_shadowed_collection() {
    let mut f = Fixture::standard(
        "Процедура Тест()\nДокументы.Заказ.Метод(); Документы.Заказ.СоздатьДокумент();\nСправочники.Нет.НайтиПоКоду(1); Справочники.Нет.Расширение();\nКонецПроцедуры",
    );
    f.add(
        "app",
        ModuleKind::ManagerModule,
        "Document.Заказ",
        "Процедура Метод() Экспорт\nКонецПроцедуры",
    );
    assert_eq!(
        targets(&f.run()),
        vec![
            internal(CallForm::Manager, "Document.Заказ/ManagerModule", "Метод"),
            (CallForm::Manager, "Справочники.Нет".into(), "Расширение".into())
        ]
    );
    let result =
        Fixture::standard("Процедура Тест(Документы)\nДокументы.Заказ.Метод();\nКонецПроцедуры").run();
    assert_eq!(result.edges, vec![]);
    assert_eq!(result.unbound_calls, vec![]);
    assert_eq!(result.rejected[0].receiver, "Документы");
}
#[test]
fn dynamic_accessor_precedes_external_and_tracks_variable_until_end() {
    let result = Fixture::standard("Процедура Тест()\nМ = ОбщегоНазначения.ОбщийМодуль(\"Сервис\");\nМ.Метод(); М = 0; М.Метод();\nОбщегоНазначения.ОбщийМодуль(\"Сервис\").Метод();\nВычислить(\"Сервис.Метод()\"); Выполнить(\"Сервис.Метод()\");\nЗапрос = Новый Запрос; Запрос.Выполнить();\nКонецПроцедуры").run();
    assert_eq!(result.edges, vec![]);
    assert_eq!(
        result
            .unresolved
            .iter()
            .map(|c| (&c.kind, c.literal_module.as_deref()))
            .collect::<Vec<_>>(),
        vec![
            (&UnresolvedKind::CommonModuleAccessor, Some("Сервис")),
            (&UnresolvedKind::CommonModuleAccessor, Some("Сервис")),
            (&UnresolvedKind::Eval, None),
            (&UnresolvedKind::Execute, None)
        ]
    );
    assert_eq!(
        result
            .rejected
            .iter()
            .map(|r| (r.receiver.as_str(), r.reason.clone()))
            .collect::<Vec<_>>(),
        vec![
            ("М", RejectReason::DynamicAccessor),
            ("М", RejectReason::DynamicAccessor),
            ("ОбщегоНазначения.ОбщийМодуль", RejectReason::DynamicAccessor)
        ]
    );
}
#[test]
fn dynamic_accessor_from_settings_and_english_dialect() {
    let mut f = Fixture::standard(
        "Procedure Test()\nCommon.CommonModule(\"Сервис\").Method(); Eval(\"x\"); Execute(\"x\"); New Сервис.Метод();\nСервис.Метод();\nEndProcedure",
    );
    let result = f.run();
    assert_eq!(
        result
            .unresolved
            .iter()
            .map(|c| c.kind.clone())
            .collect::<Vec<_>>(),
        vec![
            UnresolvedKind::CommonModuleAccessor,
            UnresolvedKind::Eval,
            UnresolvedKind::Execute
        ]
    );
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
    );
    f.add("app",ModuleKind::CommonModule,"CommonModule.English","Procedure Run(Catalogs)\nCatalogs.Items.Custom();\n#Delete\nСервис.Метод();\n#EndDelete\nEndProcedure");
    let result = f.run();
    assert_eq!(
        result
            .rejected
            .iter()
            .filter(|r| r.receiver == "Catalogs")
            .map(|r| r.reason.clone())
            .collect::<Vec<_>>(),
        vec![RejectReason::LocalName]
    );
}
#[test]
fn literal_sites_store_text_and_name_literal_starts_at_opening_quote() {
    let f = Fixture::standard(
        "Процедура Тест()\nХ = \"сЕрВиС.мЕтОд\";\nХ = \"тЕсТ\";\nХ = \"Сервис.Нет\";\nХ = \"Сервис.Ме\"\"тод\";\nХ = \"Сервис.Метод\n|\";\nКонецПроцедуры",
    );
    let mut settings = Settings::default();
    for enabled in [false, true] {
        settings.by_name.any_literal = enabled;
        let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
        // Keep the range even without a declaration, but only for a complete name without quotes or line
        // breaks.
        assert_eq!(
            result.literal_sites,
            vec![
                LiteralSite {
                    file: "app/CommonModule.Клиент/Module.bsl".into(),
                    line: 2,
                    col: 4,
                    end_col: 18,
                    text: "сЕрВиС.мЕтОд".into()
                },
                LiteralSite {
                    file: "app/CommonModule.Клиент/Module.bsl".into(),
                    line: 3,
                    col: 4,
                    end_col: 10,
                    text: "тЕсТ".into()
                },
                LiteralSite {
                    file: "app/CommonModule.Клиент/Module.bsl".into(),
                    line: 4,
                    col: 4,
                    end_col: 16,
                    text: "Сервис.Нет".into()
                },
            ]
        );
        if enabled {
            assert_eq!(
                targets(&result),
                vec![internal(CallForm::NameLiteral, "CommonModule.Сервис", "Метод")]
            );
            let edge = &result.edges[0];
            // The literal including quotes spans [4, 18).
            assert_eq!(
                (
                    edge.source.clone(),
                    edge.line,
                    edge.col,
                    edge.method_line,
                    edge.method_col,
                    edge.method_end_col
                ),
                (EdgeSource::Own, 2, 4, 2, 4, 18)
            );
        } else {
            assert_eq!(result.edges, vec![]);
        }
    }
}

#[test]
fn english_name_literal_uses_utf16_columns_after_non_bmp_text() {
    let mut f = Fixture::new();
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.Service",
        "Procedure Method() Export\nEndProcedure",
    );
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.Client",
        "Procedure Test()\nX = \"😀\"; X = \"sERVICE.mETHOD\";\nEndProcedure",
    );
    let mut settings = Settings::default();
    settings.by_name.any_literal = true;
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    // The emoji takes two UTF-16 units, placing the second opening quote in column 14.
    assert_eq!(
        result.literal_sites,
        vec![LiteralSite {
            file: "app/CommonModule.Client/Module.bsl".into(),
            line: 2,
            col: 14,
            end_col: 30,
            text: "sERVICE.mETHOD".into()
        }]
    );
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::NameLiteral, "CommonModule.Service", "Method")]
    );
    let edge = &result.edges[0];
    assert_eq!(
        (
            edge.line,
            edge.col,
            edge.method_line,
            edge.method_col,
            edge.method_end_col
        ),
        (2, 14, 2, 14, 30)
    );
}

#[test]
fn by_name_arguments_properties_notify_literals_and_ranges() {
    let f = Fixture::standard(
        "Процедура Тест()\nДлительныеОперации.ВыполнитьФункцию(Ф(1, 2), \"Сервис.Метод\");\nХ.Процедура = \"Внешний.Метод\";\nНовый ОписаниеОповещения(\"Тест\", ЭтотОбъект);\nНовый ОписаниеОповещения(\"Метод\", Сервис);\nНовый ОписаниеОповещения(\"Метод\", Неопределено);\nХ = \"Сервис.Метод\"; Х = \"Тест\"; Х = \"Сервис.Нет\";\nКонецПроцедуры",
    );
    let mut settings = Settings::default();
    settings.external.modules = vec!["Внешний".into(), "_Модуль2".into()];
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(
        targets(&result),
        vec![
            (
                CallForm::CommonModule,
                "ДлительныеОперации".into(),
                "ВыполнитьФункцию".into()
            ),
            internal(CallForm::NameArgument, "CommonModule.Сервис", "Метод"),
            (CallForm::NameProperty, "Внешний".into(), "Метод".into()),
            internal(CallForm::NotifyDescription, "CommonModule.Клиент", "Тест"),
            internal(CallForm::NotifyDescription, "CommonModule.Сервис", "Метод")
        ]
    );
    assert_eq!(
        result
            .edges
            .iter()
            .map(|e| (e.kind.clone(), e.method_line))
            .collect::<Vec<_>>(),
        vec![
            (EdgeKind::Call, 2),
            (EdgeKind::ByName, 2),
            (EdgeKind::ByName, 3),
            (EdgeKind::ByName, 4),
            (EdgeKind::ByName, 5)
        ]
    );
    assert_eq!(
        result.literal_sites.iter().map(|s| s.line).collect::<Vec<_>>(),
        vec![2, 4, 7, 7, 7]
    );
    let mut settings = Settings::default();
    settings.by_name.any_literal = true;
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(
        result
            .edges
            .iter()
            .filter(|e| e.form == CallForm::NameLiteral)
            .map(|e| e.method_line)
            .collect::<Vec<_>>(),
        vec![7]
    );
}
#[test]
fn by_name_external_and_wrong_argument_or_multiline_are_excluded() {
    let f = Fixture::standard(
        "Процедура Тест()\nФоновыеЗадания.Выполнить(\"Внешний.Метод\");\nФоновыеЗадания.Выполнить(0, \"Сервис.Метод\");\nХ = \"Сервис.Метод\n|\"; Х = \"Нет.Метод\";\nХ.Нет = \"Сервис.Метод\";\nКонецПроцедуры",
    );
    let mut settings = Settings::default();
    settings.external.modules = vec!["Внешний".into(), "_Модуль2".into()];
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(
        targets(&result),
        vec![(CallForm::NameArgument, "Внешний".into(), "Метод".into())]
    );
    let mut settings = Settings::default();
    settings.by_name.properties.clear();
    settings.by_name.functions.clear();
    settings.by_name.any_literal = true;
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(
        targets(&result),
        vec![
            internal(CallForm::NameLiteral, "CommonModule.Сервис", "Метод"),
            internal(CallForm::NameLiteral, "CommonModule.Сервис", "Метод")
        ]
    );
}
#[test]
fn external_confirmation_masks_and_platform_receivers() {
    let mut f = Fixture::new();
    f.add(
        "app",
        ModuleKind::FormModule,
        "Document.А",
        "Процедура Тест()\nБаза.Метод(); Неизвестный.Метод(); Метаданные.Найти();\nКонецПроцедуры",
    );
    f.add(
        "app",
        ModuleKind::CommandModule,
        "Command.Б",
        "Процедура Тест()\nБаза.Метод();\nКонецПроцедуры",
    );
    f.model
        .objects
        .iter_mut()
        .filter(|o| o.module_files[0].kind == ModuleKind::FormModule)
        .for_each(|o| o.belonging = Belonging::Adopted);
    let result = f.run();
    assert_eq!(result.edges.len(), 2);
    assert_eq!(result.unclassified_receivers, 1);
    assert_eq!(
        result
            .unbound_calls
            .iter()
            .map(|c| c.receiver.as_str())
            .collect::<Vec<_>>(),
        vec!["База", "База", "Неизвестный"]
    );
    let mut settings = Settings::default();
    settings.external.modules.push("Неизв*".into());
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(result.edges.len(), 3);
    assert_eq!(result.unclassified_receivers, 0);
}
#[test]
fn project_precedence_tests_to_production_only() {
    let mut f = Fixture::standard("Процедура Тест()\nТестовый.Метод();\nКонецПроцедуры");
    f.add(
        "tests",
        ModuleKind::CommonModule,
        "CommonModule.Тестовый",
        "Процедура Метод() Экспорт\nСервис.Метод();\nКонецПроцедуры",
    );
    let result = f.run();
    assert_eq!(
        targets(&result),
        vec![
            (CallForm::CommonModule, "Тестовый".into(), "Метод".into()),
            internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")
        ]
    );
    f.add(
        "tests",
        ModuleKind::CommonModule,
        "CommonModule.Сервис",
        "Процедура Метод() Экспорт\nКонецПроцедуры",
    );
    let result = f.run();
    assert_eq!(
        targets(&result)[1],
        (
            CallForm::CommonModule,
            "tests:CommonModule.Сервис".into(),
            "Метод".into()
        )
    );
}
#[test]
fn metadata_edges_and_nonexistent_own_target() {
    let mut f = Fixture::standard("");
    for (object, handler) in [
        ("EventSubscription.Событие", "CommonModule.Сервис.Метод"),
        ("ScheduledJob.Задание", "Сервис.Метод"),
        ("Other.Х", "База.Метод"),
        ("Other.Нет", "Сервис.Нет"),
    ] {
        f.model.metadata_refs.push(MetadataRef {
            object: object.into(),
            file: format!("app/{object}.mdo"),
            line: 7,
            handler: handler.into(),
        });
    }
    let result = f.run();
    assert_eq!(result.edges.len(), 3);
    assert_eq!(
        result
            .edges
            .iter()
            .map(|e| (
                e.kind.clone(),
                e.form.clone(),
                e.from_module.clone(),
                e.from_method.clone(),
                e.from_object.as_deref(),
                e.file.as_str(),
                e.line
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                EdgeKind::Metadata,
                CallForm::EventSubscription,
                None,
                None,
                Some("EventSubscription.Событие"),
                "app/EventSubscription.Событие.mdo",
                7
            ),
            (
                EdgeKind::Metadata,
                CallForm::OtherMetadata,
                None,
                None,
                Some("Other.Х"),
                "app/Other.Х.mdo",
                7
            ),
            (
                EdgeKind::Metadata,
                CallForm::ScheduledJob,
                None,
                None,
                Some("ScheduledJob.Задание"),
                "app/ScheduledJob.Задание.mdo",
                7
            )
        ]
    );
}
#[test]
fn recover_errors_missing_file_and_deterministic_input_order() {
    let mut f = Fixture::standard("Процедура Тест()\nСервис.Метод();\nХ = \"не закрыто");
    f.model.objects.push(MdObject {
        project: "app".into(),
        kind: "CommonModule".into(),
        name: "Нет".into(),
        uuid: "".into(),
        belonging: Belonging::Own,
        common: None,
        attributes: vec![],
        module_files: vec![ModuleFile {
            implicit_names: vec![],
            key: ModuleKey::new("app", "CommonModule.Нет", None),
            kind: ModuleKind::CommonModule,
            part: None,
            path: "missing.bsl".into(),
        }],
    });
    let first = f.run();
    assert_eq!(
        targets(&first),
        vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
    );
    assert_eq!(
        first
            .unparsed
            .iter()
            .map(|p| (p.file.as_str(), p.line))
            .collect::<Vec<_>>(),
        vec![
            ("app/CommonModule.Клиент/Module.bsl", Some(1)),
            ("app/CommonModule.Клиент/Module.bsl", Some(3)),
            ("missing.bsl", None)
        ]
    );
    f.model.objects.reverse();
    assert_eq!(first, f.run());
    assert_eq!(
        bsla_bsl::extract(
            Path::new("/nonexistent"),
            &ProjectModel {
                subsystems: vec![],
                projects: vec![],
                objects: vec![],
                metadata_refs: vec![],
                unparsed: vec![]
            },
            &Settings::default()
        )
        .modules,
        vec![]
    );
}

#[test]
fn english_calls_callbacks_globals_managers_and_scope_boundaries() {
    let mut f = Fixture::new();
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.Service",
        "Procedure Run() Export\nEndProcedure",
    );
    f.add(
        "app",
        ModuleKind::ManagerModule,
        "Catalog.Items",
        "Procedure Custom() Export\nEndProcedure",
    );
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.Caller",
        r#"Procedure Test()
Service.Run(); ThisObject.Test(); Catalogs.Items.Custom();
Catalogs.Items.FindByCode(1); Metadata.FindByFullName("x");
New NotifyDescription("Run", Service); New NotifyDescription("Test", ThisObject);
New Service.Run();
EndProcedure
Procedure Shadow()
Try Service = 1; Service.Run(); Except Service.Run(); EndTry;
EndProcedure"#,
    );
    let result = f.run();
    assert_eq!(
        targets(&result),
        vec![
            internal(CallForm::CommonModule, "CommonModule.Service", "Run"),
            internal(CallForm::Internal, "CommonModule.Caller", "Test"),
            internal(CallForm::Manager, "Catalog.Items/ManagerModule", "Custom"),
            internal(CallForm::NotifyDescription, "CommonModule.Service", "Run"),
            internal(CallForm::NotifyDescription, "CommonModule.Caller", "Test")
        ]
    );
    assert_eq!(
        result
            .rejected
            .iter()
            .map(|r| (r.receiver.as_str(), r.reason.clone()))
            .collect::<Vec<_>>(),
        vec![
            ("Service", RejectReason::LocalName),
            ("Service", RejectReason::LocalName)
        ]
    );
}

#[test]
fn configured_unqualified_accessor_and_shadowed_accessor_receiver() {
    let mut f = Fixture::standard("Процедура Тест()\nПолучитьМодуль(\"Сервис\").Метод();\nКонецПроцедуры");
    let mut settings = Settings::default();
    settings.dynamic.module_accessors.push("ПолучитьМодуль".into());
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(result.edges, vec![]);
    assert_eq!(
        (
            result.unresolved[0].accessor.as_deref(),
            result.unresolved[0].literal_module.as_deref()
        ),
        (Some("ПолучитьМодуль"), Some("Сервис"))
    );
    assert_eq!(
        (
            result.rejected[0].receiver.as_str(),
            result.rejected[0].reason.clone()
        ),
        ("ПолучитьМодуль", RejectReason::DynamicAccessor)
    );
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.ОбщегоНазначения",
        "Процедура ОбщийМодуль() Экспорт\nКонецПроцедуры",
    );
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.Локальный",
        "Процедура Тест(ОбщегоНазначения)\nОбщегоНазначения.ОбщийМодуль(\"Сервис\").Метод();\nКонецПроцедуры",
    );
    let result = f.run();
    assert_eq!(result.unresolved, vec![]);
    assert_eq!(
        result
            .rejected
            .iter()
            .map(|r| r.reason.clone())
            .collect::<Vec<_>>(),
        vec![RejectReason::LocalName]
    );
}

#[test]
fn deleted_property_and_constructor_do_not_become_rejected_common_calls() {
    let result = Fixture::standard("Процедура Тест()\n#Удаление\nХ.Сервис.Метод(); Новый Сервис.Метод();\n#КонецУдаления\nКонецПроцедуры").run();
    assert_eq!(result.rejected, vec![]);
    assert_eq!(result.edges, vec![]);
}

#[test]
fn thread_count_and_model_order_do_not_change_result() {
    let mut f = Fixture::standard("Процедура Тест()\nСервис.Метод(); База.Метод();\nКонецПроцедуры");
    f.add(
        "app",
        ModuleKind::FormModule,
        "Document.Форма",
        "Процедура Тест()\nБаза.Метод(); Нет.Метод();\nКонецПроцедуры",
    );
    f.model
        .objects
        .iter_mut()
        .filter(|o| o.module_files[0].kind == ModuleKind::FormModule)
        .for_each(|o| o.belonging = Belonging::Adopted);
    let single = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
        .install(|| f.run());
    f.model.objects.reverse();
    let parallel = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap()
        .install(|| f.run());
    assert_eq!(single, parallel);
    assert_eq!(
        targets(&parallel),
        vec![
            internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод"),
            (CallForm::CommonModule, "База".into(), "Метод".into()),
            (CallForm::CommonModule, "База".into(), "Метод".into())
        ]
    );
    assert_eq!(parallel.unclassified_receivers, 1);
}

#[test]
fn root_project_metadata_and_utf16_literal_ranges() {
    let mut f = Fixture::new();
    f.add(
        ".",
        ModuleKind::CommonModule,
        "CommonModule.Сервис",
        "Процедура Метод() Экспорт\nКонецПроцедуры",
    );
    f.add(
        ".",
        ModuleKind::CommonModule,
        "CommonModule.Клиент",
        "Процедура Тест()\nХ = \"😀\"; Х.Процедура = \"Сервис.Метод\";\nКонецПроцедуры",
    );
    f.model.metadata_refs.push(MetadataRef {
        object: "ScheduledJob.Задание".into(),
        file: "src/ScheduledJobs/Задание/Задание.mdo".into(),
        line: 2,
        handler: "CommonModule.Сервис.Метод".into(),
    });
    let result = f.run();
    assert_eq!(
        result
            .edges
            .iter()
            .map(|e| (e.kind.clone(), e.method_line, e.method_col, e.method_end_col))
            .collect::<Vec<_>>(),
        vec![(EdgeKind::ByName, 2, 24, 38), (EdgeKind::Metadata, 2, 0, 0)]
    );
}

#[test]
fn module_variable_loop_assignment_and_initializer_candidates() {
    let result = Fixture::standard("Перем Сервис;\nПроцедура Тест()\nДля Сервис = 1 По 2 Цикл Сервис.Метод(); КонецЦикла;\nКонецПроцедуры\nСервис.Метод(); База.Метод();").run();
    assert_eq!(
        result
            .rejected
            .iter()
            .map(|r| r.reason.clone())
            .collect::<Vec<_>>(),
        vec![RejectReason::ModuleVar, RejectReason::ModuleVar]
    );
    assert_eq!(
        targets(&result),
        vec![(CallForm::CommonModule, "База".into(), "Метод".into())]
    );
    assert_eq!(result.edges[0].from_method, None);
    assert_eq!(result.unbound_calls[0].from_method, None);
    assert_eq!(
        result
            .modules
            .iter()
            .find(|m| m.name == "Клиент")
            .unwrap()
            .methods[0]
            .module_vars_used,
        vec!["Сервис"]
    );
}

#[test]
fn unknown_free_receiver_in_form_and_missing_own_method_have_different_counts() {
    let mut f = Fixture::new();
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.Сервис",
        "Процедура Метод() Экспорт\nКонецПроцедуры",
    );
    f.add(
        "app",
        ModuleKind::FormModule,
        "Document.А",
        "Процедура Тест()\nСервис.Нет(); Неизвестный.Метод();\nКонецПроцедуры",
    );
    f.model
        .objects
        .iter_mut()
        .filter(|o| o.module_files[0].kind == ModuleKind::FormModule)
        .for_each(|o| o.belonging = Belonging::Adopted);
    let result = f.run();
    assert_eq!(result.edges, vec![]);
    assert_eq!(result.unclassified_receivers, 1);
    assert_eq!(
        result
            .unbound_calls
            .iter()
            .map(|c| (c.receiver.as_str(), c.method.as_str(), c.missing_method))
            .collect::<Vec<_>>(),
        vec![("Сервис", "Нет", true), ("Неизвестный", "Метод", false)]
    );
}

#[test]
fn arbitrary_literals_require_export_and_names_are_folded() {
    let f = Fixture::standard(
        "Процедура Тест()\nХ = \"сЕрВиС.мЕтОд\"; Х = \"Сервис.Закрытый\"; Х = \"Сервис.Перехват\"; Х = \"Сервис.Нет\"; Х = \"Сервис.Метод.Нет\";\nКонецПроцедуры",
    );
    let mut settings = Settings::default();
    settings.by_name.any_literal = true;
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::NameLiteral, "CommonModule.Сервис", "Метод")]
    );
    assert_eq!(
        result
            .literal_sites
            .iter()
            .map(|s| (s.line, s.col))
            .collect::<Vec<_>>(),
        vec![(2, 4), (2, 24), (2, 47), (2, 70)]
    );
}

#[test]
fn unreadable_own_modules_remain_known_for_calls_names_and_metadata() {
    for invalid_utf8 in [true, false] {
        let mut f = Fixture::standard(
            "Процедура Тест()\nСервис.Метод();\nХ.Процедура = \"Сервис.Метод\";\nКонецПроцедуры",
        );
        let file = &mut f.model.objects[0].module_files[0];
        if invalid_utf8 {
            // Write corrupt bytes directly to bypass the UTF-8 helper.
            std::fs::write(fs::extended(f.dir.path().join(&file.path)), [0xff]).unwrap();
        } else {
            file.path = "missing.bsl".into();
        }
        f.model.metadata_refs.push(MetadataRef {
            object: "ScheduledJob.Задание".into(),
            file: "app/src/ScheduledJobs/Задание/Задание.mdo".into(),
            line: 3,
            handler: "CommonModule.Сервис.Метод".into(),
        });
        let result = f.run();
        assert_eq!(result.edges, vec![]);
        assert_eq!(result.unparsed.len(), 1);
        assert_eq!(result.unparsed[0].file, f.model.objects[0].module_files[0].path);
        assert_eq!(result.unparsed[0].line, None);
        assert_eq!(result.unclassified_receivers, 0);
        assert_eq!(result.unbound_calls.len(), 1);
        assert_eq!(
            (
                &*result.unbound_calls[0].receiver,
                &*result.unbound_calls[0].method,
                result.unbound_calls[0].missing_method
            ),
            ("Сервис", "Метод", true)
        );
        assert_eq!(
            result.modules.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
            vec!["Клиент", "Сервис"]
        );
        assert_eq!(
            result.literal_sites.iter().map(|s| s.line).collect::<Vec<_>>(),
            vec![3]
        );
    }
}

#[test]
fn name_property_requires_statement_assignment_and_complete_literal_value() {
    let result = Fixture::standard(
        r#"Процедура Тест()
Если Х.Процедура = "Сервис.Метод" Тогда КонецЕсли;
Пока Х.Процедура = "Сервис.Метод" Цикл Прервать; КонецЦикла;
Х.Процедура = "Сервис.Метод" + Суффикс;
Х.Процедура = "Сервис.Метод"[0];
Сравнить(Х.Процедура = "Сервис.Метод");
Х.Процедура = "Сервис.Метод";
Если Истина Тогда Х.Обработчик.Процедура = "Сервис.Метод" КонецЕсли;
Х.Процедура = "Сервис.Метод"
КонецПроцедуры"#,
    )
    .run();
    assert_eq!(
        result
            .edges
            .iter()
            .map(|e| (e.form.clone(), e.method_line, e.to.clone()))
            .collect::<Vec<_>>(),
        [7, 8, 9].map(|line| (
            CallForm::NameProperty,
            line,
            Target::Internal {
                module: ModuleKey::new("app", "CommonModule.Сервис", None),
                method: "Метод".into()
            }
        ))
    );
}

#[test]
fn configured_name_argument_respects_receiver_shadowing_and_constructors() {
    let result = Fixture::standard(
        r#"Перем ФоновыеЗадания;
Процедура Тест(ДлительныеОперации)
ДлительныеОперации.ВыполнитьФункцию(0, "Сервис.Метод");
ФоновыеЗадания.Выполнить("Сервис.Метод");
Новый ДлительныеОперации.ВыполнитьФункцию(0, "Сервис.Метод");
КонецПроцедуры
Процедура Локальный()
ДлительныеОперации = 0;
ДлительныеОперации.ВыполнитьФункцию(0, "Сервис.Метод");
КонецПроцедуры"#,
    )
    .run();
    assert_eq!(result.edges, vec![]);
    let f = Fixture::standard(
        r#"Процедура Тест()
Новый ФункцияПоИмени("Сервис.Метод");
ФункцияПоИмени("Сервис.Метод");
КонецПроцедуры"#,
    );
    let mut settings = Settings::default();
    settings.by_name.functions.push(ByNameFunction {
        function: "ФункцияПоИмени".into(),
        argument: 0,
    });
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::NameArgument, "CommonModule.Сервис", "Метод")]
    );
    assert_eq!(result.edges[0].method_line, 3);
}

#[test]
fn external_by_name_requires_two_complete_identifiers() {
    for value in [
        "Версия 1.0",
        ".",
        "Модуль.",
        ".Метод",
        "1Модуль.Метод",
        "Модуль.0",
        "Модуль.Метод.Х",
        " Модуль.Метод",
        "Модуль.Метод()",
        "Модуль.Метод ",
    ] {
        let result = Fixture::standard(&format!("Процедура Тест()\nХ.Процедура = \"{value}\";\nФоновыеЗадания.Выполнить(\"{value}\");\nКонецПроцедуры")).run();
        assert_eq!(result.edges, vec![], "{value}");
    }
    let f = Fixture::standard("Процедура Тест()\nХ.Процедура = \"_Модуль2._Метод3\";\nКонецПроцедуры");
    let mut settings = Settings::default();
    settings.external.modules = vec!["_Модуль2".into()];
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(
        targets(&result),
        vec![(CallForm::NameProperty, "_Модуль2".into(), "_Метод3".into())]
    );
}

#[test]
fn qualified_literal_sites_need_a_common_module_but_no_method_declaration() {
    let mut f = Fixture::standard(
        "Процедура Тест()\nХ = \"Сервис.БазовыйМетод\"; Х = \"Сервис.Закрытый\"; Х = \"Нет.Метод\"; Х = \"Сервис.0\"; Х = \"Сервис.\";\nКонецПроцедуры",
    );
    f.model.objects[0].belonging = Belonging::Adopted;
    let mut settings = Settings::default();
    settings.by_name.any_literal = true;
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(result.edges, vec![]);
    assert_eq!(
        result
            .literal_sites
            .iter()
            .map(|s| (s.line, s.col))
            .collect::<Vec<_>>(),
        vec![(2, 4), (2, 31)]
    );
}

#[test]
fn dynamic_variable_requires_the_whole_assigned_expression() {
    for rhs in [
        "ОбщегоНазначения.ОбщийМодуль(\"Сервис\")",
        "(ОбщегоНазначения.ОбщийМодуль(\"Сервис\"))",
        "((ОбщегоНазначения.ОбщийМодуль(\"Сервис\")))",
    ] {
        let result = Fixture::standard(&format!(
            "Процедура Тест()\nМ = {rhs};\nМ.Пуск(); М = 0; М.Пуск();\nКонецПроцедуры"
        ))
        .run();
        assert_eq!(result.edges, vec![]);
        assert_eq!(
            result
                .unresolved
                .iter()
                .map(|c| c.kind.clone())
                .collect::<Vec<_>>(),
            vec![UnresolvedKind::CommonModuleAccessor]
        );
        assert_eq!(
            result
                .rejected
                .iter()
                .map(|r| (&*r.receiver, &*r.method, r.reason.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("М", "Пуск", RejectReason::DynamicAccessor),
                ("М", "Пуск", RejectReason::DynamicAccessor)
            ]
        );
    }
    for rhs in [
        "ОбщегоНазначения.ОбщийМодуль(\"Сервис\").Создать()",
        "(ОбщегоНазначения.ОбщийМодуль(\"Сервис\")).Создать()",
        "ОбщегоНазначения.ОбщийМодуль(\"Сервис\") + Другое",
        "(ОбщегоНазначения.ОбщийМодуль(\"Сервис\") + Другое)",
    ] {
        let result = Fixture::standard(&format!(
            "Процедура Тест()\nМ = {rhs};\nМ.Пуск();\nКонецПроцедуры"
        ))
        .run();
        assert_eq!(result.unresolved.len(), 1);
        assert_eq!(
            result.rejected.iter().filter(|r| r.receiver == "М").count(),
            0,
            "{rhs}"
        );
    }
}

#[test]
fn externally_confirmed_call_keeps_active_method_coordinates_across_deleted_block() {
    let mut f = Fixture::standard("Процедура Тест()\nБаза.Подтверждение();\nКонецПроцедуры");
    f.add(
        "app",
        ModuleKind::FormModule,
        "Document.Форма",
        "Процедура Тест()\nБаза\n#Удаление\n.Старый()\n#КонецУдаления\n.НовыйМетод();\nКонецПроцедуры",
    );
    let result = f.run();
    assert_eq!(
        result
            .edges
            .iter()
            .map(|e| (
                e.line,
                e.col,
                e.method_line,
                e.method_col,
                e.method_end_col,
                e.to.clone()
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                2,
                0,
                2,
                5,
                18,
                Target::External {
                    module: "База".into(),
                    method: "Подтверждение".into()
                }
            ),
            (
                2,
                0,
                6,
                1,
                11,
                Target::External {
                    module: "База".into(),
                    method: "НовыйМетод".into()
                }
            ),
        ]
    );
    assert_eq!(result.unclassified_receivers, 0);
}

#[test]
fn global_export_lookup_checks_all_conditional_declarations() {
    for declarations in [
        "#Если Сервер Тогда\nПроцедура Пуск() Экспорт\nКонецПроцедуры\n#Иначе\nПроцедура Пуск()\nКонецПроцедуры\n#КонецЕсли",
        "#Если Сервер Тогда\nПроцедура Пуск()\nКонецПроцедуры\n#Иначе\nПроцедура Пуск() Экспорт\nКонецПроцедуры\n#КонецЕсли",
    ] {
        let mut f = Fixture::standard("Процедура Тест()\nПуск();\nКонецПроцедуры");
        f.add(
            "app",
            ModuleKind::CommonModule,
            "CommonModule.Глобальный",
            declarations,
        );
        f.model.objects.last_mut().unwrap().common = Some(CommonModuleProps {
            server: true,
            client_managed: false,
            client_ordinary: false,
            external_connection: false,
            server_call: false,
            global: true,
            privileged: false,
            return_values_reuse: "DontUse".into(),
        });
        assert_eq!(
            targets(&f.run()),
            vec![internal(
                CallForm::GlobalUnqualified,
                "CommonModule.Глобальный",
                "Пуск"
            )]
        );
    }
}

#[test]
fn shared_conditional_body_counts_physical_calls_and_preserves_same_line_multiplicity() {
    let mut f = Fixture::new();
    f.add("app", ModuleKind::FormModule, "Document.Форма", "#Если Клиент Тогда\nПроцедура П(Знач А)\n#Иначе\nПроцедура П(А)\n#КонецЕсли\nВыполнить(\"Код\"); Выполнить(\"Код\");\nСвободный.М(); Свободный.М();\nКонецПроцедуры");
    f.model
        .objects
        .iter_mut()
        .filter(|o| o.module_files[0].kind == ModuleKind::FormModule)
        .for_each(|o| o.belonging = Belonging::Adopted);
    let result = f.run();
    assert_eq!(
        result
            .unresolved
            .iter()
            .map(|c| (c.kind.clone(), c.method.as_deref(), c.line))
            .collect::<Vec<_>>(),
        vec![
            (UnresolvedKind::Execute, Some("П"), 6),
            (UnresolvedKind::Execute, Some("П"), 6)
        ]
    );
    assert_eq!(result.unclassified_receivers, 2);
    assert_eq!(
        result
            .unbound_calls
            .iter()
            .map(|c| (&*c.receiver, &*c.method, c.line, c.col))
            .collect::<Vec<_>>(),
        vec![("Свободный", "М", 7, 0), ("Свободный", "М", 7, 15)]
    );
    // Alternate headers with different names still yield one physical call.
    let file = f.dir.path().join(&f.model.objects[0].module_files[0].path);
    let source = fs::read_text(&file).unwrap().replace("П(А)", "Другой(А)");
    fs::write_text(&file, &source).unwrap();
    let alternative = f.run();
    assert_eq!(alternative.unresolved, result.unresolved);
    assert_eq!(alternative.unclassified_receivers, 2);
}

#[test]
fn metadata_selects_deepest_project_and_uses_root_only_as_fallback() {
    let mut f = Fixture::new();
    for project in ["A/B", "A", "."] {
        f.add(
            project,
            ModuleKind::CommonModule,
            "CommonModule.Сервис",
            "Процедура Метод() Экспорт\nКонецПроцедуры",
        );
    }
    for project in ["A/B", "A", "C"] {
        f.model.metadata_refs.push(MetadataRef {
            object: "ScheduledJob.Задание".into(),
            file: format!("{project}/src/ScheduledJobs/Задание/Задание.mdo"),
            line: 2,
            handler: "CommonModule.Сервис.Метод".into(),
        });
    }
    let result = f.run();
    assert_eq!(
        result
            .edges
            .iter()
            .map(|e| (&*e.file, e.to.clone()))
            .collect::<Vec<_>>(),
        ["A/B", "A", "C"]
            .map(|project| (
                format!("{project}/src/ScheduledJobs/Задание/Задание.mdo"),
                Target::Internal {
                    module: ModuleKey::new(
                        if project == "C" { "." } else { project },
                        "CommonModule.Сервис",
                        None
                    ),
                    method: "Метод".into()
                }
            ))
            .iter()
            .map(|(file, to)| (file.as_str(), to.clone()))
            .collect::<Vec<_>>()
    );
    f.model.projects.reverse();
    assert_eq!(result, f.run());
}

#[test]
fn unqualified_constructor_does_not_call_the_same_named_method() {
    for source in [
        "Процедура Тест()\nИмя(); Новый Имя();\nКонецПроцедуры\nПроцедура Имя()\nКонецПроцедуры",
        "Procedure Test()\nИмя(); New Имя();\nEndProcedure\nProcedure Имя()\nEndProcedure",
    ] {
        let result = Fixture::standard(source).run();
        assert_eq!(
            targets(&result),
            vec![internal(CallForm::Internal, "CommonModule.Клиент", "Имя")]
        );
        assert_eq!((result.edges[0].line, result.edges[0].method_col), (2, 0));
    }
}

#[test]
fn global_properties_in_both_dialects_are_not_modules() {
    let names = [
        "ФабрикаXDTO",
        "XDTOFactory",
        "СериализаторXDTO",
        "XDTOSerializer",
        "ИсторияРаботыПользователя",
        "UserWorkHistory",
        "КлиентскоеПриложение",
        "ClientApplication",
        "ВнешниеОбработки",
        "ExternalDataProcessors",
        "ВнешниеОтчеты",
        "ExternalReports",
        "ВнешниеИсточникиДанных",
        "ExternalDataSources",
        "ФайловыеПотоки",
        "FileStreams",
        "ВстроенныеПокупки",
        "InAppPurchases",
        "ГлавныйИнтерфейс",
        "MainInterface",
        "КритерииОтбора",
        "FilterCriteria",
        "СредстваМультимедиа",
        "MultimediaTools",
        "БиблиотекаСтилей",
        "StyleLib",
        "БиблиотекаКартинок",
        "PictureLib",
        "ХранилищеПользовательскихНастроекОтчетов",
        "ReportsUserSettingsStorage",
        "ХранилищеПользовательскихНастроекДинамическихСписков",
        "DynamicListsUserSettingsStorage",
        "ХранилищеВариантовОтчетов",
        "ReportsVariantsStorage",
        "ХранилищеОбщихНастроек",
        "CommonSettingsStorage",
        "ХранилищеСистемныхНастроек",
        "SystemSettingsStorage",
        "ХранилищеНастроекДанныхФорм",
        "FormDataSettingsStorage",
        "СредстваГеопозиционирования",
        "LocationTools",
        "СредстваТелефонии",
        "TelephonyTools",
        "СредстваПочты",
        "MailTools",
        "ДоставляемыеУведомления",
        "DeliverableNotifications",
        "РасширенияКонфигурации",
        "ConfigurationExtensions",
        "ПользователиИнформационнойБазы",
        "InfoBaseUsers",
        "WSСсылки",
        "WSReferences",
        "Символы",
        "Chars",
    ];
    for receiver in names {
        let result = Fixture::standard(&format!("Процедура П()\n{receiver}.М();\nКонецПроцедуры")).run();
        assert_eq!(result.edges, [], "{receiver}");
        assert_eq!(result.unbound_calls, [], "{receiver}");
        assert_eq!(result.unclassified_receivers, 0, "{receiver}");
    }
    // The event log entry is a function in the global context.
    let result = Fixture::standard("Процедура П()\nЖурналРегистрации();\nКонецПроцедуры").run();
    assert_eq!(result.edges, []);
    assert_eq!(result.unbound_calls, []);
}

#[test]
fn manager_methods_are_specific_to_each_kind() {
    for (collection, methods) in [
        (
            "Справочники",
            "ВыбратьПоСсылкам|SelectByRefs|УстановитьОбновлениеПредопределенныхДанных|SetPredefinedDataUpdate",
        ),
        (
            "Документы",
            "ПолучитьФормуНовогоДокумента|GetNewDocumentForm|ВыбратьПоСсылкам|SelectByRefs",
        ),
        ("Перечисления", "ПолучитьДанныеВыбора|GetChoiceData"),
        ("Отчеты", "Создать|Create"),
        ("Обработки", "Создать|Create"),
        (
            "РегистрыСведений",
            "ПустойКлюч|EmptyKey|ПересчитатьИтоги|RecalcTotals",
        ),
        (
            "РегистрыНакопления",
            "ОбновитьАгрегаты|UpdateAggregates|ПересчитатьТекущиеИтоги|RecalcPresentTotals",
        ),
        ("РегистрыБухгалтерии", "ОборотыДтКт|DrCrTurnovers"),
        ("РегистрыРасчета", "ВыбратьПоРегистратору|SelectByRecorder"),
        (
            "ПланыВидовХарактеристик",
            "ПолучитьОбновлениеПредопределенныхДанных|GetPredefinedDataUpdate",
        ),
        ("ПланыСчетов", "СоздатьСчет|CreateAccount"),
        ("ПланыВидовРасчета", "СоздатьВидРасчета|CreateCalculationType"),
        (
            "ПланыОбмена",
            "СоздатьУзел|CreateNode|ПолучитьФормуНовогоУзла|GetNewNodeForm",
        ),
        (
            "БизнесПроцессы",
            "ПустаяСсылкаНаТочкуМаршрута|EmptyRoutePointRef|ПолучитьКартуМаршрута|GetFlowchart",
        ),
        ("Задачи", "ПолучитьФормуНовойЗадачи|GetNewTaskForm"),
        ("Константы", "СоздатьКлючЗначения|CreateValueKey"),
        ("ЖурналыДокументов", "Выбрать|Select"),
        (
            "Последовательности",
            "ПолучитьГраницы|GetBounds|Принадлежит|BelongsTo|УстановитьГраницу|SetBound",
        ),
        (
            "ХранилищаНастроек",
            "ПолучитьОписание|GetDescription|ПолучитьФормуЗагрузки|GetLoadForm",
        ),
    ] {
        for method in methods.split('|') {
            let result = Fixture::standard(&format!(
                "Процедура П()\n{collection}.Объект.{method}();\nКонецПроцедуры"
            ))
            .run();
            assert_eq!(result.edges, [], "{collection}.{method}");
            assert_eq!(result.unbound_calls, [], "{collection}.{method}");
        }
    }
    let result = Fixture::standard(
        "Процедура П()\nДокументы.Заказ.НайтиПоКоду();\nПланыОбмена.План.СоздатьУзлы();\nКонецПроцедуры",
    )
    .run();
    assert_eq!(
        targets(&result),
        [
            (CallForm::Manager, "Документы.Заказ".into(), "НайтиПоКоду".into()),
            (CallForm::Manager, "ПланыОбмена.План".into(), "СоздатьУзлы".into()),
        ]
    );
}

#[test]
fn implicit_names_exclude_receivers_in_all_module_contexts() {
    for kind in [
        ModuleKind::ManagerModule,
        ModuleKind::ObjectModule,
        ModuleKind::RecordSetModule,
        ModuleKind::FormModule,
    ] {
        let mut f = Fixture::new();
        f.add(
            "app",
            kind,
            "Catalog.Пример",
            "Процедура П()\nоБъЕмПродаж.ПолучитьОбъект();\nОбъемПродаж.Объект.М();\nКонецПроцедуры",
        );
        f.model.objects[0].module_files[0].implicit_names = vec!["ОбъемПродаж".into()];
        let result = f.run();
        assert_eq!(result.edges, []);
        assert_eq!(result.unbound_calls, []);
        assert_eq!(result.unclassified_receivers, 0);
    }
}

#[test]
fn own_forms_objects_and_record_sets_confirm_external_names() {
    for kind in [
        ModuleKind::FormModule,
        ModuleKind::ObjectModule,
        ModuleKind::RecordSetModule,
    ] {
        for belonging in [Belonging::Own, Belonging::Adopted] {
            let mut f = Fixture::new();
            f.add(
                "app",
                kind.clone(),
                "Catalog.Пример",
                "Процедура П()\nБазовыйСервис.М();\nРеквизит.М();\nМетаданные.М();\nКонецПроцедуры",
            );
            f.model.objects[0].belonging = belonging.clone();
            f.model.objects[0].module_files[0].implicit_names = vec!["Реквизит".into()];
            let result = f.run();
            if belonging == Belonging::Own {
                assert_eq!(
                    targets(&result),
                    [(CallForm::CommonModule, "БазовыйСервис".into(), "М".into())]
                );
                assert_eq!(result.unclassified_receivers, 0);
            } else {
                assert_eq!(result.edges, []);
                assert_eq!(result.unclassified_receivers, 1);
            }
            assert_eq!(
                result
                    .unbound_calls
                    .iter()
                    .map(|c| c.receiver.as_str())
                    .collect::<Vec<_>>(),
                ["БазовыйСервис"]
            );
        }
    }
}

#[test]
fn statement_boundaries_without_semicolon() {
    for (start, end) in [
        ("Если Истина Тогда", "ИначеЕсли Ложь Тогда\nКонецЕсли"),
        ("Если Истина Тогда", "Иначе\nКонецЕсли"),
        ("Если Истина Тогда", "КонецЕсли"),
        ("Пока Истина Цикл", "КонецЦикла"),
        ("Попытка", "Исключение\nКонецПопытки"),
        ("Попытка", "КонецПопытки"),
        ("", "#Если Сервер Тогда\n#КонецЕсли"),
        ("If True Then", "ElsIf False Then\nEndIf"),
        ("If True Then", "Else\nEndIf"),
        ("If True Then", "EndIf"),
        ("While True Do", "EndDo"),
        ("Try", "Except\nEndTry"),
        ("Try", "EndTry"),
        ("", ""),
    ] {
        let mut f = Fixture::standard(&format!(
            "Процедура П()\n{start}\nОбр.Процедура = \"Сервис.Метод\"\n{end}\nКонецПроцедуры"
        ));
        assert_eq!(
            targets(&f.run()),
            [internal(CallForm::NameProperty, "CommonModule.Сервис", "Метод")],
            "{end}"
        );
        if end.is_empty() {
            continue;
        }
        let source = format!(
            "Функция П()\n{start}\nСервис = ОбщегоНазначения.ОбщийМодуль(\"Сервис\")\n{end}\nСервис.Метод();\nКонецФункции"
        );
        let path = &f.model.objects[1].module_files[0].path;
        fs::write_text(f.dir.path().join(path), &source).unwrap();
        let result = f.run();
        assert_eq!(result.edges, [], "{end}");
        assert_eq!(
            result.rejected.iter().map(|r| &r.reason).collect::<Vec<_>>(),
            [&RejectReason::DynamicAccessor],
            "{end}"
        );
        // An expression continuing the literal cannot create a by-name reference.
        f = Fixture::standard("Процедура П()\nОбр.Процедура = \"Сервис.Метод\" + Х;\nКонецПроцедуры");
        assert_eq!(f.run().edges, []);
    }
}

#[test]
fn external_by_name_requires_call_confirmation_or_mask() {
    let mut f = Fixture::standard(
        "Процедура П()\nКлюч.Процедура = \"Т.ОшибкаА\";\nОбщегоНазначения.ВыполнитьМетодКонфигурации(\"База.М\");\nКонецПроцедуры",
    );
    assert_eq!(
        f.run()
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::ByName)
            .count(),
        0
    );
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.Подтверждение",
        "Процедура П()\nТ.Проверить(); База.Проверить();\nКонецПроцедуры",
    );
    let result = f.run();
    assert_eq!(
        result
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::ByName)
            .map(|e| (&e.form, &e.to))
            .collect::<Vec<_>>(),
        [
            (
                &CallForm::NameProperty,
                &Target::External {
                    module: "Т".into(),
                    method: "ОшибкаА".into()
                }
            ),
            (
                &CallForm::NameArgument,
                &Target::External {
                    module: "База".into(),
                    method: "М".into()
                }
            ),
        ]
    );
    let mut settings = Settings::default();
    settings.external.modules = vec!["Т".into()];
    let f = Fixture::standard("Процедура П()\nКлюч.Процедура = \"Т.ОшибкаА\";\nКонецПроцедуры");
    let result = bsla_bsl::extract(f.dir.path(), &f.model, &settings);
    assert_eq!(
        targets(&result),
        [(CallForm::NameProperty, "Т".into(), "ОшибкаА".into())]
    );
}

#[test]
fn deleted_calls_include_managers_internal_and_globals() {
    let mut f = Fixture::standard(
        "Процедура П()\n#Удаление\nСервис.Метод();\nСправочники.Пример.М();\nП();\nГлобальный();\n#КонецУдаления\nКонецПроцедуры",
    );
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.Глобальный",
        "Процедура Глобальный() Экспорт\nКонецПроцедуры",
    );
    f.model.objects[2].common = Some(CommonModuleProps {
        global: true,
        server: false,
        client_managed: false,
        client_ordinary: false,
        external_connection: false,
        server_call: false,
        privileged: false,
        return_values_reuse: "DontUse".into(),
    });
    let result = f.run();
    assert_eq!(result.edges, []);
    assert_eq!(
        result
            .rejected
            .iter()
            .map(|r| (r.method_line, r.method_col, r.method.as_str(), &r.reason))
            .collect::<Vec<_>>(),
        [
            (3, 7, "Метод", &RejectReason::DeletedBlock),
            (4, 19, "М", &RejectReason::DeletedBlock),
            (5, 0, "П", &RejectReason::DeletedBlock),
            (6, 0, "Глобальный", &RejectReason::DeletedBlock),
        ]
    );
}

#[test]
fn same_name_modules_search_declared_non_hook_method() {
    let mut f = Fixture::new();
    f.add(
        "a",
        ModuleKind::CommonModule,
        "CommonModule.Сервис",
        "&Вместо(\"М\")\nПроцедура М() Экспорт\nКонецПроцедуры",
    );
    f.add(
        "b",
        ModuleKind::CommonModule,
        "CommonModule.Сервис",
        "Процедура М() Экспорт\nКонецПроцедуры",
    );
    f.add(
        "c",
        ModuleKind::CommonModule,
        "CommonModule.Клиент",
        "Процедура П()\nСервис.М(); Ключ.Процедура = \"Сервис.М\";\nКонецПроцедуры",
    );
    let result = f.run();
    assert_eq!(
        targets(&result),
        [
            (CallForm::CommonModule, "b:CommonModule.Сервис".into(), "М".into()),
            (CallForm::NameProperty, "b:CommonModule.Сервис".into(), "М".into())
        ]
    );
    f.add(
        "c",
        ModuleKind::CommonModule,
        "CommonModule.Сервис",
        "Процедура М() Экспорт\nКонецПроцедуры",
    );
    assert_eq!(
        targets(&f.run())
            .iter()
            .map(|(_, m, _)| m.as_str())
            .collect::<Vec<_>>(),
        ["c:CommonModule.Сервис", "c:CommonModule.Сервис"]
    );
}

#[test]
fn notify_error_handler_and_event_handlers_in_both_dialects() {
    for (constructor, context, add, remove) in [
        (
            "ОписаниеОповещения",
            "ЭтаФорма",
            "ДобавитьОбработчик",
            "УдалитьОбработчик",
        ),
        ("NotifyDescription", "ThisForm", "AddHandler", "RemoveHandler"),
    ] {
        let f = Fixture::standard(&format!(
            "Процедура П()\nНовый {constructor}(\"П\", {context}, , \"Метод\", Сервис);\n{add} Х.Событие, Сервис.Метод;\n{remove} Х.Событие, П;\n{add} Х.Событие, Нет.Метод;\n{add} Х.Событие, Х.Метод;\nКонецПроцедуры"
        ));
        let result = f.run();
        assert_eq!(
            targets(&result),
            [
                internal(CallForm::NotifyDescription, "CommonModule.Клиент", "П"),
                internal(CallForm::NotifyDescription, "CommonModule.Сервис", "Метод"),
                internal(CallForm::NameArgument, "CommonModule.Сервис", "Метод"),
                internal(CallForm::NameArgument, "CommonModule.Клиент", "П")
            ]
        );
        assert_eq!(
            result.edges.iter().map(|e| e.kind.clone()).collect::<Vec<_>>(),
            vec![EdgeKind::ByName; 4]
        );
    }
}

#[test]
fn own_context_confirmation_reaches_adopted_forms_and_implicit_names_win() {
    let mut f = Fixture::standard("Процедура П()\nСервис.Метод();\nКонецПроцедуры");
    f.model.objects[1].module_files[0].implicit_names = vec!["Сервис".into()];
    f.add(
        "app",
        ModuleKind::ObjectModule,
        "Document.Свой",
        "Процедура П()\nВнешний.М();\nКонецПроцедуры",
    );
    f.add(
        "app",
        ModuleKind::FormModule,
        "Document.Заимствованный",
        "Процедура П()\nВнешний.М();\nКонецПроцедуры",
    );
    f.model.objects[3].belonging = Belonging::Adopted;
    let result = f.run();
    assert_eq!(
        targets(&result),
        vec![(CallForm::CommonModule, "Внешний".into(), "М".into()); 2]
    );
    assert_eq!(result.unclassified_receivers, 0);
    assert_eq!(
        result
            .unbound_calls
            .iter()
            .map(|c| c.receiver.as_str())
            .collect::<Vec<_>>(),
        ["Внешний", "Внешний"]
    );
}

#[test]
fn error_callback_can_stand_alone_and_event_context_can_be_shadowed() {
    let result = Fixture::standard("Procedure П(Service)\nNew NotifyDescription(\"\", Undefined, , \"П\", ThisForm);\nAddHandler Х.Event, Service.Method;\nEndProcedure").run();
    assert_eq!(
        targets(&result),
        [internal(CallForm::NotifyDescription, "CommonModule.Клиент", "П")]
    );
    let result = Fixture::standard("Процедура П(Сервис)\nДобавитьОбработчик Х.Событие, Сервис.Метод;\nУдалитьОбработчик Х.Событие, Нет;\nКонецПроцедуры").run();
    assert_eq!(result.edges, []);
}

// Whitespace preserves the chain and token positions.
#[test]
fn mutation_newline_keeps_module_call() {
    for newline in ["\n", "\r\n", "\r"] {
        let result = Fixture::standard(&format!(
            "Процедура Тест(){newline}Сервис{newline}.Метод();{newline}КонецПроцедуры"
        ))
        .run();
        assert_eq!(
            targets(&result),
            vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
        );
        let edge = &result.edges[0];
        assert_eq!(
            (edge.line, edge.col, edge.method_line, edge.method_col),
            (2, 0, 3, 1)
        );
        assert_eq!(result.unparsed, vec![]);
    }
}

// A comment can separate a module name from the dot.
#[test]
fn mutation_comment_between_chain_tokens_is_skipped() {
    let result = Fixture::standard("Процедура Тест()\nСервис // пояснение\n.Метод();\nКонецПроцедуры").run();
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
    );
    assert_eq!((result.edges[0].line, result.edges[0].method_line), (2, 3));
    assert_eq!(result.unparsed, vec![]);
}

// End-of-line comments contain no executable references.
#[test]
fn mutation_comment_text_is_not_code() {
    let result =
        Fixture::standard("Процедура Тест()\n// Сервис.Метод();\nСервис.Метод();\nКонецПроцедуры").run();
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
    );
    assert_eq!(result.edges.iter().map(|e| e.line).collect::<Vec<_>>(), vec![3]);
    assert_eq!(result.unparsed, vec![]);
}

// A string containing "(" cannot be a method name for Call or ByName.
#[test]
fn mutation_string_text_is_not_code() {
    let result =
        Fixture::standard("Процедура Тест()\nТекст = \"Сервис.Метод(\";\nСервис.Метод();\nКонецПроцедуры")
            .run();
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
    );
    assert_eq!(result.edges.iter().map(|e| e.line).collect::<Vec<_>>(), vec![3]);
    assert_eq!(result.literal_sites, vec![]);
    assert_eq!(result.unparsed, vec![]);
}

// Continuation lines and intervening comments form one literal.
#[test]
fn mutation_multiline_string_continuation_is_not_code() {
    let result = Fixture::standard(
        "Процедура Тест()\nТекст = \"ВЫБРАТЬ\n// пояснение\n  |Сервис.Метод(\n  |ИЗ Таблица\";\nСервис.Метод();\nКонецПроцедуры",
    )
    .run();
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
    );
    assert_eq!(result.edges.iter().map(|e| e.line).collect::<Vec<_>>(), vec![6]);
    assert_eq!(result.literal_sites, vec![]);
    assert_eq!(result.unparsed, vec![]);
}

// A local declaration shadows the module only within its method.
#[test]
fn mutation_local_variable_shadows_common_module() {
    let result = Fixture::standard(
        "Процедура Тест()\nПерем Сервис;\nСервис.Метод();\nКонецПроцедуры\nПроцедура Сосед()\nСервис.Метод();\nКонецПроцедуры",
    )
    .run();
    assert_eq!(
        targets(&result),
        vec![internal(CallForm::CommonModule, "CommonModule.Сервис", "Метод")]
    );
    assert_eq!(result.edges[0].from_method.as_deref(), Some("Сосед"));
    assert_eq!(
        result
            .rejected
            .iter()
            .map(|r| (
                r.receiver.as_str(),
                r.method.as_str(),
                r.method_line,
                r.reason.clone()
            ))
            .collect::<Vec<_>>(),
        vec![("Сервис", "Метод", 3, RejectReason::LocalName)]
    );
    assert_eq!(result.unparsed, vec![]);
}

#[test]
fn data_objects_include_platform_user_and_bare_manager_access_without_adding_edges() {
    let mut fixture = Fixture::new();
    fixture.add("app", ModuleKind::CommonModule, "CommonModule.Вызовы",
        "Процедура М()\nДокументы.Заказ.СоздатьДокумент();\nDocuments.Заказ.МойМетод();\nМенеджер = Catalogs.Товары;\nСправочники.Товары.НайтиПоКоду(\"1\");\nТекст = \"Документы.Ложный.Метод()\";\n// Catalogs.False.Find()\n#Удаление\nДокументы.Удаленный.Метод();\n#КонецУдаления\nКонецПроцедуры");
    let result = fixture.run();
    assert_eq!(
        result.modules[0].data_objects,
        ["Catalog.Товары", "Document.Заказ"]
    );
    assert_eq!(
        targets(&result),
        [(CallForm::Manager, "Documents.Заказ".into(), "МойМетод".into())]
    );
    assert_eq!(result.unparsed, []);
}

#[test]
fn data_objects_exclude_shadowed_collections_and_member_chains() {
    let result = Fixture::standard("Процедура М(Документы)\nДокументы.Ложный.Метод();\nПерем Catalogs;\nCatalogs.False.Find();\nОбъект.Справочники.Ложный.Метод();\nКонецПроцедуры").run();
    assert_eq!(
        result
            .modules
            .iter()
            .map(|m| m.data_objects.clone())
            .collect::<Vec<_>>(),
        [Vec::<String>::new(), vec![]]
    );
}

#[test]
fn data_objects_cover_all_manager_collections_and_module_initialization() {
    let collections = [
        ("Справочники", "Catalogs", "Catalog"),
        ("Документы", "Documents", "Document"),
        ("Обработки", "DataProcessors", "DataProcessor"),
        ("Отчеты", "Reports", "Report"),
        ("РегистрыСведений", "InformationRegisters", "InformationRegister"),
        (
            "РегистрыНакопления",
            "AccumulationRegisters",
            "AccumulationRegister",
        ),
        ("РегистрыБухгалтерии", "AccountingRegisters", "AccountingRegister"),
        ("РегистрыРасчета", "CalculationRegisters", "CalculationRegister"),
        (
            "ПланыВидовХарактеристик",
            "ChartsOfCharacteristicTypes",
            "ChartOfCharacteristicTypes",
        ),
        ("ПланыСчетов", "ChartsOfAccounts", "ChartOfAccounts"),
        (
            "ПланыВидовРасчета",
            "ChartsOfCalculationTypes",
            "ChartOfCalculationTypes",
        ),
        ("ПланыОбмена", "ExchangePlans", "ExchangePlan"),
        ("БизнесПроцессы", "BusinessProcesses", "BusinessProcess"),
        ("Задачи", "Tasks", "Task"),
        ("Перечисления", "Enums", "Enum"),
        ("ЖурналыДокументов", "DocumentJournals", "DocumentJournal"),
        ("Константы", "Constants", "Constant"),
        ("Последовательности", "Sequences", "Sequence"),
        ("ХранилищаНастроек", "SettingsStorages", "SettingsStorage"),
    ];
    for (ru, en, kind) in collections {
        for collection in [ru.to_owned(), en.to_uppercase()] {
            let result = Fixture::standard(&format!("Менеджер = {collection}.Имя;")).run();
            let module = result.modules.iter().find(|m| m.name == "Клиент").unwrap();
            assert_eq!(module.data_objects, [format!("{kind}.Имя")], "{collection}");
            assert_eq!(result.edges, []);
        }
    }
}

#[test]
fn unpaired_region_is_an_unparsed_entry_without_losing_method_facts() {
    let result = Fixture::standard("#Область Private\nПроцедура М()\nКонецПроцедуры").run();
    assert_eq!(
        result.unparsed,
        [UnparsedFile {
            file: "app/CommonModule.Клиент/Module.bsl".into(),
            line: Some(1),
            reason: "unmatched region".into()
        }]
    );
    let method = &result
        .modules
        .iter()
        .find(|m| m.name == "Клиент")
        .unwrap()
        .methods[0];
    assert_eq!(method.regions, ["Private"]);
    assert_eq!(method.visibility, Visibility::Private);
}

#[test]
fn data_objects_preserve_keyword_member_names_and_deduplicate_folded_names() {
    let result = Fixture::standard("Процедура М()\nМ = Документы.КонецПроцедуры;\nМ = Справочники.Товар;\nМ = Catalogs.товар;\nКонецПроцедуры").run();
    let module = result.modules.iter().find(|m| m.name == "Клиент").unwrap();
    assert_eq!(module.data_objects, ["Catalog.Товар", "Document.КонецПроцедуры"]);
    assert_eq!(result.unparsed, []);
    assert_eq!(result.edges, []);
}

#[test]
fn collection_methods_are_not_data_objects() {
    let mut f = Fixture::new();
    f.add("app", ModuleKind::CommonModule, "CommonModule.М", "Процедура М()\nСправочники.ТипВсеСсылки().СодержитТип(ТипЗначения);\nCatalogs.AllRefsType().ContainsType(ValueType);\nМ = Справочники.Товары;\nДокументы.Заказ.Выбрать();\nКонецПроцедуры");
    let result = f.run();
    assert_eq!(
        result.modules[0].data_objects,
        ["Catalog.Товары", "Document.Заказ"]
    );
    assert_eq!(result.edges, []);
}

#[test]
fn invalid_region_is_unparsed_and_does_not_change_method_visibility() {
    let mut f = Fixture::new();
    f.add(
        "app",
        ModuleKind::CommonModule,
        "CommonModule.М",
        "#Область // комментарий\nПроцедура М()\nКонецПроцедуры\n#КонецОбласти",
    );
    let result = f.run();
    assert_eq!(result.modules[0].methods[0].regions, Vec::<String>::new());
    assert_eq!(result.modules[0].methods[0].visibility, Visibility::None);
    assert_eq!(
        result
            .unparsed
            .iter()
            .map(|u| (u.file.as_str(), u.line, u.reason.as_str()))
            .collect::<Vec<_>>(),
        [("app/CommonModule.М/Module.bsl", Some(1), "Expected a region name")]
    );
}

#[test]
fn data_collections_extend_facts_without_extending_call_edges() {
    let mut f = Fixture::new();
    f.add("app", ModuleKind::CommonModule, "CommonModule.М", "Процедура М()\nКритерииОтбора.СвязанныеДокументы.Найти(Ссылка);\nFilterCriteria.RelatedDocuments.Find(Ref);\nВнешниеИсточникиДанных.Архив.Таблицы.Заказы;\nExternalDataSources.Archive.Tables.Orders;\nКонецПроцедуры");
    let result = f.run();
    assert_eq!(
        result.modules[0].data_objects,
        [
            "ExternalDataSource.Archive",
            "ExternalDataSource.Архив",
            "FilterCriterion.RelatedDocuments",
            "FilterCriterion.СвязанныеДокументы"
        ]
    );
    assert_eq!(result.edges, []);
    let mut shadowed = Fixture::new();
    shadowed.add("app", ModuleKind::CommonModule, "CommonModule.М", "Процедура М(КритерииОтбора, ExternalDataSources)\nКритерииОтбора.Х.Найти(Ссылка);\nExternalDataSources.X.Tables.Y;\nКонецПроцедуры");
    assert_eq!(shadowed.run().modules[0].data_objects, Vec::<String>::new());
}

#[test]
fn data_objects_follow_each_branch_into_the_shared_expression_tail() {
    for (condition, otherwise, endif) in [
        ("#Если Клиент Тогда", "#Иначе", "#КонецЕсли"),
        ("#If Client Then", "#Else", "#EndIf"),
    ] {
        let mut f = Fixture::new();
        f.add("app", ModuleKind::CommonModule, "CommonModule.М", &format!("Процедура М()\nМ =\n{condition}\nДокументы\n{otherwise}\nСправочники\n{endif}\n.Архив;\nКонецПроцедуры"));
        assert_eq!(
            f.run().modules[0].data_objects,
            ["Catalog.Архив", "Document.Архив"]
        );
        let mut independent = Fixture::new();
        independent.add("app", ModuleKind::CommonModule, "CommonModule.М", &format!("Процедура М()\nМ =\n{condition}\nДокументы\n{otherwise}\nСправочники.Архив\n{endif}\n;\nКонецПроцедуры"));
        assert_eq!(independent.run().modules[0].data_objects, ["Catalog.Архив"]);
        let mut initialization = Fixture::new();
        initialization.add("app", ModuleKind::CommonModule, "CommonModule.М", &format!("Процедура М(Документы)\nДокументы.ТолькоВМетоде.Выбрать();\nКонецПроцедуры\n{condition}\nДокументы\n{otherwise}\nСправочники\n{endif}\n.Архив.ПользовательскийМетод();"));
        assert_eq!(
            initialization.run().modules[0].data_objects,
            ["Catalog.Архив", "Document.Архив"]
        );
    }
}
