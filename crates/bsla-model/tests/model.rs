#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bsla_core::{Belonging, CommonModuleProps, MetadataRef, ModuleKind, ProjectRole, Settings, fs};
use bsla_model::load;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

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
fn reads_projects_objects_children_and_exact_module_keys() {
    let model = load(&fixtures(), &Settings::default());
    assert_eq!(
        model
            .projects
            .iter()
            .map(|p| (
                p.name.as_str(),
                p.configuration_name.as_str(),
                p.uuid.as_str(),
                p.role.clone(),
                p.is_extension,
                p.name_prefix.as_deref()
            ))
            .collect::<Vec<_>>(),
        vec![
            ("yaxunit", "Тесты", "test-config", ProjectRole::Test, true, None),
            (
                "Рабочий",
                "Расширение",
                "config",
                ProjectRole::Production,
                true,
                Some("Доп_")
            ),
        ]
    );
    let object = |kind: &str, name: &str| {
        model
            .objects
            .iter()
            .find(|o| o.kind == kind && o.name == name)
            .unwrap()
    };
    assert_eq!(
        object("CommonModule", "Свой").common,
        Some(CommonModuleProps {
            server: true,
            client_managed: true,
            client_ordinary: true,
            external_connection: true,
            server_call: true,
            global: false,
            privileged: true,
            return_values_reuse: "DuringRequest".into()
        })
    );
    let adopted = object("CommonModule", "Заимствованный");
    assert_eq!(adopted.belonging, Belonging::Adopted);
    assert_eq!(
        adopted.common,
        Some(CommonModuleProps {
            server: false,
            client_managed: false,
            client_ordinary: false,
            external_connection: false,
            server_call: false,
            global: false,
            privileged: false,
            return_values_reuse: "DontUse".into()
        })
    );
    assert_eq!(
        adopted.module_files[0].path,
        "Рабочий/src/CommonModules/Заимствованный/Module.bsl"
    );
    assert_eq!(
        object("CommonModule", "Глобальный")
            .common
            .as_ref()
            .map(|p| (p.global, p.return_values_reuse.as_str())),
        Some((true, "DuringSession"))
    );
    assert_eq!(
        object("Document", "Заказ").attributes,
        ["Количество", "Сумма", "Товары"]
    );
    let form = object("Document.Заказ/Form", "Основная");
    assert_eq!((&*form.uuid, &form.belonging), ("form", &Belonging::Adopted));
    let command = object("DataProcessor.Обработка/Command", "Запуск");
    assert_eq!((&*command.uuid, &command.belonging), ("command", &Belonging::Own));
    let mut modules: Vec<_> = model
        .objects
        .iter()
        .flat_map(|o| {
            o.module_files
                .iter()
                .map(|f| (f.key.0.as_str(), f.kind.clone(), f.part.as_deref()))
        })
        .collect();
    modules.sort();
    assert_eq!(
        modules,
        vec![
            ("yaxunit:CommonModule.Проверки", ModuleKind::CommonModule, None),
            ("Рабочий:CommonModule.Глобальный", ModuleKind::CommonModule, None),
            (
                "Рабочий:CommonModule.Заимствованный",
                ModuleKind::CommonModule,
                None
            ),
            ("Рабочий:CommonModule.Свой", ModuleKind::CommonModule, None),
            (
                "Рабочий:Configuration/SessionModule",
                ModuleKind::ApplicationModule,
                Some("SessionModule")
            ),
            (
                "Рабочий:DataProcessor.Обработка/Command.Запуск",
                ModuleKind::CommandModule,
                Some("Command.Запуск")
            ),
            (
                "Рабочий:Document.Заказ/Form.Основная",
                ModuleKind::FormModule,
                Some("Form.Основная")
            ),
            (
                "Рабочий:Document.Заказ/ManagerModule",
                ModuleKind::ManagerModule,
                Some("ManagerModule")
            ),
            (
                "Рабочий:Document.Заказ/ObjectModule",
                ModuleKind::ObjectModule,
                Some("ObjectModule")
            ),
        ]
    );
    assert_eq!(
        model
            .unparsed
            .iter()
            .map(|e| (e.file.as_str(), e.reason.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (
                "Рабочий/src/CommonModules/Битый/Module.bsl",
                "module is not linked to a metadata object"
            ),
            ("Рабочий/src/CommonModules/Битый/Битый.mdo", "invalid XML"),
            (
                "Рабочий/src/Потерянный.bsl",
                "module is not linked to a metadata object"
            ),
        ]
    );
}

#[test]
fn reads_metadata_references_with_element_line_numbers() {
    let model = load(&fixtures(), &Settings::default());
    assert_eq!(
        model.metadata_refs,
        vec![
            MetadataRef {
                object: "EventSubscription.ПриЗаписи".into(),
                file: "Рабочий/src/EventSubscriptions/ПриЗаписи/ПриЗаписи.mdo".into(),
                line: 3,
                handler: "CommonModule.Свой.Выполнить".into()
            },
            MetadataRef {
                object: "ScheduledJob.Обновление".into(),
                file: "Рабочий/src/ScheduledJobs/Обновление/Обновление.mdo".into(),
                line: 4,
                handler: "CommonModule.Свой.Фон".into()
            },
        ]
    );
}

#[test]
fn discovery_respects_depth_excludes_roles_and_skipped_directories() {
    let temp = TempDir::new().unwrap();
    for path in [
        "root",
        "a/b/ТеСтЫ",
        "a/b/c/deep",
        ".git/hidden",
        "target/hidden",
        "node_modules/hidden",
        "bin/hidden",
        "excluded/hidden",
    ] {
        project(temp.path(), path, "");
    }
    let mut settings = Settings::default();
    settings.projects.exclude = vec!["EXCLUDED".into()];
    let model = load(temp.path(), &settings);
    assert_eq!(
        model
            .projects
            .iter()
            .map(|p| (&*p.name, p.role.clone(), p.is_extension))
            .collect::<Vec<_>>(),
        [
            ("a/b/ТеСтЫ", ProjectRole::Test, false),
            ("root", ProjectRole::Production, false)
        ]
    );
    assert_eq!(model.unparsed, []);
}

#[test]
fn malformed_missing_and_unsafe_metadata_are_reported_without_panics() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "p",
        "<commonModules>CommonModule.Нет</commonModules><documents>Document../outside</documents><eventSubscriptions>EventSubscription.Ошибка</eventSubscriptions>",
    );
    put(
        temp.path(),
        "p/src/EventSubscriptions/Ошибка/Ошибка.mdo",
        "<EventSubscription uuid=\"e\"><name>Ошибка</name><handler>Модуль.Метод</handler></EventSubscription>",
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.projects.len(), 1);
    assert_eq!(model.metadata_refs, []);
    assert_eq!(
        model
            .unparsed
            .iter()
            .map(|e| (e.file.as_str(), e.reason.as_str()))
            .collect::<Vec<_>>(),
        [
            (
                "p/src/CommonModules/Нет/Нет.mdo",
                "could not read metadata as UTF-8"
            ),
            (
                "p/src/Configuration/Configuration.mdo",
                "invalid metadata object reference"
            ),
            (
                "p/src/EventSubscriptions/Ошибка/Ошибка.mdo",
                "invalid method reference: expected CommonModule.Module.Method"
            ),
        ]
    );
}

