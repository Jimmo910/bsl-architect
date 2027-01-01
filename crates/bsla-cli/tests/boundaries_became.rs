#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Parse EDT and BSL, match revisions and run api-visibility, overridable-call, external-internal-api
//! and architecture. A head call site that was legal in the base under head names gets a separate
//! finding for existing sites.
use bsla_core::*;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Module name, UUID (stable across renames) and source.
type Source<'a> = (&'a str, &'a str, &'a str);
/// Subsystem path (use "/" for nesting), UUID and objects.
type Sub<'a> = (&'a str, &'a str, &'a [&'a str]);

fn m<'a>(name: &'a str, text: &'a str) -> Source<'a> {
    (name, name, text)
}

fn subsystem_file(path: &str, uuid: &str, modules: &[&str], subs: &[Sub<'_>]) -> String {
    let mut children = String::new();
    for (other, _, _) in subs {
        if other.rsplit_once('/').is_some_and(|(parent, _)| parent == path) {
            let name = other.rsplit('/').next().unwrap();
            write!(children, "<subsystems>Subsystem.{name}</subsystems>").unwrap();
        }
    }
    let mut content = String::new();
    for module in modules {
        write!(content, "<content>CommonModule.{module}</content>").unwrap();
    }
    let name = path.rsplit('/').next().unwrap();
    format!("<Subsystem uuid=\"{uuid}\"><name>{name}</name>{children}{content}</Subsystem>")
}

/// Production project with modules and subsystems.
fn snapshot(sources: &[Source<'_>], subs: &[Sub<'_>], settings: &Settings) -> Snapshot {
    snapshot_projects(&[("Рабочий", sources, subs)], settings)
}

/// Production project and a test project matched by the default test pattern.
fn snapshot_with_tests(sources: &[Source<'_>], tests: &[Source<'_>], settings: &Settings) -> Snapshot {
    snapshot_projects(&[("Рабочий", sources, &[]), ("Тесты", tests, &[])], settings)
}

fn snapshot_projects(projects: &[(&str, &[Source<'_>], &[Sub<'_>])], settings: &Settings) -> Snapshot {
    let dir = tempfile::tempdir().unwrap();
    for (project, sources, subs) in projects {
        write_project(dir.path(), project, sources, subs);
    }
    let model = bsla_model::load(dir.path(), settings);
    assert_eq!(model.unparsed, []);
    let own = bsla_bsl::extract(dir.path(), &model, settings);
    assert_eq!(own.unparsed, []);
    assert_eq!(
        own.modules.len(),
        projects
            .iter()
            .map(|(_, sources, _)| sources.len())
            .sum::<usize>()
    );
    let mut result = Snapshot {
        projects: model.projects.clone(),
        object_belongings: model.object_belongings(),
        subsystems: model.subsystems,
        modules: own.modules,
        edges: own.edges,
        ..Default::default()
    };
    result.normalize();
    result
}

fn write_project(root: &std::path::Path, project: &str, sources: &[Source<'_>], subs: &[Sub<'_>]) {
    let src = root.join(project).join("src");
    std::fs::create_dir_all(src.join("Configuration")).unwrap();
    let mut config = String::from(
        "<mdclass:Configuration xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"configuration\"><name>Проверка</name>",
    );
    for (name, uuid, text) in sources {
        write!(config, "<commonModules>CommonModule.{name}</commonModules>").unwrap();
        let module = src.join("CommonModules").join(name);
        std::fs::create_dir_all(&module).unwrap();
        fs::write_text(module.join("Module.bsl"), text).unwrap();
        fs::write_text(
            module.join(format!("{name}.mdo")),
            &format!("<mdclass:CommonModule xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"{uuid}\"><name>{name}</name><server>true</server></mdclass:CommonModule>"),
        )
        .unwrap();
    }
    for (path, uuid, modules) in subs {
        let name = path.rsplit('/').next().unwrap();
        if !path.contains('/') {
            write!(config, "<subsystems>Subsystem.{name}</subsystems>").unwrap();
        }
        // A nested subsystem lives under its parent's Subsystems directory.
        let directory = path
            .split('/')
            .map(|part| format!("{part}/Subsystems"))
            .collect::<Vec<_>>()
            .join("/");
        let directory = directory.strip_suffix("/Subsystems").unwrap().to_owned();
        let target = src.join("Subsystems").join(directory);
        std::fs::create_dir_all(&target).unwrap();
        fs::write_text(
            target.join(format!("{name}.mdo")),
            &subsystem_file(path, uuid, modules, subs),
        )
        .unwrap();
    }
    config.push_str("</mdclass:Configuration>");
    fs::write_text(src.join("Configuration/Configuration.mdo"), &config).unwrap();
}

/// Use base_settings for base metrics and settings for head metrics and rules.
fn compare_with(
    base: &Snapshot,
    head: &Snapshot,
    base_settings: &Settings,
    settings: &Settings,
) -> (DiffResult, bsla_rules::Evaluation) {
    let bm = bsla_graph::metrics(base, base_settings, &BTreeMap::new());
    let hm = bsla_graph::metrics(head, settings, &BTreeMap::new());
    let matched = bsla_diff::match_revisions(base, head, &[]);
    let diff = bsla_diff::diff_with_match(&matched, base, &bm, head, &hm, &[]);
    let result = bsla_rules::evaluate(&bsla_rules::RuleInput {
        head,
        head_metrics: &hm,
        base: Some((base, &bm)),
        diff: Some(&diff),
        settings,
        history: None,
        history_changed_modules: None,
    });
    (diff, result)
}

fn compare(base: &Snapshot, head: &Snapshot, settings: &Settings) -> (DiffResult, bsla_rules::Evaluation) {
    compare_with(base, head, settings, settings)
}

fn only(rules: &[&str]) -> Settings {
    let mut settings = Settings::default();
    settings.rules.retain(|rule, _| rules.contains(&rule.as_str()));
    settings
}

fn boundaries() -> Settings {
    only(&["api-visibility"])
}

fn architecture(groups: &[(&str, &[&str], &[&str])], forbidden: &[(&str, &str, &str)]) -> Settings {
    let mut settings = only(&["architecture"]);
    settings.architecture = ArchitectureSettings {
        groups: groups
            .iter()
            .map(|(name, modules, subsystems)| ArchitectureGroup {
                name: (*name).into(),
                modules: modules.iter().map(|s| (*s).into()).collect(),
                subsystems: subsystems.iter().map(|s| (*s).into()).collect(),
            })
            .collect(),
        forbidden: forbidden
            .iter()
            .map(|(name, from, to)| ArchitectureForbidden {
                name: (*name).into(),
                from: (*from).into(),
                to: (*to).into(),
            })
            .collect(),
        ..Default::default()
    };
    settings
}

/// Compare findings by rule, module, sites and text.
type Shown = (String, String, Vec<(String, u32)>, String);

fn shown(result: &bsla_rules::Evaluation) -> Vec<Shown> {
    result
        .findings
        .iter()
        .map(|f| {
            (
                f.rule.clone(),
                f.module.as_ref().map(|key| key.0.clone()).unwrap_or_default(),
                f.sites.iter().map(|s| (s.file.clone(), s.line)).collect(),
                f.message.clone(),
            )
        })
        .collect()
}

fn expected(rule: &str, module: &str, sites: &[(&str, u32)], message: &str) -> Shown {
    (
        rule.into(),
        format!("Рабочий:CommonModule.{module}"),
        sites
            .iter()
            .map(|(file, line)| (format!("Рабочий/src/CommonModules/{file}/Module.bsl"), *line))
            .collect(),
        message.into(),
    )
}

const PRIVATE: &str =
    "#Область СлужебныеПроцедурыИФункции\nПроцедура Внутренний() Экспорт\nКонецПроцедуры\n#КонецОбласти\n";
const OTHER: &str = "Процедура Другое() Экспорт\nКонецПроцедуры\n";
const LEFT: &str = "Процедура Остаток() Экспорт\n    Сообщить(\"остаток\");\nКонецПроцедуры\n";
const PREPARE: &str = "Процедура Подготовить() Экспорт\n    Обмен.Внутренний();\n    Сообщить(\"подготовка\");\nКонецПроцедуры\n";
const CALL: &str = "Процедура Запуск() Экспорт\n    Обмен.Внутренний();\nКонецПроцедуры\n";

const API_ONE: &str = "Internal method `Обмен.Внутренний` is in region `СлужебныеПроцедурыИФункции`. An existing call from another module became a violation in this MR. A caller or callee moved, a module was renamed, or a method region or subsystem membership changed.";
const API_MANY: &str = "Internal method `Обмен.Внутренний` is in region `СлужебныеПроцедурыИФункции`. Existing calls from other modules became violations in this MR. A caller or callee moved, a module was renamed, or a method region or subsystem membership changed.";
const API_NEW: &str = "Internal method `Обмен.Внутренний` is in region `СлужебныеПроцедурыИФункции`. New calls from other modules:";

#[test]
fn moved_caller_to_another_family_reports_an_old_call() {
    let s = boundaries();
    let base = snapshot(
        &[
            m("Обмен", PRIVATE),
            m("ОбменСлужебный", &format!("{PREPARE}{LEFT}")),
            m("Продажи", OTHER),
            m("ОбменКлиент", OTHER),
        ],
        &[],
        &s,
    );
    let head = snapshot(
        &[
            m("Обмен", PRIVATE),
            m("ОбменСлужебный", LEFT),
            m("Продажи", &format!("{OTHER}{PREPARE}")),
            m("ОбменКлиент", OTHER),
        ],
        &[],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_moved.len(), 1);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    // The existing call was legal in the base family. The move crosses a family boundary.
    assert_eq!(
        shown(&result),
        [expected("api-visibility", "Обмен", &[("Продажи", 4)], API_ONE)]
    );

    // Moving within the family creates no violation.
    let same_family = snapshot(
        &[
            m("Обмен", PRIVATE),
            m("ОбменСлужебный", LEFT),
            m("Продажи", OTHER),
            m("ОбменКлиент", &format!("{OTHER}{PREPARE}")),
        ],
        &[],
        &s,
    );
    let (diff, result) = compare(&base, &same_family, &s);
    assert_eq!(diff.methods_moved.len(), 1);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(shown(&result), []);
}

#[test]
fn moved_method_keeps_its_old_violation() {
    let s = boundaries();
    let prepare = "Процедура Подготовить() Экспорт\n    Скрытый.Внутренний();\n    Обмен.Внутренний();\nКонецПроцедуры\n";
    let base = snapshot(
        &[
            m("Обмен", PRIVATE),
            m("Скрытый", PRIVATE),
            m("ОбменСлужебный", &format!("{prepare}{LEFT}")),
            m("Продажи", OTHER),
        ],
        &[],
        &s,
    );
    let head = snapshot(
        &[
            m("Обмен", PRIVATE),
            m("Скрытый", PRIVATE),
            m("ОбменСлужебный", LEFT),
            m("Продажи", &format!("{OTHER}{prepare}")),
        ],
        &[],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_moved.len(), 1);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    // The first call already violated the rule in the base. The second was within the same family.
    assert_eq!(
        shown(&result),
        [expected("api-visibility", "Обмен", &[("Продажи", 5)], API_ONE)]
    );
}

#[test]
fn target_moved_into_service_region_reports_old_callers() {
    let s = boundaries();
    let public =
        "#Область ПрограммныйИнтерфейс\nПроцедура Внутренний() Экспорт\nКонецПроцедуры\n#КонецОбласти\n";
    let base = snapshot(&[m("Обмен", public), m("Печать", CALL)], &[], &s);
    let head = snapshot(&[m("Обмен", PRIVATE), m("Печать", CALL)], &[], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(
        shown(&result),
        [expected("api-visibility", "Обмен", &[("Печать", 2)], API_ONE)]
    );
}

#[test]
fn new_and_old_sites_of_one_target_are_two_findings() {
    let s = boundaries();
    let two = "Процедура Подготовить() Экспорт\n    Обмен.Внутренний();\n    Сообщить(\"подготовка\");\n    Обмен.Внутренний();\nКонецПроцедуры\n";
    let three = "Процедура Подготовить() Экспорт\n    Обмен.Внутренний();\n    Сообщить(\"подготовка\");\n    Обмен.Внутренний();\n    Обмен.Внутренний();\nКонецПроцедуры\n";
    let base = snapshot(
        &[
            m("Обмен", PRIVATE),
            m("ОбменСлужебный", &format!("{two}{LEFT}")),
            m("Продажи", OTHER),
        ],
        &[],
        &s,
    );
    let head = snapshot(
        &[
            m("Обмен", PRIVATE),
            m("ОбменСлужебный", LEFT),
            m("Продажи", &format!("{three}{OTHER}")),
        ],
        &[],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    // Two existing calls match by exact coordinates. Only the third call on the last body line is new.
    assert_eq!(diff.sites_added.iter().map(|e| e.line).collect::<Vec<_>>(), [5]);
    // Message text breaks ties between equal keys, so "Existing" sorts before "New".
    assert_eq!(
        shown(&result),
        [
            expected(
                "api-visibility",
                "Обмен",
                &[("Продажи", 2), ("Продажи", 4)],
                API_MANY
            ),
            expected("api-visibility", "Обмен", &[("Продажи", 5)], API_NEW),
        ]
    );
}

#[test]
fn added_violating_call_is_reported_when_an_old_violation_disappears() {
    let s = boundaries();
    let moved = "Процедура А() Экспорт\n    Т.Внутренний();\nКонецПроцедуры\n";
    let added = "Процедура Б() Экспорт\n    Сообщить(\"другое\");\n    Т.Внутренний();\nКонецПроцедуры\n";
    let base = snapshot(
        &[
            m("Т", PRIVATE),
            m("ТКлиент", OTHER),
            m("Х", &format!("{moved}{OTHER}")),
        ],
        &[],
        &s,
    );
    let head = snapshot(
        &[
            m("Т", PRIVATE),
            m("ТКлиент", &format!("{OTHER}{moved}")),
            m("Х", &format!("{added}{OTHER}")),
        ],
        &[],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(
        diff.sites_added
            .iter()
            .map(|e| (e.file.as_str(), e.line))
            .collect::<Vec<_>>(),
        [("Рабочий/src/CommonModules/Х/Module.bsl", 3)]
    );
    // Moving within the same family clears the existing violation, but the added call is a new site.
    assert_eq!(
        shown(&result),
        [expected(
            "api-visibility",
            "Т",
            &[("Х", 3)],
            "Internal method `Т.Внутренний` is in region `СлужебныеПроцедурыИФункции`. New calls from other modules:"
        )]
    );
}

#[test]
fn object_left_a_shared_component_reports_old_call() {
    let s = boundaries();
    let sources = [m("Обмен", PRIVATE), m("Печать", CALL), m("Третий", OTHER)];
    let base = snapshot(
        &sources,
        &[
            ("Общая", "u-общая", &["Печать", "Обмен"]),
            ("Другая", "u-другая", &["Третий"]),
        ],
        &s,
    );
    let head = snapshot(
        &sources,
        &[
            ("Общая", "u-общая", &["Обмен"]),
            ("Другая", "u-другая", &["Третий", "Печать"]),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(
        shown(&result),
        [expected("api-visibility", "Обмен", &[("Печать", 2)], API_ONE)]
    );
}

#[test]
fn created_subsystems_do_not_turn_old_calls_into_violations() {
    // Splitting a leaf into children makes it a container under head names. No component is shared.
    let s = boundaries();
    let sources = [m("Обмен", PRIVATE), m("Печать", CALL)];
    let base = snapshot(&sources, &[("А", "u-а", &["Печать", "Обмен"])], &s);
    let head = snapshot(
        &sources,
        &[
            ("А", "u-а", &[]),
            ("А/Печать", "u-а-печать", &["Печать"]),
            ("А/Обмен", "u-а-обмен", &["Обмен"]),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(shown(&result), []);

    // The MR adds the constraint and its group's subsystem. The call already existed.
    let contract = architecture(
        &[("Верх", &["Первый"], &[]), ("Низ", &[], &["Новая"])],
        &[("Запрет", "Верх", "Низ")],
    );
    let first = "Процедура Пуск() Экспорт\n    Второй.Пуск();\nКонецПроцедуры\n";
    let second = "Процедура Пуск() Экспорт\nКонецПроцедуры\n";
    let sources = [m("Первый", first), m("Второй", second)];
    let base = snapshot(&sources, &[], &contract);
    let head = snapshot(&sources, &[("Новая", "u-новая", &["Второй"])], &contract);
    let (diff, result) = compare(&base, &head, &contract);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(head.subsystems.len(), 1);
    assert_eq!(shown(&result), []);
}

#[test]
fn module_renamed_to_overridable_reports_old_calls() {
    let s = only(&["overridable-call"]);
    let body = "Процедура Дополнить() Экспорт\n    Сообщить(\"доп\");\nКонецПроцедуры\n";
    let caller =
        |target: &str| format!("Процедура Запуск() Экспорт\n    {target}.Дополнить();\nКонецПроцедуры\n");
    let base = snapshot(
        &[("ОбменДоп", "u-доп", body), m("Печать", &caller("ОбменДоп"))],
        &[],
        &s,
    );
    let head = snapshot(
        &[
            ("ОбменПереопределяемый", "u-доп", body),
            m("Печать", &caller("ОбменПереопределяемый")),
        ],
        &[],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.modules_renamed.len(), 1);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(
        shown(&result),
        [expected(
            "overridable-call",
            "ОбменПереопределяемый",
            &[("Печать", 2)],
            "Only its own library should call an overridable module. Here, an existing call to `ОбменПереопределяемый.Дополнить` from another library became a violation in this MR because a caller or callee moved or a module was renamed."
        )]
    );

    // The same call from within the family remains legal.
    let base = snapshot(
        &[("ОбменДоп", "u-доп", body), m("ОбменСервер", &caller("ОбменДоп"))],
        &[],
        &s,
    );
    let head = snapshot(
        &[
            ("ОбменПереопределяемый", "u-доп", body),
            m("ОбменСервер", &caller("ОбменПереопределяемый")),
        ],
        &[],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.modules_renamed.len(), 1);
    assert_eq!(shown(&result), []);

    // Two existing calls from one module yield one finding in the plural.
    let twice = |target: &str| {
        format!(
            "Процедура Запуск() Экспорт\n    {target}.Дополнить();\n    {target}.Дополнить();\nКонецПроцедуры\n"
        )
    };
    let base = snapshot(
        &[("ОбменДоп", "u-доп", body), m("Печать", &twice("ОбменДоп"))],
        &[],
        &s,
    );
    let head = snapshot(
        &[
            ("ОбменПереопределяемый", "u-доп", body),
            m("Печать", &twice("ОбменПереопределяемый")),
        ],
        &[],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(
        shown(&result),
        [expected(
            "overridable-call",
            "ОбменПереопределяемый",
            &[("Печать", 2), ("Печать", 3)],
            "Only its own library should call an overridable module. Here, existing calls to `ОбменПереопределяемый.Дополнить` from other libraries became violations in this MR because a caller or callee moved or a module was renamed."
        )]
    );
}

#[test]
fn external_masks_changed_in_mr_do_not_report_old_calls() {
    let head_settings = only(&["external-internal-api"]);
    let mut base_settings = head_settings.clone();
    base_settings.boundaries.internal_modules = Vec::new();
    let old = "Процедура Запуск() Экспорт\n    ХСлужебный.Получить();\nКонецПроцедуры\n";
    let added = "Процедура Добавлено() Экспорт\n    Сообщить(\"новый\");\n    ХСлужебный.Получить();\nКонецПроцедуры\n";
    let base = snapshot(&[m("Чужой", old)], &[], &base_settings);
    let same = snapshot(&[m("Чужой", old)], &[], &head_settings);
    // Only the head masks make the existing call internal. The target is unchanged, so there is no
    // finding.
    let (diff, result) = compare_with(&base, &same, &base_settings, &head_settings);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(shown(&result), []);

    let head = snapshot(&[m("Чужой", &format!("{old}{added}"))], &[], &head_settings);
    let (diff, result) = compare_with(&base, &head, &base_settings, &head_settings);
    assert_eq!(diff.sites_added.len(), 1);
    assert_eq!(
        shown(&result),
        [expected(
            "external-internal-api",
            "Чужой",
            &[("Чужой", 6)],
            "A configuration update can change the interface of internal module `ХСлужебный` without warning. New calls to this base configuration module:"
        )]
    );
}

const FORBIDDEN_DOWN: &str =
    "forbidden direction: `Низ` must not call `Верх` (call from `Второй` to `Первый`).";
const ARCHITECTURE_ONE: &str = "An existing call became a violation in this MR because a caller or callee moved or subsystem membership changed.";

const ARCHITECTURE_MANY: &str = "Existing calls became violations in this MR because a caller or callee moved or subsystem membership changed.";

#[test]
fn architecture_method_moved_into_a_forbidden_group_reports_old_call() {
    let s = architecture(
        &[("Верх", &["Первый"], &[]), ("Низ", &["Второй"], &[])],
        &[("Запрет", "Низ", "Верх")],
    );
    let start = "Процедура Пуск() Экспорт\nКонецПроцедуры\n";
    let prepare = "Процедура Готовить() Экспорт\n    Первый.Пуск();\nКонецПроцедуры\n";
    let base = snapshot(
        &[
            m("Первый", start),
            m("Второй", OTHER),
            m("Сервис", &format!("{prepare}{LEFT}")),
        ],
        &[],
        &s,
    );
    let head = snapshot(
        &[
            m("Первый", start),
            m("Второй", &format!("{OTHER}{prepare}")),
            m("Сервис", LEFT),
        ],
        &[],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.methods_moved.len(), 1);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(
        shown(&result),
        [expected(
            "architecture",
            "Второй",
            &[("Второй", 4)],
            &format!("Contract `Запрет` violated: {FORBIDDEN_DOWN} {ARCHITECTURE_ONE}")
        )]
    );

    // Two existing calls between the same modules yield one finding in the plural.
    let twice = "Процедура Готовить() Экспорт\n    Первый.Пуск();\n    Первый.Пуск();\nКонецПроцедуры\n";
    let base = snapshot(
        &[
            m("Первый", start),
            m("Второй", OTHER),
            m("Сервис", &format!("{twice}{LEFT}")),
        ],
        &[],
        &s,
    );
    let head = snapshot(
        &[
            m("Первый", start),
            m("Второй", &format!("{OTHER}{twice}")),
            m("Сервис", LEFT),
        ],
        &[],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(
        shown(&result),
        [expected(
            "architecture",
            "Второй",
            &[("Второй", 4), ("Второй", 5)],
            &format!("Contract `Запрет` violated: {FORBIDDEN_DOWN} {ARCHITECTURE_MANY}")
        )]
    );
}

#[test]
fn architecture_object_added_to_existing_subsystem_reports_only_the_new_contract() {
    let s = architecture(
        &[
            ("Верх", &["Первый"], &[]),
            ("Низ", &[], &["Б"]),
            ("Дочерняя", &[], &["В"]),
        ],
        &[("Запрет", "Верх", "Низ"), ("Вторая", "Верх", "Дочерняя")],
    );
    let first = "Процедура Пуск() Экспорт\n    Второй.Пуск();\nКонецПроцедуры\n";
    let second = "Процедура Пуск() Экспорт\nКонецПроцедуры\n";
    let sources = [m("Первый", first), m("Второй", second), m("Запасной", second)];
    let base = snapshot(
        &sources,
        &[
            ("А", "u-а", &["Первый"]),
            ("Б", "u-б", &["Второй"]),
            ("В", "u-в", &["Запасной"]),
        ],
        &s,
    );
    let head = snapshot(
        &sources,
        &[
            ("А", "u-а", &["Первый"]),
            ("Б", "u-б", &["Второй"]),
            ("В", "u-в", &["Запасной", "Второй"]),
        ],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    // The pair violated only the first constraint in the base. The second violation still counts.
    assert_eq!(
        shown(&result),
        [expected(
            "architecture",
            "Первый",
            &[("Первый", 2)],
            &format!(
                "Contract `Вторая` violated: forbidden direction: `Верх` must not call `Дочерняя` (call from `Первый` to `Второй`). {ARCHITECTURE_ONE}"
            )
        )]
    );
}

#[test]
fn architecture_renames_and_new_contracts_report_nothing() {
    let first = "Процедура Пуск() Экспорт\n    Второй.Пуск();\nКонецПроцедуры\n";
    let second = "Процедура Пуск() Экспорт\nКонецПроцедуры\n";

    // Rename the subsystem with the same UUID and update the path in settings.
    let s = architecture(
        &[("Верх", &["Первый"], &[]), ("Низ", &[], &["Новая"])],
        &[("Запрет", "Верх", "Низ")],
    );
    let sources = [m("Первый", first), m("Второй", second)];
    let base = snapshot(&sources, &[("Старая", "u-подсистема", &["Второй"])], &s);
    let head = snapshot(&sources, &[("Новая", "u-подсистема", &["Второй"])], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.subsystems_renamed.len(), 1);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(shown(&result), []);

    // Rename the module by UUID, use its new name as the group mask and add the constraint in the MR.
    let s = architecture(
        &[("Клиент", &["Новый"], &[]), ("Цель", &["Второй"], &[])],
        &[("Запрет", "Клиент", "Цель")],
    );
    let base = snapshot(
        &[("Старый", "u-модуль", first), m("Второй", second)],
        &[],
        &Settings::default(),
    );
    let head = snapshot(&[("Новый", "u-модуль", first), m("Второй", second)], &[], &s);
    let (diff, result) = compare_with(&base, &head, &Settings::default(), &s);
    assert_eq!(diff.modules_renamed.len(), 1);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(shown(&result), []);

    // Add the constraint in the MR with no other changes.
    let s = architecture(
        &[("Верх", &["Первый"], &[]), ("Низ", &["Второй"], &[])],
        &[("Запрет", "Верх", "Низ")],
    );
    let base = snapshot(&sources, &[], &Settings::default());
    let head = snapshot(&sources, &[], &s);
    let (diff, result) = compare_with(&base, &head, &Settings::default(), &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(shown(&result), []);
}

#[test]
fn test_project_callers_are_ignored_by_api_visibility_but_counted_by_overridable_call() {
    // Test projects may call internal methods even after a move into the internal interface area.
    let s = only(&["api-visibility"]);
    let public =
        "#Область ПрограммныйИнтерфейс\nПроцедура Внутренний() Экспорт\nКонецПроцедуры\n#КонецОбласти\n";
    let base = snapshot_with_tests(&[m("Обмен", public)], &[m("Проверки", CALL)], &s);
    let head = snapshot_with_tests(&[m("Обмен", PRIVATE)], &[m("Проверки", CALL)], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(shown(&result), []);

    // Calls to overridable modules from test projects still violate the rule.
    let s = only(&["overridable-call"]);
    let body = "Процедура Дополнить() Экспорт\n    Сообщить(\"доп\");\nКонецПроцедуры\n";
    let caller =
        |target: &str| format!("Процедура Запуск() Экспорт\n    {target}.Дополнить();\nКонецПроцедуры\n");
    let base = snapshot_with_tests(
        &[("ОбменДоп", "u-доп", body)],
        &[m("Проверки", &caller("ОбменДоп"))],
        &s,
    );
    let head = snapshot_with_tests(
        &[("ОбменПереопределяемый", "u-доп", body)],
        &[m("Проверки", &caller("ОбменПереопределяемый"))],
        &s,
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(
        shown(&result),
        [(
            "overridable-call".to_owned(),
            "Рабочий:CommonModule.ОбменПереопределяемый".to_owned(),
            vec![("Тесты/src/CommonModules/Проверки/Module.bsl".to_owned(), 2)],
            "Only its own library should call an overridable module. Here, an existing call to `ОбменПереопределяемый.Дополнить` from another library became a violation in this MR because a caller or callee moved or a module was renamed.".to_owned()
        )]
    );
}

/// Whole-project violations at the head revision, keyed by constraint, caller, callee and callee group.
fn head_contract_violations(
    head: &Snapshot,
    settings: &Settings,
) -> Vec<(String, String, String, Option<String>)> {
    bsla_graph::metrics(head, settings, &BTreeMap::new())
        .components
        .contract_violations
        .into_iter()
        .map(|v| (v.contract, v.from.0, v.to.0, v.to_group))
        .collect()
}

#[test]
fn architecture_subsystem_moved_under_another_parent_reports_nothing() {
    // Reparenting a subsystem creates no new violation. The matched base subsystem takes the head path
    // and parent but retains base membership, so the constraint already applied in the base.
    let first = "Процедура Пуск() Экспорт\n    Второй.Пуск();\nКонецПроцедуры\n";
    let second = "Процедура Пуск() Экспорт\nКонецПроцедуры\n";
    let s = architecture(
        &[("Верх", &["Первый"], &[]), ("Низ", &[], &["Новый/Д"])],
        &[("Запрет", "Верх", "Низ")],
    );
    let sources = [m("Первый", first), m("Второй", second)];
    let base = snapshot(
        &sources,
        &[("Старый", "u-старый", &[]), ("Старый/Д", "u-д", &["Второй"])],
        &s,
    );
    let head = snapshot(
        &sources,
        &[
            ("Старый", "u-старый", &[]),
            ("Новый", "u-новый", &[]),
            ("Новый/Д", "u-д", &["Второй"]),
        ],
        &s,
    );
    // The head call violates the constraint and counts as existing debt in whole-project mode.
    assert_eq!(
        head_contract_violations(&head, &s),
        [(
            "Запрет".to_owned(),
            "Рабочий:CommonModule.Первый".to_owned(),
            "Рабочий:CommonModule.Второй".to_owned(),
            Some("Низ".to_owned())
        )]
    );
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.subsystems_renamed.len(), 1);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(shown(&result), []);
}

#[test]
fn deleted_subsystem_keeps_its_base_composition_for_old_calls() {
    // An unmatched deleted subsystem keeps its base path and membership. The caller and target shared
    // that component in the base. Deleting it makes the existing call a violation.
    let s = boundaries();
    let sources = [m("Обмен", PRIVATE), m("Печать", CALL), m("Третий", OTHER)];
    let base = snapshot(&sources, &[("Общая", "u-общая", &["Печать", "Обмен"])], &s);
    let head = snapshot(&sources, &[], &s);
    assert_eq!(head.subsystems.len(), 0);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(
        shown(&result),
        [expected("api-visibility", "Обмен", &[("Печать", 2)], API_ONE)]
    );

    // Without the caller, the deleted subsystem was never shared. The base call already violated the
    // rule.
    let base = snapshot(&sources, &[("Общая", "u-общая", &["Третий", "Обмен"])], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(shown(&result), []);
}

#[test]
fn module_renamed_into_another_family_reports_an_old_api_visibility_call() {
    // A rename across families makes an existing call violate api-visibility. Each revision derives the
    // family from its own module name.
    let s = boundaries();
    let base = snapshot(&[("ОбменКлиент", "u-вызов", CALL), m("Обмен", PRIVATE)], &[], &s);
    let head = snapshot(&[("Печать", "u-вызов", CALL), m("Обмен", PRIVATE)], &[], &s);
    let (diff, result) = compare(&base, &head, &s);
    assert_eq!(diff.modules_renamed.len(), 1);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(
        shown(&result),
        [expected("api-visibility", "Обмен", &[("Печать", 2)], API_ONE)]
    );

    // Renaming within the family creates no violation.
    let same_family = snapshot(&[("ОбменСервер", "u-вызов", CALL), m("Обмен", PRIVATE)], &[], &s);
    let (diff, result) = compare(&base, &same_family, &s);
    assert_eq!(diff.modules_renamed.len(), 1);
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(shown(&result), []);
}
