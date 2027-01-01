#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bsla_core::{Belonging, ModuleKind, ProjectRole, Settings, fs};
use bsla_model::load;
use std::path::Path;
use tempfile::TempDir;

fn put(root: &Path, path: &str, text: &str) {
    fs::write_text(root.join(path), text).unwrap();
}

fn project(root: &Path, directory: &str, body: &str) {
    put(
        root,
        &format!("{directory}/src/Configuration/Configuration.mdo"),
        &format!("<Configuration uuid=\"config\"><name>Конфигурация</name>{body}</Configuration>"),
    );
}

#[test]
fn reads_xdto_and_integration_service_with_module() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    project(
        root,
        "P",
        "<xDTOPackages>XDTOPackage.Пакет</xDTOPackages><integrationServices>IntegrationService.ОбменСообщениями</integrationServices>",
    );
    for (collection, kind, name, uuid) in [
        ("XDTOPackages", "XDTOPackage", "Пакет", "xdto"),
        (
            "IntegrationServices",
            "IntegrationService",
            "ОбменСообщениями",
            "service",
        ),
    ] {
        put(
            root,
            &format!("P/src/{collection}/{name}/{name}.mdo"),
            &format!("<{kind} uuid=\"{uuid}\"><name>{name}</name></{kind}>"),
        );
    }
    put(root, "P/src/IntegrationServices/ОбменСообщениями/Module.bsl", "");
    let model = load(root, &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model
            .objects
            .iter()
            .map(|o| (o.kind.as_str(), o.name.as_str(), o.uuid.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Configuration", "Конфигурация", "config"),
            ("IntegrationService", "ОбменСообщениями", "service"),
            ("XDTOPackage", "Пакет", "xdto"),
        ]
    );
    let module = &model.objects[1].module_files[0];
    assert_eq!(
        (
            &*module.key.0,
            &module.kind,
            module.part.as_deref(),
            &*module.path
        ),
        (
            "P:IntegrationService.ОбменСообщениями",
            &ModuleKind::Unknown,
            None,
            "P/src/IntegrationServices/ОбменСообщениями/Module.bsl"
        )
    );
}

#[test]
fn project_role_uses_directory_basename_including_root_project() {
    let temp = TempDir::new().unwrap();
    project(temp.path(), "extensions/yaxunit", "");
    project(temp.path(), "tests/ERP", "");
    let model = load(temp.path(), &Settings::default());
    assert_eq!(
        model
            .projects
            .iter()
            .map(|p| (p.name.as_str(), &p.role))
            .collect::<Vec<_>>(),
        [
            ("extensions/yaxunit", &ProjectRole::Test),
            ("tests/ERP", &ProjectRole::Production)
        ]
    );
    let model = load(&temp.path().join("extensions/yaxunit"), &Settings::default());
    assert_eq!(
        model
            .projects
            .iter()
            .map(|p| (p.name.as_str(), &p.role))
            .collect::<Vec<_>>(),
        [(".", &ProjectRole::Test)]
    );
}

#[test]
fn metadata_paths_resolve_case_and_keep_declaration_spelling() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    project(
        root,
        "P",
        "<commonModules>CommonModule.ОБМЕН</commonModules><documents>Document.ЗАКАЗ</documents>",
    );
    put(
        root,
        "P/src/CommonModules/Обмен/Обмен.mdo",
        "<CommonModule uuid=\"module\"><name>Обмен</name></CommonModule>",
    );
    put(root, "P/src/CommonModules/Обмен/Module.bsl", "");
    put(
        root,
        "P/src/Documents/Заказ/Заказ.mdo",
        "<Document uuid=\"doc\"><name>Заказ</name><forms uuid=\"form\"><name>ОСНОВНАЯ</name></forms><commands uuid=\"command\"><name>ЗАПУСК</name></commands></Document>",
    );
    put(root, "P/src/Documents/Заказ/Forms/Основная/Module.bsl", "");
    put(
        root,
        "P/src/Documents/Заказ/Commands/Запуск/CommandModule.bsl",
        "",
    );
    let model = load(root, &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model
            .objects
            .iter()
            .flat_map(|o| &o.module_files)
            .map(|f| (f.key.0.as_str(), f.path.as_str()))
            .collect::<Vec<_>>(),
        [
            ("P:CommonModule.Обмен", "P/src/CommonModules/Обмен/Module.bsl"),
            (
                "P:Document.Заказ/Command.ЗАПУСК",
                "P/src/Documents/Заказ/Commands/Запуск/CommandModule.bsl"
            ),
            (
                "P:Document.Заказ/Form.ОСНОВНАЯ",
                "P/src/Documents/Заказ/Forms/Основная/Module.bsl"
            ),
        ]
    );
}