#[test]
fn handles_entities_inline_objects_and_all_module_filenames() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    project(
        root,
        ".",
        "<languages uuid=\"lang\"><name>Русский</name></languages><commonForms>CommonForm.Общая</commonForms><commonCommands>CommonCommand.Открыть</commonCommands><constants>Constant.Число</constants><informationRegisters>InformationRegister.Цены</informationRegisters>",
    );
    for (path, xml) in [
        (
            "CommonForms/Общая/Общая.mdo",
            "<CommonForm uuid=\"f\"><name>Общая</name></CommonForm>",
        ),
        (
            "CommonCommands/Открыть/Открыть.mdo",
            "<CommonCommand uuid=\"c\"><name>Открыть</name></CommonCommand>",
        ),
        (
            "Constants/Число/Число.mdo",
            "<Constant uuid=\"n\"><name>Число</name></Constant>",
        ),
        (
            "InformationRegisters/Цены/Цены.mdo",
            "<InformationRegister uuid=\"i\"><name>Цены</name></InformationRegister>",
        ),
    ] {
        put(root, &format!("src/{path}"), xml);
    }
    for path in [
        "CommonForms/Общая/Module.bsl",
        "CommonCommands/Открыть/CommandModule.bsl",
        "Constants/Число/ValueManagerModule.bsl",
        "InformationRegisters/Цены/RecordSetModule.bsl",
        "Configuration/ManagedApplicationModule.bsl",
        "Configuration/OrdinaryApplicationModule.bsl",
        "Configuration/ExternalConnectionModule.bsl",
    ] {
        put(root, &format!("src/{path}"), "");
    }
    let config = root.join("src/Configuration/Configuration.mdo");
    let original = fs::read_text(&config).unwrap();
    put(
        root,
        "src/Configuration/Configuration.mdo",
        &original.replace("Конфигурация", "Конфигурация &amp; &#x451;"),
    );
    let model = load(root, &Settings::default());
    assert_eq!(
        (&*model.projects[0].name, &*model.projects[0].configuration_name),
        (".", "Конфигурация & ё")
    );
    assert_eq!(
        model
            .objects
            .iter()
            .find(|o| o.kind == "Language")
            .map(|o| (&*o.uuid, &*o.name)),
        Some(("lang", "Русский"))
    );
    let kinds: Vec<_> = model
        .objects
        .iter()
        .flat_map(|o| &o.module_files)
        .map(|f| f.kind.clone())
        .collect();
    assert_eq!(
        kinds,
        [
            ModuleKind::CommandModule,
            ModuleKind::FormModule,
            ModuleKind::ApplicationModule,
            ModuleKind::ApplicationModule,
            ModuleKind::ApplicationModule,
            ModuleKind::ValueManagerModule,
            ModuleKind::RecordSetModule
        ]
    );
    assert_eq!(model.unparsed, []);
}

