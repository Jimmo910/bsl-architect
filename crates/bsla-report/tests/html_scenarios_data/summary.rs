//! Long summaries for 26 modules and subsystems exceed the listing limits.
use super::report::sample;
use bsla_core::*;

/// Number of modules and subsystems.
const COUNT: u32 = 26;

fn component(i: u32) -> ComponentKey {
    ComponentKey::new("ERP", &format!("Подсистема{i:02}"))
}

fn key(i: u32) -> ModuleKey {
    ModuleKey::new("ERP", &format!("CommonModule.Проверка{i:02}"), None)
}

pub fn summary_sample() -> Report {
    let mut r = sample();
    r.head.modules.clear();
    r.head_metrics = GraphMetrics::default();
    r.history = Some(HistoryInfo::default());
    r.settings.effective.architecture.groups = ["Источник", "Назначение"]
        .into_iter()
        .map(|name| ArchitectureGroup {
            name: name.into(),
            modules: vec!["Проверка*".into()],
            ..Default::default()
        })
        .collect();
    for i in 0..COUNT {
        add_check_module(&mut r, i);
        add_check_components(&mut r, i);
        add_check_history(&mut r, i);
    }
    r
}

/// Common module with metrics, an interceptor and a method outside the interface.
fn add_check_module(r: &mut Report, i: u32) {
    let method = Method {
        name: "Рассчитать".into(),
        export: true,
        name_line: 3,
        line_start: 3,
        line_end: 9,
        annotations: vec![Annotation {
            name: "Вместо".into(),
            argument: Some("Исходный".into()),
        }],
        ..Default::default()
    };
    r.head.modules.push(Module {
        key: key(i),
        name: format!("Проверка{i:02}"),
        project: "ERP".into(),
        owner: format!("CommonModule.Проверка{i:02}"),
        kind: ModuleKind::CommonModule,
        path: format!("ERP/Проверка{i:02}.bsl"),
        lines: 1200,
        common: Some(CommonModuleProps {
            server_call: true,
            ..Default::default()
        }),
        methods: vec![method.clone()],
        ..Default::default()
    });
    r.head_metrics.modules.push(ModuleMetrics {
        module: key(i),
        ce: 6,
        ca_files: 4,
        lines: 1200,
        exports: 1,
        methods: 1,
        god: true,
        depth: i,
        envy: vec![Envy {
            method: "Рассчитать".into(),
            line: 3,
            target: key((i + 1) % COUNT),
            sites: 6,
            internal_sites: 1,
        }],
        server_calls: vec![ServerCalls {
            method: "Рассчитать".into(),
            line: 3,
            sites: 4,
            in_loop: 1,
        }],
        ..Default::default()
    });
    r.head_metrics.hooks.around_without_proceed.push(HookChange {
        module: key(i),
        method: "Рассчитать".into(),
        line: 3,
        base: None,
        head: HookState::of(&method).unwrap(),
    });
    r.head_metrics
        .boundaries
        .exports_outside_api
        .push(BoundaryMethod {
            module: key(i),
            method: "Рассчитать".into(),
            file: format!("ERP/Проверка{i:02}.bsl"),
            line: 3,
            ..Default::default()
        });
}

/// Subsystem with two large parts, a suggestion, mutual dependencies, a cycle, a contract violation and object placement.
fn add_check_components(r: &mut Report, i: u32) {
    let c = &mut r.head_metrics.components;
    // Disjoint users make both part summaries long enough to link to the map.
    c.components.push(ComponentMetrics {
        key: component(i),
        groups: vec![
            vec![
                format!("ERP:CommonModule.Проверка{i:02}"),
                format!("ERP:Catalog.Часть{i:02}А"),
            ],
            vec![
                format!("ERP:Catalog.Часть{i:02}Б"),
                format!("ERP:Catalog.Часть{i:02}В"),
            ],
        ],
        group_users: vec![
            vec![GroupUser {
                component: component((i + 1) % COUNT),
                sites: 3,
            }],
            vec![GroupUser {
                component: component((i + 2) % COUNT),
                sites: 2,
            }],
        ],
        mixed: true,
        dump: true,
        share: 0.5,
        ..Default::default()
    });
    c.suggestions.push(SubsystemSuggestion {
        name: format!("Предложение{i:02}"),
        objects: vec![format!("ERP:CommonModule.Проверка{i:02}")],
        ..Default::default()
    });
    c.mutual.push((component(i), component((i + 1) % COUNT)));
    c.cycles.push(vec![component(i), component((i + 1) % COUNT)]);
    c.contract_violations.push(ContractViolation {
        contract: format!("Договор{i:02}"),
        from: key(i),
        to: key((i + 1) % COUNT),
        from_group: Some("Источник".into()),
        to_group: Some("Назначение".into()),
        ..Default::default()
    });
    if i % 2 == 0 {
        c.placements.push(ObjectPlacement {
            object: format!("ERP:CommonModule.Проверка{i:02}"),
            components: vec![component(i)],
            placement: Placement::Placed,
            ..Default::default()
        });
    } else {
        // Only hinted objects can trigger a map link. The summary groups all other objects into one entry.
        // Include both cases with seven hinted objects and six without hints.
        c.unplaced.push(UnplacedObject {
            object: format!("ERP:CommonModule.Проверка{i:02}"),
            placement: Placement::None,
            hint: (i % 4 == 1).then(|| PlacementHint {
                target: component((i + 1) % COUNT).to_string(),
                kind: PlacementHintKind::Existing,
                sites: 4,
                basis: HintBasis::Name,
            }),
        });
    }
    r.settings
        .effective
        .architecture
        .forbidden
        .push(ArchitectureForbidden {
            name: format!("Договор{i:02}"),
            from: "Источник".into(),
            to: "Назначение".into(),
            ..Default::default()
        });
}

/// Sample history with module pairs and subsystem pairs.
fn add_check_history(r: &mut Report, i: u32) {
    let h = r.history.as_mut().unwrap();
    h.modules.push(ModuleHistory {
        module: key(i),
        commits: 10,
        tasks: 3,
        hotspot: true,
        pain: true,
        ..Default::default()
    });
    h.pairs.push(ChangePair {
        a: key(i),
        b: key((i + 2) % COUNT),
        shared: 5,
        degree: 0.5,
        ..Default::default()
    });
    h.component_pairs.push(ComponentChangePair {
        a: component(i),
        b: component((i + 1) % COUNT),
        shared: 5,
        degree: 0.5,
        ..Default::default()
    });
}