#[test]
fn nested_projects_do_not_create_unbound_diagnostics_in_outer_project() {
    let temp = TempDir::new().unwrap();
    project(temp.path(), ".", "");
    project(temp.path(), "src/Тест", "");
    put(temp.path(), "src/Configuration/SessionModule.bsl", "");
    put(temp.path(), "src/Тест/src/Configuration/SessionModule.bsl", "");
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model
            .objects
            .iter()
            .flat_map(|o| &o.module_files)
            .map(|f| f.key.0.as_str())
            .collect::<Vec<_>>(),
        [
            ".:Configuration/SessionModule",
            "src/Тест:Configuration/SessionModule"
        ]
    );
}

#[test]
fn direct_configuration_paths_obey_all_exclusions() {
    let temp = TempDir::new().unwrap();
    project(temp.path(), "P", "");
    put(temp.path(), "P/src/Configuration/SessionModule.bsl", "");
    for mask in [
        "P/src",
        "P/src/Configuration",
        "P/src/Configuration/Configuration.mdo",
    ] {
        let mut settings = Settings::default();
        settings.projects.exclude = vec![mask.into()];
        let model = load(temp.path(), &settings);
        assert_eq!(model.projects, [], "{mask}");
        assert_eq!(model.objects, [], "{mask}");
        assert_eq!(model.unparsed, [], "{mask}");
    }
}

#[test]
fn direct_objects_and_child_modules_obey_service_directory_exclusions() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "P",
        "<commonModules>CommonModule.bin</commonModules><documents>Document.Заказ</documents>",
    );
    put(
        temp.path(),
        "P/src/CommonModules/bin/bin.mdo",
        "<CommonModule uuid=\"bin\"><name>bin</name></CommonModule>",
    );
    put(temp.path(), "P/src/CommonModules/bin/Module.bsl", "");
    put(
        temp.path(),
        "P/src/Documents/Заказ/Заказ.mdo",
        "<Document uuid=\"doc\"><name>Заказ</name><forms uuid=\"form\"><name>bin</name></forms><commands uuid=\"command\"><name>target</name></commands></Document>",
    );
    put(temp.path(), "P/src/Documents/Заказ/Forms/bin/Module.bsl", "");
    put(
        temp.path(),
        "P/src/Documents/Заказ/Commands/target/CommandModule.bsl",
        "",
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model.objects.iter().map(|o| o.kind.as_str()).collect::<Vec<_>>(),
        ["Configuration", "Document"]
    );
    assert_eq!(model.objects.iter().flat_map(|o| &o.module_files).count(), 0);
}

#[test]
fn attributes_are_read_only_at_known_paths() {
    let temp = TempDir::new().unwrap();
    project(temp.path(), "P", "<documents>Document.Заказ</documents>");
    put(
        temp.path(),
        "P/src/Documents/Заказ/Заказ.mdo",
        r#"<Document uuid="doc"><name>Заказ</name>
<attributes><name>Сумма</name><unknown><attributes><name>ЛожныйРеквизит</name></attributes></unknown></attributes>
<standardAttributes><name>Дата</name></standardAttributes>
<tabularSections><name>Товары</name><attributes><name>Количество</name></attributes><unknown><attributes><name>ЛожнаяКолонка</name></attributes></unknown></tabularSections>
<unknown><attributes><name>Ложный</name></attributes><tabularSections><name>ЛожнаяТаблица</name></tabularSections></unknown>
</Document>"#,
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model.objects[1].attributes,
        ["Дата", "Количество", "Сумма", "Товары"]
    );
}