#[test]
fn output_is_identical_across_parallelism_levels() {
    let root = fixtures();
    let load_with = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| load(&root, &Settings::default()))
    };
    assert_eq!(load_with(1), load_with(4));
}

#[test]
fn excludes_also_apply_to_metadata_references_and_module_directories() {
    let mut settings = Settings::default();
    settings.projects.exclude = vec![
        "Рабочий/src/CommonModules/Битый".into(),
        "Рабочий/src/Documents/Заказ/Forms".into(),
        "Рабочий/src/Потерянный.bsl".into(),
    ];
    let model = load(&fixtures(), &settings);
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model
            .objects
            .iter()
            .flat_map(|o| &o.module_files)
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        [
            "yaxunit/src/CommonModules/Проверки/Module.bsl",
            "Рабочий/src/CommonModules/Глобальный/Module.bsl",
            "Рабочий/src/CommonModules/Заимствованный/Module.bsl",
            "Рабочий/src/CommonModules/Свой/Module.bsl",
            "Рабочий/src/Configuration/SessionModule.bsl",
            "Рабочий/src/DataProcessors/Обработка/Commands/Запуск/CommandModule.bsl",
            "Рабочий/src/Documents/Заказ/ManagerModule.bsl",
            "Рабочий/src/Documents/Заказ/ObjectModule.bsl",
        ]
    );
}

#[test]
fn malformed_configurations_do_not_hide_valid_projects() {
    let temp = TempDir::new().unwrap();
    project(temp.path(), "valid", "");
    for (directory, text) in [
        ("empty", ""),
        ("unclosed", "<Configuration uuid=\"id\"><name>Имя</name>"),
        (
            "multiple",
            "<Configuration uuid=\"a\"><name>А</name></Configuration><Configuration uuid=\"b\"><name>Б</name></Configuration>",
        ),
        ("noname", "<Configuration uuid=\"a\"/>"),
        (
            "badentity",
            "<Configuration uuid=\"a\"><name>&unknown;</name></Configuration>",
        ),
        (
            "wrongkind",
            "<CommonModule uuid=\"a\"><name>А</name></CommonModule>",
        ),
    ] {
        put(
            temp.path(),
            &format!("{directory}/src/Configuration/Configuration.mdo"),
            text,
        );
    }
    let model = load(temp.path(), &Settings::default());
    assert_eq!(
        model.projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["valid"]
    );
    assert_eq!(
        model
            .unparsed
            .iter()
            .map(|e| e.reason.as_str())
            .collect::<Vec<_>>(),
        [
            "unknown XML entity",
            "missing or unclosed XML root element",
            "missing or unclosed XML root element",
            "missing object name or UUID",
            "missing or unclosed XML root element",
            "expected a Configuration object",
        ]
    );
}

