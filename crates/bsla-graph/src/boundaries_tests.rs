use super::*;

fn module(value: &str) -> Module {
    Module {
        key: ModuleKey::new("Рабочий", &format!("CommonModule.{value}"), None),
        project: "Рабочий".into(),
        owner: format!("CommonModule.{value}"),
        name: value.into(),
        kind: ModuleKind::CommonModule,
        path: format!("{value}.bsl"),
        methods: vec![Method {
            name: "Получить".into(),
            export: true,
            visibility: Visibility::Private,
            regions: vec!["СлужебныеПроцедурыИФункции".into()],
            name_line: 2,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn snapshot(modules: Vec<Module>) -> Snapshot {
    Snapshot {
        projects: vec![Project {
            name: "Рабочий".into(),
            role: ProjectRole::Production,
            configuration_name: "Рабочий".into(),
            uuid: "проект".into(),
            is_extension: true,
            name_prefix: None,
        }],
        object_belongings: modules
            .iter()
            .map(|m| (format!("{}:{}", m.project, m.owner), m.belonging.clone()))
            .collect(),
        modules,
        ..Default::default()
    }
}

fn call(from: &Module, to: &Module, line: u32) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Own,
        from_module: Some(from.key.clone()),
        from_method: Some("Получить".into()),
        from_object: None,
        to: Target::Internal {
            module: to.key.clone(),
            method: "Получить".into(),
        },
        file: from.path.clone(),
        line,
        col: 0,
        method_line: line,
        method_col: 4,
        method_end_col: 12,
    }
}

fn subsystem(path: &str, parent: Option<&str>, modules: &[&Module]) -> Subsystem {
    Subsystem {
        project: "Рабочий".into(),
        path: path.into(),
        name: path.into(),
        parent: parent.map(String::from),
        belonging: Belonging::Own,
        content: modules.iter().map(|m| m.owner.clone()).collect(),
        in_command_interface: false,
        ..Default::default()
    }
}

#[test]
fn private_calls_distinguish_family_component_container_none_and_tests() {
    let target = module("Расчёт");
    let family = module("РАСЧЁТКлиент");
    let component = module("Сосед");
    let container = module("Печать");
    let outside = module("Обмен");
    let mut test = module("Проверки");
    test.role = ProjectRole::Test;
    let mut s = snapshot(vec![
        target.clone(),
        family.clone(),
        component.clone(),
        container.clone(),
        outside.clone(),
        test.clone(),
    ]);
    s.subsystems = vec![
        subsystem("Всё", None, &[&target, &container]),
        subsystem("Всё/Часть", Some("Всё"), &[&target, &component]),
    ];
    s.edges = [&family, &component, &container, &outside, &test]
        .iter()
        .enumerate()
        .map(|(i, m)| call(m, &target, i as u32 + 3))
        .collect();
    s.edges.push(call(&target, &target, 9));
    let b = report(&s, &Settings::default());
    let mut actual: Vec<_> = b
        .private_calls
        .iter()
        .map(|c| (c.from.clone(), c.test, c.exempt.as_deref()))
        .collect();
    actual.sort();
    let mut expected = vec![
        (family.key, false, Some("family")),
        (component.key, false, Some("component")),
        (container.key, false, None),
        (outside.key, false, None),
        (test.key, true, None),
    ];
    expected.sort();
    assert_eq!(actual, expected);
    s.subsystems.clear();
    assert_eq!(
        report(&s, &Settings::default())
            .private_calls
            .iter()
            .filter(|c| c.exempt.as_deref() == Some("component"))
            .count(),
        0
    );
}

#[test]
fn private_requires_export_own_target_and_call_but_internal_api_is_allowed() {
    let from = module("Печать");
    let to = module("Обмен");
    for (visibility, export, belonging, kind, count) in [
        (Visibility::Private, true, Belonging::Own, EdgeKind::Call, 1),
        (Visibility::Internal, true, Belonging::Own, EdgeKind::Call, 0),
        (Visibility::Public, true, Belonging::Own, EdgeKind::Call, 0),
        (Visibility::Private, false, Belonging::Own, EdgeKind::Call, 0),
        (Visibility::Private, true, Belonging::Adopted, EdgeKind::Call, 0),
        (Visibility::Private, true, Belonging::Own, EdgeKind::ByName, 0),
    ] {
        let mut target = to.clone();
        target.methods[0].visibility = visibility;
        target.methods[0].export = export;
        target.belonging = belonging;
        let mut s = snapshot(vec![from.clone(), target.clone()]);
        let mut e = call(&from, &target, 3);
        e.kind = kind;
        s.edges.push(e);
        assert_eq!(report(&s, &Settings::default()).private_calls.len(), count);
    }
}

#[test]
fn overridable_has_two_directions_family_and_adopted_exclusions() {
    for suffix in ["Переопределяемый", "Overridable"] {
        let target = module(&format!("Обмен{suffix}"));
        let from = module("Печать");
        let family = module("ОбменКлиент");
        let mut s = snapshot(vec![target.clone(), from.clone(), family.clone()]);
        s.edges = vec![
            call(&from, &target, 3),
            call(&target, &from, 4),
            call(&family, &target, 5),
            call(&target, &family, 6),
        ];
        let b = report(&s, &Settings::default());
        assert_eq!(
            b.overridable_calls.iter().map(|c| c.line).collect::<Vec<_>>(),
            vec![3]
        );
        assert_eq!(
            b.overridable_dependencies
                .iter()
                .map(|c| c.line)
                .collect::<Vec<_>>(),
            vec![4]
        );
        s.modules[0].belonging = Belonging::Adopted;
        s.modules[0].methods[0].extension_hook = true;
        let b = report(&s, &Settings::default());
        assert_eq!(
            (
                b.overridable_calls,
                b.overridable_dependencies,
                b.overridable_shape
            ),
            (vec![], vec![], vec![])
        );
    }
}

#[test]
fn overridable_shape_is_only_exported_procedures_and_both_call_directions_are_recorded() {
    let a = module("ОбменПереопределяемый");
    let b = module("ПечораПереопределяемый");
    let mut s = snapshot(vec![a.clone(), b.clone()]);
    s.edges.push(call(&a, &b, 3));
    for (export, kind, count) in [
        (true, MethodKind::Procedure, 0),
        (false, MethodKind::Procedure, 1),
        (true, MethodKind::Function, 1),
        (false, MethodKind::Function, 1),
    ] {
        s.modules[0].methods[0].export = export;
        s.modules[0].methods[0].kind = kind;
        let r = report(&s, &Settings::default());
        assert_eq!(r.overridable_shape.len(), count);
        assert_eq!(
            r.overridable_calls.iter().map(|c| c.line).collect::<Vec<_>>(),
            vec![3]
        );
        assert_eq!(
            r.overridable_dependencies
                .iter()
                .map(|c| c.line)
                .collect::<Vec<_>>(),
            vec![3]
        );
    }
}

#[test]
fn external_masks_and_allowed_preserve_all_evidence() {
    let a = module("Печать");
    let b = module("ОбменСлужебный");
    let mut s = snapshot(vec![a.clone(), b.clone()]);
    s.edges.push(call(&a, &b, 2));
    for (i, external) in ["ХСлужебный", "xINTERNALclient", "ОбщегоНазначения"]
        .iter()
        .enumerate()
    {
        let mut e = call(&a, &b, i as u32 + 3);
        e.to = Target::External {
            module: (*external).into(),
            method: "Получить".into(),
        };
        s.edges.push(e);
    }
    let mut settings = Settings::default();
    assert_eq!(
        report(&s, &settings)
            .external_internal
            .iter()
            .map(|c| c.line)
            .collect::<Vec<_>>(),
        vec![4, 3]
    );
    settings.boundaries.allowed = vec!["хслужебный.получи?ь".into(), "*Internal*".into()];
    assert_eq!(
        report(&s, &settings)
            .external_internal
            .iter()
            .map(|c| c.exempt.clone())
            .collect::<Vec<_>>(),
        vec![
            Some("boundaries.allowed: *Internal*".into()),
            Some("boundaries.allowed: хслужебный.получи?ь".into())
        ]
    );
    settings.boundaries.internal_modules = vec!["Общего*".into()];
    assert_eq!(
        report(&s, &settings)
            .external_internal
            .iter()
            .map(|c| c.module.as_str())
            .collect::<Vec<_>>(),
        vec!["ОбщегоНазначения"]
    );
}

#[test]
fn export_outside_requires_standard_regions_and_ignores_hooks_metadata_forms_adopted_and_tests() {
    let mut a = module("Обмен");
    a.methods.extend([
        Method {
            name: "Открытый".into(),
            export: true,
            visibility: Visibility::Public,
            ..Default::default()
        },
        Method {
            name: "Соседний".into(),
            export: true,
            visibility: Visibility::Other,
            name_line: 8,
            ..Default::default()
        },
        Method {
            name: "ДругойЭкспорт".into(),
            export: true,
            visibility: Visibility::Other,
            name_line: 12,
            ..Default::default()
        },
        Method {
            name: "БезОбласти".into(),
            export: true,
            name_line: 9,
            ..Default::default()
        },
        Method {
            name: "Перехват".into(),
            export: true,
            extension_hook: true,
            name_line: 10,
            ..Default::default()
        },
    ]);
    let mut s = snapshot(vec![a.clone()]);
    let mut e = call(&a, &a, 20);
    e.kind = EdgeKind::Metadata;
    e.to = Target::Internal {
        module: a.key.clone(),
        method: "Соседний".into(),
    };
    s.edges.push(e);
    assert_eq!(
        report(&s, &Settings::default())
            .exports_outside_api
            .iter()
            .map(|m| (m.method.as_str(), m.line))
            .collect::<Vec<_>>(),
        vec![("БезОбласти", 9), ("ДругойЭкспорт", 12), ("Получить", 2)]
    );
    for m in &mut s.modules[0].methods {
        m.visibility = Visibility::None;
    }
    assert_eq!(report(&s, &Settings::default()).exports_outside_api, vec![]);
    for (kind, belonging, role) in [
        (ModuleKind::FormModule, Belonging::Own, ProjectRole::Production),
        (
            ModuleKind::CommonModule,
            Belonging::Adopted,
            ProjectRole::Production,
        ),
        (ModuleKind::CommonModule, Belonging::Own, ProjectRole::Test),
    ] {
        s.modules[0] = a.clone();
        s.modules[0].kind = kind;
        s.modules[0].belonging = belonging;
        s.modules[0].role = role;
        assert_eq!(report(&s, &Settings::default()).exports_outside_api, vec![]);
    }
}

#[test]
fn reports_are_invariant_to_input_order_and_keep_distinct_sites_on_one_line() {
    let a = module("Печать");
    let b = module("Обмен");
    let mut s = snapshot(vec![a.clone(), b.clone()]);
    s.edges = vec![call(&a, &b, 3), call(&a, &b, 3), call(&b, &a, 4)];
    s.edges[1].col = 30;
    let r = report(&s, &Settings::default());
    s.edges.reverse();
    s.modules.reverse();
    assert_eq!(report(&s, &Settings::default()), r);
    assert_eq!(r.private_calls.len(), 3);
    assert_eq!(
        crate::metrics(&s, &Settings::default(), &BTreeMap::new()).boundaries,
        r
    );
}

#[test]
fn common_component_exempts_private_api_but_never_overridable_calls() {
    let caller = module("Печать");
    let target = module("ОбменПереопределяемый");
    let mut s = snapshot(vec![caller.clone(), target.clone()]);
    s.subsystems = vec![subsystem("Общая", None, &[&caller, &target])];
    s.edges = vec![call(&caller, &target, 3)];
    let b = report(&s, &Settings::default());
    assert_eq!(b.private_calls[0].exempt.as_deref(), Some("component"));
    assert_eq!(b.overridable_calls.len(), 1);
    assert_eq!(b.overridable_calls[0].exempt, None);
}

#[test]
fn external_module_masks_cannot_match_method_suffix_and_by_name_is_kept() {
    let caller = module("Печать");
    let mut s = snapshot(vec![caller.clone()]);
    let mut e = call(&caller, &caller, 4);
    e.to = Target::External {
        module: "ОбменСлужебный".into(),
        method: "ПолучитьКлиент".into(),
    };
    e.kind = EdgeKind::ByName;
    e.form = CallForm::NameArgument;
    s.edges = vec![e];
    let mut settings = Settings::default();
    for (mask, exempt) in [
        ("*Клиент", None),
        ("Обмен*", Some("boundaries.allowed: Обмен*")),
        ("Обмен*.Получить*", Some("boundaries.allowed: Обмен*.Получить*")),
        ("Другой*.Получить*", None),
        ("Обмен*.Записать*", None),
    ] {
        settings.boundaries.allowed = vec![mask.into()];
        let r = report(&s, &settings);
        assert_eq!(
            r.external_internal,
            vec![ExternalBoundaryCall {
                from: caller.key.clone(),
                module: "ОбменСлужебный".into(),
                method: "ПолучитьКлиент".into(),
                file: caller.path.clone(),
                line: 4,
                exempt: exempt.map(String::from),
                ..Default::default()
            }]
        );
    }
}

#[test]
fn test_caller_keeps_incoming_overridable_site() {
    let mut caller = module("ПроверкиПечати");
    caller.role = ProjectRole::Test;
    let target = module("ОбменПереопределяемый");
    let mut s = snapshot(vec![caller.clone(), target.clone()]);
    s.edges = vec![call(&caller, &target, 7)];
    let r = report(&s, &Settings::default());
    assert_eq!(
        r.overridable_calls,
        vec![BoundaryCall {
            from: caller.key,
            to: target.key,
            method: "Получить".into(),
            file: caller.path,
            line: 7,
            test: true,
            ..Default::default()
        }]
    );
    assert_eq!(r.overridable_dependencies, vec![]);
}

#[test]
fn private_calls_are_grouped_by_target_before_caller() {
    let a = module("А");
    let b = module("Б");
    let x = module("Х");
    let y = module("Я");
    let mut s = snapshot(vec![a.clone(), b.clone(), x.clone(), y.clone()]);
    s.edges = vec![call(&a, &x, 3), call(&a, &y, 4), call(&b, &x, 5)];
    assert_eq!(
        report(&s, &Settings::default())
            .private_calls
            .iter()
            .map(|c| (c.to.clone(), c.from.clone(), c.line))
            .collect::<Vec<_>>(),
        vec![
            (x.key.clone(), a.key.clone(), 3),
            (x.key, b.key, 5),
            (y.key, a.key, 4)
        ]
    );
}

fn exempt_reasons(report: &BoundaryReport) -> Vec<Option<String>> {
    report.private_calls.iter().map(|c| c.exempt.clone()).collect()
}

#[test]
fn report_with_index_uses_the_given_composition() {
    let from = module("Печать");
    let target = module("Обмен");
    let mut s = snapshot(vec![from.clone(), target.clone()]);
    s.edges.push(call(&from, &target, 3));
    let settings = Settings::default();
    // The snapshot index matches report.
    assert_eq!(
        report_with_index(&s, &settings, &ComponentIndex::new(&s)),
        report(&s, &settings)
    );
    assert_eq!(exempt_reasons(&report(&s, &settings)), vec![None]);
    // An explicit index groups caller and target even without subsystems in the snapshot.
    let shared = [subsystem("Общая", None, &[&from, &target])];
    let given = ComponentIndex::with_subsystems(&s, &shared);
    assert_eq!(
        exempt_reasons(&report_with_index(&s, &settings, &given)),
        vec![Some("component".to_string())]
    );
    // An empty explicit index prevents exemption even when the snapshot groups both modules.
    s.subsystems = shared.to_vec();
    assert_eq!(
        exempt_reasons(&report(&s, &settings)),
        vec![Some("component".to_string())]
    );
    let empty = ComponentIndex::with_subsystems(&s, &[]);
    assert_eq!(
        exempt_reasons(&report_with_index(&s, &settings, &empty)),
        vec![None]
    );
}

fn library_module(kind: ModuleKind, owner: &str, part: &str) -> Module {
    Module {
        key: ModuleKey::new("Рабочий", owner, Some(part)),
        project: "Рабочий".into(),
        owner: owner.into(),
        part: Some(part.into()),
        name: format!("{owner}/{part}"),
        kind,
        path: format!("{owner}/{part}.bsl"),
        methods: vec![Method {
            name: "Получить".into(),
            export: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn prefixed(modules: Vec<Module>, prefix: Option<&str>) -> Snapshot {
    let mut s = snapshot(modules);
    s.projects[0].name_prefix = prefix.map(String::from);
    s
}

/// Check overridable_calls in the forward direction and overridable_dependencies in reverse.
fn calls_found(prefix: Option<&str>, from: &Module, target: &Module) -> (bool, bool) {
    let mut s = prefixed(vec![from.clone(), target.clone()], prefix);
    s.edges = vec![call(from, target, 3), call(target, from, 4)];
    let b = report(&s, &Settings::default());
    (
        !b.overridable_calls.is_empty(),
        !b.overridable_dependencies.is_empty(),
    )
}

#[test]
fn own_library_of_overridable_module_is_not_a_caller_or_dependency() {
    // Strip project prefixes and match stems case-insensitively up to an uppercase letter, underscore or
    // end. Members of one family always share a library.
    let form = library_module(ModuleKind::FormModule, "DataProcessor.ПадьЛуг_Лот", "Form.Форма");
    let manager = library_module(
        ModuleKind::ManagerModule,
        "DataProcessor.ПадьЛуг_Лот",
        "ManagerModule",
    );
    for (prefix, from, target, call_expected, dependency_expected) in [
        // The owner form matches after stripping the client and overridable suffixes.
        (
            Some("ПадьЛуг_"),
            form,
            module("ПадьЛуг_ЛотКлиентПереопределяемый"),
            false,
            false,
        ),
        (
            Some("ПадьЛуг_"),
            manager,
            module("ПадьЛуг_ЛотПереопределяемый"),
            false,
            false,
        ),
        // An uppercase letter follows the common module stem.
        (
            Some("ПадьЛуг_"),
            module("ПадьЛуг_ЛотСписокТЗ"),
            module("ПадьЛуг_ЛотПереопределяемый"),
            false,
            false,
        ),
        // The adopted module has no prefix and its stem matches.
        (
            Some("ПадьЛуг_"),
            Module {
                belonging: Belonging::Adopted,
                ..module("ЗакрытиеМесяцаКлиент")
            },
            module("ПадьЛуг_ЗакрытиеМесяцаКлиентПереопределяемый"),
            false,
            false,
        ),
        // A lowercase letter breaks the word boundary condition.
        (
            Some("ПадьЛуг_"),
            module("ПадьЛуг_ЗаказыВелосипедам"),
            module("ПадьЛуг_ЗаказПереопределяемый"),
            true,
            true,
        ),
        // Unrelated stems.
        (
            Some("ПадьЛуг_"),
            module("ПадьЛуг_Выгрузка"),
            module("ПадьЛуг_КартыПереопределяемый"),
            true,
            true,
        ),
        // Match prefix and stem regardless of case.
        (
            Some("ПадьЛуг_"),
            module("ПАДЬЛУГ_ЛотСписок"),
            module("ПадьЛуг_ЛотПереопределяемый"),
            false,
            false,
        ),
        // Use the owner family and stem without a project prefix.
        (
            None,
            module("ОбменСервер"),
            module("ОбменПереопределяемый"),
            false,
            false,
        ),
        (
            None,
            library_module(ModuleKind::ManagerModule, "DataProcessor.Обмен", "ManagerModule"),
            module("ОбменПереопределяемый"),
            false,
            false,
        ),
        // An underscore marks a word boundary.
        (
            None,
            module("Обмен_Часть"),
            module("ОбменПереопределяемый"),
            false,
            false,
        ),
    ] {
        assert_eq!(
            calls_found(prefix, &from, &target),
            (call_expected, dependency_expected),
            "{} -> {}",
            from.owner,
            target.owner
        );
    }
}

#[test]
fn overridable_dependency_is_reported_only_outside_own_library() {
    let target = module("ПадьЛуг_ЛотПереопределяемый");
    for (other, expected) in [("ПадьЛуг_ЛотСписокТЗ", false), ("ПадьЛуг_Другое", true)]
    {
        let other = module(other);
        let mut s = prefixed(vec![target.clone(), other.clone()], Some("ПадьЛуг_"));
        s.edges = vec![call(&target, &other, 5)];
        let r = report(&s, &Settings::default());
        assert_eq!(
            r.overridable_dependencies
                .iter()
                .map(|c| c.line)
                .collect::<Vec<_>>(),
            if expected { vec![5] } else { vec![] },
            "{}",
            other.owner
        );
        assert_eq!(r.overridable_calls, vec![]);
    }
}

#[test]
fn test_module_with_foreign_prefix_is_not_own_library() {
    // The test project prefix does not match, leaving an unrelated stem.
    let target = module("ПадьЛуг_ЛотПереопределяемый");
    let mut caller = module("ОМ_ПадьЛуг_Лот");
    caller.project = "Тесты".into();
    caller.key = ModuleKey::new("Тесты", "CommonModule.ОМ_ПадьЛуг_Лот", None);
    caller.role = ProjectRole::Test;
    let mut s = prefixed(vec![target.clone(), caller.clone()], Some("ПадьЛуг_"));
    s.projects.push(Project {
        name: "Тесты".into(),
        role: ProjectRole::Test,
        configuration_name: "Тесты".into(),
        uuid: "тесты".into(),
        is_extension: true,
        name_prefix: Some("ЮТ".into()),
    });
    s.edges = vec![call(&caller, &target, 8)];
    let r = report(&s, &Settings::default());
    assert_eq!(
        r.overridable_calls,
        vec![BoundaryCall {
            from: caller.key,
            to: target.key,
            method: "Получить".into(),
            file: caller.path,
            line: 8,
            test: true,
            ..Default::default()
        }]
    );
}

#[test]
fn private_calls_keep_family_rule_for_own_library_of_overridable_module() {
    // The form shares the overridable module's library but belongs to another family. The private export
    // still violates api-visibility.
    let form = library_module(ModuleKind::FormModule, "DataProcessor.ПадьЛуг_Лот", "Form.Форма");
    let mut target = module("ПадьЛуг_ЛотПереопределяемый");
    target.methods[0].visibility = Visibility::Private;
    let mut s = prefixed(vec![form.clone(), target.clone()], Some("ПадьЛуг_"));
    s.edges = vec![call(&form, &target, 6)];
    let r = report(&s, &Settings::default());
    assert_eq!(
        r.private_calls,
        vec![BoundaryCall {
            from: form.key,
            to: target.key,
            method: "Получить".into(),
            file: form.path,
            line: 6,
            ..Default::default()
        }]
    );
    assert_eq!(r.overridable_calls, vec![]);
}

/// Move the module to another project, updating its key and preserving its owner.
fn in_project(mut module: Module, project: &str, role: ProjectRole) -> Module {
    module.key = ModuleKey::new(project, &module.owner, module.part.as_deref());
    module.project = project.into();
    module.role = role;
    module
}

#[test]
fn own_library_takes_prefix_from_the_project_of_each_module() {
    // Strip each module's own project prefix. The first caller's stem extends the overridable module's
    // stem, putting them in one library. The other caller remains unrelated with either prefix.
    let target = module("ПадьЛуг_ЛотПереопределяемый");
    for (role, caller, own_library) in [
        (ProjectRole::Production, "ЮТЛотСписок", true),
        (ProjectRole::Production, "ЮТДругое", false),
        (ProjectRole::Test, "ЮТЛотСписок", true),
        (ProjectRole::Test, "ЮТДругое", false),
    ] {
        let caller = in_project(module(caller), "Библиотека", role.clone());
        let mut s = prefixed(vec![target.clone(), caller.clone()], Some("ПадьЛуг_"));
        s.projects.push(Project {
            name: "Библиотека".into(),
            role: role.clone(),
            configuration_name: "Библиотека".into(),
            uuid: "библиотека".into(),
            is_extension: true,
            name_prefix: Some("ЮТ".into()),
        });
        s.edges = vec![call(&caller, &target, 8), call(&target, &caller, 9)];
        let r = report(&s, &Settings::default());
        assert_eq!(
            r.overridable_calls.iter().map(|c| c.line).collect::<Vec<_>>(),
            if own_library { vec![] } else { vec![8] },
            "call {} -> {}",
            caller.name,
            target.name
        );
        // Only a call to a production project creates an outgoing dependency.
        assert_eq!(
            r.overridable_dependencies
                .iter()
                .map(|c| c.line)
                .collect::<Vec<_>>(),
            if own_library || role == ProjectRole::Test {
                vec![]
            } else {
                vec![9]
            },
            "dependency {} -> {}",
            target.name,
            caller.name
        );
    }
}