#[test]
fn foreign_namespaces_cannot_supply_edt_fields_or_attributes() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "P",
        "<commonModules>CommonModule.Обмен</commonModules>",
    );
    let path = "P/src/CommonModules/Обмен/Обмен.mdo";
    put(
        temp.path(),
        path,
        r#"<m:CommonModule xmlns:m="http://g5.1c.ru/v8/dt/metadata/mdclass" xmlns:other="urn:other" uuid="real" other:uuid="fake" other:objectBelonging="Adopted">
<name>Обмен</name><server>true</server><other:global>true</other:global><other:serverCall>true</other:serverCall><other:extension/>
<other:attributes><name>Ложный</name></other:attributes><other:forms uuid="fake"><name>Ложная</name></other:forms>
<other:handler>CommonModule.Обмен.Работа</other:handler>
</m:CommonModule>"#,
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    let module = &model.objects[0];
    assert_eq!(
        (&*module.uuid, &module.belonging, &module.attributes),
        ("real", &Belonging::Own, &vec![])
    );
    let props = module.common.as_ref().unwrap();
    assert_eq!(
        (props.server, props.global, props.server_call),
        (true, false, false)
    );
    assert_eq!(model.metadata_refs, []);
    assert_eq!(model.objects.len(), 2);
    // Fields also support the EDT prefix and URI. Ignore unrelated default namespaces.
    put(
        temp.path(),
        path,
        r#"<CommonModule xmlns="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="real"><name>Обмен</name><global>true</global><server xmlns="urn:other">true</server></CommonModule>"#,
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    let props = model.objects[0].common.as_ref().unwrap();
    assert_eq!((props.global, props.server), (true, false));
}

#[test]
fn invalid_reference_kind_does_not_hide_following_valid_reference() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "P",
        "<commonModules>Document.Обмен</commonModules><commonModules>CommonModule.Обмен</commonModules>",
    );
    put(
        temp.path(),
        "P/src/CommonModules/Обмен/Обмен.mdo",
        "<CommonModule uuid=\"module\"><name>Обмен</name></CommonModule>",
    );
    put(temp.path(), "P/src/CommonModules/Обмен/Module.bsl", "");
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.objects[0].module_files[0].key.0, "P:CommonModule.Обмен");
    assert_eq!(
        model
            .unparsed
            .iter()
            .map(|e| (e.file.as_str(), e.reason.as_str()))
            .collect::<Vec<_>>(),
        [(
            "P/src/Configuration/Configuration.mdo",
            "object kind does not match the collection"
        )]
    );
}

#[test]
fn malformed_configuration_still_reports_unbound_bsl() {
    let temp = TempDir::new().unwrap();
    put(
        temp.path(),
        "P/src/Configuration/Configuration.mdo",
        "<Configuration uuid=\"config\"><name>Конфигурация</name>",
    );
    put(temp.path(), "P/src/Configuration/SessionModule.bsl", "");
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.projects, []);
    assert_eq!(
        model
            .unparsed
            .iter()
            .map(|e| (e.file.as_str(), e.reason.as_str()))
            .collect::<Vec<_>>(),
        [
            (
                "P/src/Configuration/Configuration.mdo",
                "missing or unclosed XML root element"
            ),
            (
                "P/src/Configuration/SessionModule.bsl",
                "module is not linked to a metadata object"
            )
        ]
    );
}

#[test]
fn decomposed_project_directory_keeps_nested_subsystems_distinct() {
    let temp = TempDir::new().unwrap();
    let directory = "Проект_и\u{306}";
    project(
        temp.path(),
        directory,
        "<subsystems>Subsystem.Раздел</subsystems>",
    );
    put(
        temp.path(),
        &format!("{directory}/src/Subsystems/Раздел/Раздел.mdo"),
        "<Subsystem uuid=\"parent\"><name>Раздел</name><subsystems>Раздел</subsystems></Subsystem>",
    );
    put(
        temp.path(),
        &format!("{directory}/src/Subsystems/Раздел/Subsystems/Раздел/Раздел.mdo"),
        "<Subsystem uuid=\"child\"><name>Раздел</name></Subsystem>",
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(model.projects[0].name, "Проект_й");
    assert_eq!(
        model
            .objects
            .iter()
            .filter(|o| o.kind.starts_with("Subsystem"))
            .map(|o| (o.kind.as_str(), o.name.as_str(), o.uuid.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Subsystem", "Раздел", "parent"),
            ("Subsystem.Раздел/Subsystem", "Раздел", "child")
        ]
    );
}

#[test]
fn return_values_reuse_rejects_unknown_values_and_accepts_contract_values() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "P",
        "<commonModules>CommonModule.Обмен</commonModules>",
    );
    put(temp.path(), "P/src/CommonModules/Обмен/Module.bsl", "");
    for (body, expected) in [
        ("", Some("DontUse")),
        ("<returnValuesReuse>DontUse</returnValuesReuse>", Some("DontUse")),
        (
            "<returnValuesReuse>DuringRequest</returnValuesReuse>",
            Some("DuringRequest"),
        ),
        (
            "<returnValuesReuse>DuringSession</returnValuesReuse>",
            Some("DuringSession"),
        ),
        ("<returnValuesReuse>Never</returnValuesReuse>", None),
        ("<returnValuesReuse/>", None),
    ] {
        put(
            temp.path(),
            "P/src/CommonModules/Обмен/Обмен.mdo",
            &format!("<CommonModule uuid=\"module\"><name>Обмен</name>{body}</CommonModule>"),
        );
        let model = load(temp.path(), &Settings::default());
        match expected {
            Some(value) => {
                assert_eq!(model.unparsed, []);
                assert_eq!(
                    model.objects[0].common.as_ref().unwrap().return_values_reuse,
                    value
                );
            }
            None => {
                assert_eq!(
                    model.objects.iter().map(|o| o.kind.as_str()).collect::<Vec<_>>(),
                    ["Configuration"]
                );
                assert_eq!(
                    model
                        .unparsed
                        .iter()
                        .map(|e| e.reason.as_str())
                        .collect::<Vec<_>>(),
                    [
                        "module is not linked to a metadata object",
                        "invalid returnValuesReuse value"
                    ]
                );
            }
        }
    }
}