#[test]
fn metadata_positions_use_crlf_and_lone_cr_and_ignore_unknown_elements() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "p",
        "<scheduledJobs>ScheduledJob.Фон</scheduledJobs>",
    );
    put(
        temp.path(),
        "p/src/ScheduledJobs/Фон/Фон.mdo",
        "<ScheduledJob uuid=\"job\">\r\n<name>Фон</name>\r<unknown><methodName>НеМетод</methodName><name>НеИмя</name></unknown>\n<methodName>CommonModule.Модуль.Работа</methodName></ScheduledJob>",
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model.metadata_refs,
        [MetadataRef {
            object: "ScheduledJob.Фон".into(),
            file: "p/src/ScheduledJobs/Фон/Фон.mdo".into(),
            line: 4,
            handler: "CommonModule.Модуль.Работа".into()
        }]
    );
}

#[test]
fn nested_subsystems_and_forms_without_uuid_remain_distinct_objects() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "p",
        "<subsystems>Subsystem.Раздел</subsystems><documents>Document.Заказ</documents>",
    );
    put(
        temp.path(),
        "p/src/Subsystems/Раздел/Раздел.mdo",
        "<Subsystem uuid=\"parent\"><name>Раздел</name><subsystems>Раздел</subsystems></Subsystem>",
    );
    put(
        temp.path(),
        "p/src/Subsystems/Раздел/Subsystems/Раздел/Раздел.mdo",
        "<Subsystem uuid=\"child\"><name>Раздел</name></Subsystem>",
    );
    put(
        temp.path(),
        "p/src/Documents/Заказ/Заказ.mdo",
        "<Document uuid=\"doc\"><name>Заказ</name><forms><name>Основная</name></forms></Document>",
    );
    put(temp.path(), "p/src/Documents/Заказ/Forms/Основная/Module.bsl", "");
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model
            .subsystems
            .iter()
            .map(|s| s.uuid.as_str())
            .collect::<Vec<_>>(),
        ["parent", "child"]
    );
    assert_eq!(
        model
            .objects
            .iter()
            .map(|o| (o.kind.as_str(), o.name.as_str(), o.uuid.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Configuration", "Конфигурация", "config"),
            ("Document", "Заказ", "doc"),
            ("Document.Заказ/Form", "Основная", ""),
            ("Subsystem", "Раздел", "parent"),
            ("Subsystem.Раздел/Subsystem", "Раздел", "child"),
        ]
    );
    assert_eq!(
        model.objects[2].module_files[0].key.0,
        "p:Document.Заказ/Form.Основная"
    );
}

fn subsystem_fixture() -> bsla_core::ProjectModel {
    let model = load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/subsystems/head"),
        &Settings::default(),
    );
    assert_eq!(model.unparsed, vec![]);
    model
}

#[test]
fn reads_nested_subsystem_full_path_parent_and_command_interface() {
    let model = subsystem_fixture();
    let child = model
        .subsystems
        .iter()
        .find(|s| s.path == "Корень/Первая")
        .unwrap();
    assert_eq!(
        child,
        &bsla_core::Subsystem {
            uuid: "Subsystem-Первая".into(),
            project: "Рабочий".into(),
            path: "Корень/Первая".into(),
            name: "Первая".into(),
            parent: Some("Корень".into()),
            belonging: Belonging::Own,
            content: vec!["CommonModule.Лист".into(), "CommonModule.Общий".into()],
            in_command_interface: true,
        }
    );
    assert!(
        !model
            .subsystems
            .iter()
            .find(|s| s.path == "Корень/Вторая")
            .unwrap()
            .in_command_interface
    );
}

#[test]
fn reads_object_in_two_components_without_inheriting_parent_membership() {
    let model = subsystem_fixture();
    let paths: Vec<_> = model
        .subsystems
        .iter()
        .filter(|s| s.content.iter().any(|object| object == "CommonModule.Общий"))
        .map(|s| s.path.as_str())
        .collect();
    assert_eq!(paths, ["Корень/Вторая", "Корень/Первая"]);
}

#[test]
fn reads_direct_container_content() {
    let model = subsystem_fixture();
    assert_eq!(
        model
            .subsystems
            .iter()
            .find(|s| s.path == "Корень")
            .unwrap()
            .content,
        [
            "CommonModule.Контейнер",
            "CommonModule.Смешанный",
            "Document.Заказ"
        ]
    );
}

#[test]
fn keeps_container_and_adopted_memberships_separate() {
    let model = subsystem_fixture();
    let paths: Vec<_> = model
        .subsystems
        .iter()
        .filter(|s| s.content.iter().any(|object| object == "CommonModule.Смешанный"))
        .map(|s| (s.path.as_str(), s.belonging.clone()))
        .collect();
    assert_eq!(
        paths,
        [("Базовая", Belonging::Adopted), ("Корень", Belonging::Own)]
    );
}

#[test]
fn reads_adopted_subsystem_with_own_objects() {
    let model = subsystem_fixture();
    let subsystem = model.subsystems.iter().find(|s| s.path == "Базовая").unwrap();
    assert_eq!(subsystem.belonging, Belonging::Adopted);
    assert_eq!(
        subsystem.content,
        ["CommonModule.Заимствованный", "CommonModule.Смешанный"]
    );
}

#[test]
fn object_outside_subsystems_remains_in_project_model() {
    let model = subsystem_fixture();
    assert_eq!(
        model
            .objects
            .iter()
            .filter(|o| o.kind == "CommonModule" && o.name == "Вне")
            .map(|o| o.module_files[0].key.0.as_str())
            .collect::<Vec<_>>(),
        ["Рабочий:CommonModule.Вне"]
    );
    assert_eq!(
        model
            .subsystems
            .iter()
            .flat_map(|s| &s.content)
            .filter(|o| o.as_str() == "CommonModule.Вне")
            .count(),
        0
    );
}

#[test]
fn empty_subsystem_is_valid() {
    let model = subsystem_fixture();
    let subsystem = model.subsystems.iter().find(|s| s.path == "Пустая").unwrap();
    assert_eq!(subsystem.content, Vec::<String>::new());
    assert_eq!(
        (&subsystem.parent, &subsystem.belonging),
        (&None, &Belonging::Own)
    );
}

#[test]
fn extension_content_is_not_subsystem_content() {
    let model = subsystem_fixture();
    assert_eq!(
        model
            .subsystems
            .iter()
            .find(|s| s.path == "Расширение")
            .unwrap()
            .content,
        ["CommonModule.Расширение"]
    );
}

#[test]
fn project_without_subsystems_stays_valid() {
    let model = subsystem_fixture();
    assert_eq!(
        model.projects.iter().find(|p| p.name == "yaxunit").unwrap().role,
        ProjectRole::Test
    );
    assert_eq!(
        model.subsystems.iter().filter(|s| s.project == "yaxunit").count(),
        0
    );
    let model = load(&fixtures(), &Settings::default());
    assert_eq!(model.subsystems, vec![]);
}

#[test]
fn missing_subsystem_content_is_reported_at_reference_line_and_kept() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "Рабочий",
        "<subsystems>Subsystem.Пустая</subsystems>",
    );
    put(
        temp.path(),
        "Рабочий/src/Subsystems/Пустая/Пустая.mdo",
        "<Subsystem uuid=\"s\"><name>Пустая</name>\n<extension><content>Extended</content></extension>\n<content>Document.Нет</content></Subsystem>",
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.subsystems[0].content, ["Document.Нет"]);
    assert_eq!(
        model.unparsed,
        vec![bsla_core::UnparsedFile {
            file: "Рабочий/src/Subsystems/Пустая/Пустая.mdo".into(),
            line: Some(3),
            reason: "subsystem membership references missing object Document.Нет".into(),
        }]
    );
}

#[test]
fn subsystem_content_matches_names_without_case_and_normalizes_unicode() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "Рабочий",
        "<commonModules>CommonModule.Й</commonModules><subsystems>Subsystem.Состав</subsystems>",
    );
    put(
        temp.path(),
        "Рабочий/src/CommonModules/Й/Й.mdo",
        "<CommonModule uuid=\"m\"><name>Й</name></CommonModule>",
    );
    put(
        temp.path(),
        "Рабочий/src/Subsystems/Состав/Состав.mdo",
        "<Subsystem xmlns:other=\"urn:other\" uuid=\"s\"><name>Состав</name><content>commonmodule.и\u{306}</content><content>commonmodule.й</content><other:content>Document.Нет</other:content><nested><content>Document.ТожеНет</content></nested></Subsystem>",
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, vec![]);
    assert_eq!(model.subsystems[0].content, ["commonmodule.й"]);
}