#[test]
fn each_common_module_boolean_is_independent_of_other_flags() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "P",
        "<commonModules>CommonModule.Обмен</commonModules>",
    );
    let fields = [
        "server",
        "clientManagedApplication",
        "clientOrdinaryApplication",
        "externalConnection",
        "serverCall",
        "global",
        "privileged",
    ];
    for active in 0..fields.len() {
        let body = fields
            .iter()
            .enumerate()
            .map(|(index, tag)| format!("<{tag}>{}</{tag}>", index == active))
            .collect::<String>();
        put(
            temp.path(),
            "P/src/CommonModules/Обмен/Обмен.mdo",
            &format!("<CommonModule uuid=\"module\"><name>Обмен</name>{body}</CommonModule>"),
        );
        let model = load(temp.path(), &Settings::default());
        assert_eq!(model.unparsed, []);
        let p = model.objects[0].common.as_ref().unwrap();
        assert_eq!(
            [
                p.server,
                p.client_managed,
                p.client_ordinary,
                p.external_connection,
                p.server_call,
                p.global,
                p.privileged
            ],
            std::array::from_fn::<_, 7, _>(|index| index == active),
            "{}",
            fields[active]
        );
    }
}

#[test]
fn irregular_collection_names_accept_their_canonical_object_kinds() {
    let temp = TempDir::new().unwrap();
    let objects = [
        ("businessProcesses", "BusinessProcesses", "BusinessProcess"),
        ("filterCriteria", "FilterCriteria", "FilterCriterion"),
        ("chartsOfAccounts", "ChartsOfAccounts", "ChartOfAccounts"),
        (
            "chartsOfCalculationTypes",
            "ChartsOfCalculationTypes",
            "ChartOfCalculationTypes",
        ),
        (
            "chartsOfCharacteristicTypes",
            "ChartsOfCharacteristicTypes",
            "ChartOfCharacteristicTypes",
        ),
    ];
    let body = objects
        .iter()
        .map(|(tag, _, kind)| format!("<{tag}>{kind}.Объект</{tag}>"))
        .collect::<String>();
    project(temp.path(), "P", &body);
    for (_, collection, kind) in objects {
        put(
            temp.path(),
            &format!("P/src/{collection}/Объект/Объект.mdo"),
            &format!("<{kind} uuid=\"{kind}\"><name>Объект</name></{kind}>"),
        );
    }
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model.objects.iter().map(|o| o.kind.as_str()).collect::<Vec<_>>(),
        [
            "BusinessProcess",
            "ChartOfAccounts",
            "ChartOfCalculationTypes",
            "ChartOfCharacteristicTypes",
            "Configuration",
            "FilterCriterion"
        ]
    );
}

#[test]
fn implicit_names_follow_module_context_and_form_attributes() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    project(
        root,
        "P",
        "<catalogs>Catalog.Справочник</catalogs><informationRegisters>InformationRegister.Регистр</informationRegisters>",
    );
    put(
        root,
        "P/src/Catalogs/Справочник/Справочник.mdo",
        r#"<Catalog uuid="c"><name>Справочник</name>
        <predefined><items><name>ОбъемПродаж</name><items><name>Дочерний</name></items></items></predefined>
        <attributes><name>Реквизит</name></attributes><tabularSections><name>Товары</name><attributes><name>Колонка</name></attributes></tabularSections>
        <forms uuid="f"><name>Основная</name></forms></Catalog>"#,
    );
    put(
        root,
        "P/src/InformationRegisters/Регистр/Регистр.mdo",
        r#"<InformationRegister uuid="r"><name>Регистр</name><dimensions><name>Измерение</name></dimensions><resources><name>Ресурс</name></resources><attributes><name>Реквизит</name></attributes></InformationRegister>"#,
    );
    for path in [
        "Catalogs/Справочник/ManagerModule.bsl",
        "Catalogs/Справочник/ObjectModule.bsl",
        "Catalogs/Справочник/Forms/Основная/Module.bsl",
        "InformationRegisters/Регистр/RecordSetModule.bsl",
    ] {
        put(root, &format!("P/src/{path}"), "");
    }
    put(
        root,
        "P/src/Catalogs/Справочник/Forms/Основная/Form.form",
        r#"<form:Form xmlns:form="http://g5.1c.ru/v8/dt/form" xmlns:alien="urn:other">
        <attributes><name>ДанныеФормы</name><columns><name>КолонкаФормы</name></columns></attributes>
        <items><name>Поле</name></items><alien:attributes><alien:name>Чужое</alien:name></alien:attributes></form:Form>"#,
    );
    let model = load(root, &Settings::default());
    assert_eq!(model.unparsed, []);
    let files: Vec<_> = model.objects.iter().flat_map(|o| &o.module_files).collect();
    let names = |kind| &files.iter().find(|f| f.kind == kind).unwrap().implicit_names;
    assert_eq!(names(ModuleKind::ManagerModule), &["Дочерний", "ОбъемПродаж"]);
    for (kind, expected, absent) in [
        (
            ModuleKind::ObjectModule,
            vec!["Реквизит", "Товары", "Ссылка", "Ref", "ЭтотОбъект", "ThisObject"],
            vec!["ОбъемПродаж", "Колонка", "ДанныеФормы"],
        ),
        (
            ModuleKind::RecordSetModule,
            vec![
                "Измерение",
                "Ресурс",
                "Реквизит",
                "Отбор",
                "Filter",
                "ОбменДанными",
                "DataExchange",
            ],
            vec!["Товары", "Колонка"],
        ),
        (
            ModuleKind::FormModule,
            vec![
                "ДанныеФормы",
                "Объект",
                "Object",
                "Элементы",
                "Items",
                "Параметры",
                "Parameters",
                "Команды",
                "Commands",
                "ЭтаФорма",
                "ThisForm",
                "ЭтотОбъект",
                "ThisObject",
                "УникальныйИдентификатор",
                "UUID",
            ],
            vec!["КолонкаФормы", "Поле", "Чужое", "Товары"],
        ),
    ] {
        for name in expected {
            assert_eq!(
                names(kind.clone()).iter().filter(|n| n.as_str() == name).count(),
                1,
                "{kind:?}: {name}"
            );
        }
        for name in absent {
            assert_eq!(
                names(kind.clone()).iter().filter(|n| n.as_str() == name).count(),
                0,
                "{kind:?}: {name}"
            );
        }
    }
    assert_eq!(
        model
            .objects
            .iter()
            .find(|o| o.kind == "Catalog")
            .unwrap()
            .attributes,
        ["Колонка", "Реквизит", "Товары"]
    );
}

#[test]
fn broken_form_is_a_read_problem() {
    let temp = TempDir::new().unwrap();
    project(temp.path(), "P", "<commonForms>CommonForm.Форма</commonForms>");
    put(
        temp.path(),
        "P/src/CommonForms/Форма/Форма.mdo",
        "<CommonForm uuid=\"f\"><name>Форма</name></CommonForm>",
    );
    put(temp.path(), "P/src/CommonForms/Форма/Module.bsl", "");
    put(
        temp.path(),
        "P/src/CommonForms/Форма/Form.form",
        "<form:Form xmlns:form=\"http://g5.1c.ru/v8/dt/form\"><attributes>",
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed.len(), 1);
    assert_eq!(model.unparsed[0].file, "P/src/CommonForms/Форма/Form.form");
    assert_eq!(model.unparsed[0].reason, "missing or unclosed XML root element");
}