#[test]
fn excluded_declared_content_is_distinct_from_missing_content() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "Рабочий",
        "<commonModules>CommonModule.Архив</commonModules><subsystems>Subsystem.Состав</subsystems>",
    );
    put(
        temp.path(),
        "Рабочий/src/CommonModules/Архив/Архив.mdo",
        "<CommonModule uuid=\"test\"><name>Архив</name></CommonModule>",
    );
    put(
        temp.path(),
        "Рабочий/src/Subsystems/Состав/Состав.mdo",
        "<Subsystem uuid=\"test\"><name>Состав</name>\n<content>CommonModule.Архив</content>\n<content>CommonModule.Нет</content></Subsystem>",
    );
    let mut settings = Settings::default();
    settings.projects.exclude = vec!["Рабочий/src/CommonModules/Архив".into()];
    let model = load(temp.path(), &settings);
    assert_eq!(
        model.unparsed,
        [bsla_core::UnparsedFile {
            file: "Рабочий/src/Subsystems/Состав/Состав.mdo".into(),
            line: Some(3),
            reason: "subsystem membership references missing object CommonModule.Нет".into(),
        }]
    );
    assert_eq!(
        model.subsystems[0].content,
        ["CommonModule.Архив", "CommonModule.Нет"]
    );
    assert_eq!(
        model.objects.iter().filter(|o| o.kind == "CommonModule").count(),
        0
    );
}

#[test]
fn subsystem_declaration_reference_and_directory_names_match_in_nfc() {
    for (reference, directory, declared) in [
        ("Й", "Й", "И\u{306}"),
        ("И\u{306}", "Й", "Й"),
        ("Й", "И\u{306}", "Й"),
    ] {
        let temp = TempDir::new().unwrap();
        project(
            temp.path(),
            "Рабочий",
            &format!("<subsystems>Subsystem.{reference}</subsystems>"),
        );
        put(
            temp.path(),
            &format!("Рабочий/src/Subsystems/{directory}/{directory}.mdo"),
            &format!("<Subsystem uuid=\"test\"><name>{declared}</name></Subsystem>"),
        );
        let model = load(temp.path(), &Settings::default());
        assert_eq!(model.unparsed, vec![]);
        assert_eq!(
            model.subsystems,
            [bsla_core::Subsystem {
                uuid: "test".into(),
                project: "Рабочий".into(),
                path: "Й".into(),
                name: "Й".into(),
                parent: None,
                belonging: Belonging::Own,
                content: vec![],
                in_command_interface: false,
            }]
        );
    }
}

#[test]
fn reads_subsystem_uuid_from_configurator_xml_metadata() {
    let temp = TempDir::new().unwrap();
    project(
        temp.path(),
        "Рабочий",
        "<subsystems>Subsystem.Родитель</subsystems>",
    );
    put(
        temp.path(),
        "Рабочий/src/Subsystems/Родитель.xml",
        r#"<?xml version="1.0"?><MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.17"><Subsystem uuid="parent-xml"><Properties><Name>Родитель</Name><IncludeInCommandInterface>true</IncludeInCommandInterface><Content/></Properties><ChildObjects><Subsystem>Лист</Subsystem></ChildObjects></Subsystem></MetaDataObject>"#,
    );
    put(
        temp.path(),
        "Рабочий/src/Subsystems/Родитель/Subsystems/Лист.xml",
        r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Subsystem uuid="leaf-xml"><Properties><Name>Лист</Name><Content/></Properties></Subsystem></MetaDataObject>"#,
    );
    let model = load(temp.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model
            .subsystems
            .iter()
            .map(|s| (s.path.as_str(), s.uuid.as_str(), s.in_command_interface))
            .collect::<Vec<_>>(),
        [
            ("Родитель", "parent-xml", true),
            ("Родитель/Лист", "leaf-xml", false)
        ]
    );
}
