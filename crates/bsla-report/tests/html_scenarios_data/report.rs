//! Sample reports for the map.
use crate::samples;
use bsla_core::*;

/// Build an ERP component key from a subsystem path.
pub fn component(name: &str) -> ComponentKey {
    ComponentKey::new("ERP", name)
}

/// Three modules, four edges, components, hints, suggestions and history.
pub fn sample() -> Report {
    let mut r = Report {
        mode: ReportMode::Project,
        history_note: Some("History disabled in settings.".into()),
        ..Default::default()
    };
    r.head.projects = vec![Project {
        name: "ERP".into(),
        ..Default::default()
    }];
    add_sample_modules(&mut r);
    let keys: Vec<_> = r.head.modules.iter().map(|m| m.key.clone()).collect();
    r.head.edges = sample_edges(&keys);
    r.head_metrics.modules[0].envy = vec![Envy {
        method: "Рассчитать".into(),
        line: 20,
        target: keys[1].clone(),
        sites: 6,
        internal_sites: 1,
    }];
    r.head_metrics.modules[0].callers = vec![CallerUsage {
        module: keys[1].clone(),
        methods_used: vec!["Рассчитать".into()],
        exports_total: 3,
        sites: 2,
        ..Default::default()
    }];
    r.head_metrics.components = sample_components();
    r.history = Some(sample_history(&keys));
    r.settings.effective.thresholds.sdp_gap = 0.125;
    r.settings.deviations = vec![Deviation {
        key: "thresholds.sdp_gap".into(),
        default: "0.1".into(),
        value: "0.125".into(),
    }];
    r
}

/// Three manager modules with two methods and metrics each. Two are production modules and one is a test.
fn add_sample_modules(r: &mut Report) {
    for (n, role) in [
        ("Заказ", ProjectRole::Production),
        ("Данные", ProjectRole::Production),
        ("Тест", ProjectRole::Test),
    ] {
        let key = ModuleKey::new("ERP", &format!("Document.{n}"), Some("ManagerModule"));
        r.head.modules.push(Module {
            key: key.clone(),
            project: "ERP".into(),
            owner: format!("Document.{n}"),
            part: Some("ManagerModule".into()),
            name: format!("Document.{n}/ManagerModule"),
            kind: ModuleKind::ManagerModule,
            role,
            path: format!("ERP/{n}.bsl"),
            lines: 1200,
            methods: [3, 20]
                .into_iter()
                .map(|line| Method {
                    name: "Рассчитать".into(),
                    export: true,
                    name_line: line,
                    line_start: line,
                    line_end: line + 5,
                    complexity: if line == 3 { 7 } else { 25 },
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
        r.head_metrics.modules.push(ModuleMetrics {
            module: key,
            exports: 1,
            methods: 1,
            lines: 1200,
            god: true,
            ..Default::default()
        });
    }
}

/// Four method calls including one within the same module.
fn sample_edges(keys: &[ModuleKey]) -> Vec<Edge> {
    let template = samples::diff_report().head.edges[0].clone();
    [
        (&keys[1], &keys[0]),
        (&keys[1], &keys[0]),
        (&keys[2], &keys[0]),
        (&keys[0], &keys[0]),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (from, to))| Edge {
        from_module: Some(from.clone()),
        from_method: Some("Рассчитать".into()),
        to: Target::Internal {
            module: to.clone(),
            method: "РАССЧИТАТЬ".into(),
        },
        file: format!("ERP/{i}.bsl"),
        line: 7,
        kind: EdgeKind::Call,
        ..template.clone()
    })
    .collect()
}

fn sample_components() -> ComponentsReport {
    ComponentsReport {
        components: sample_component_metrics(),
        containers: vec![ContainerInfo {
            key: component("Общее"),
            direct_objects: vec!["ERP:Document.Заказ".into()],
            share: 0.375,
            dump: false,
            ..Default::default()
        }],
        unplaced: sample_unplaced(),
        suggestions: sample_suggestions(),
        placements: vec![
            ObjectPlacement {
                object: "ERP:Document.Заказ".into(),
                components: vec![component("Продажи")],
                ..Default::default()
            },
            ObjectPlacement {
                object: "ERP:Document.Данные".into(),
                components: vec![component("Склад")],
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn sample_component_metrics() -> Vec<ComponentMetrics> {
    vec![
        ComponentMetrics {
            key: component("Продажи"),
            groups: vec![
                vec!["ERP:Document.Заказ".into(), "ERP:Document.Данные".into()],
                vec!["ERP:Catalog.Товар".into()],
            ],
            // Each part requires a corresponding list of users.
            group_users: vec![vec![], vec![]],
            mixed: true,
            dump: true,
            share: 0.625,
            ..Default::default()
        },
        ComponentMetrics {
            key: component("Склад"),
            groups: vec![vec!["ERP:Catalog.Склад".into()]],
            group_users: vec![vec![]],
            share: 0.125,
            ..Default::default()
        },
        ComponentMetrics {
            key: component("Смешанный"),
            mixed: true,
            dump: false,
            share: 0.2,
            ..Default::default()
        },
        ComponentMetrics {
            key: component("Большой"),
            mixed: false,
            dump: true,
            share: 0.4,
            ..Default::default()
        },
    ]
}

fn sample_unplaced() -> Vec<UnplacedObject> {
    vec![
        UnplacedObject {
            object: "ERP:Document.Заказ".into(),
            placement: Placement::ContainerOnly,
            hint: Some(PlacementHint {
                target: "ERP:Продажи".into(),
                kind: PlacementHintKind::Existing,
                sites: 7,
                basis: HintBasis::Name,
            }),
            ..Default::default()
        },
        UnplacedObject {
            object: "ERP:Catalog.Товар".into(),
            placement: Placement::AdoptedOnly,
            hint: Some(PlacementHint {
                target: "Заплаты".into(),
                kind: PlacementHintKind::Suggested,
                sites: 2,
                // The suggestion includes this object, so the hint uses Group.
                basis: HintBasis::Group,
            }),
            ..Default::default()
        },
        UnplacedObject {
            object: "ERP:Catalog.Склад".into(),
            placement: Placement::None,
            ..Default::default()
        },
    ]
}

fn sample_suggestions() -> Vec<SubsystemSuggestion> {
    vec![
        SubsystemSuggestion {
            name: "Заплаты".into(),
            objects: vec!["ERP:Document.Заказ".into(), "ERP:Catalog.Товар".into()],
            basis: SuggestionBasis::NameStem,
            shared_callers: 3,
            internal_sites: 11,
            current: vec![component("Продажи")],
            ..Default::default()
        },
        SubsystemSuggestion {
            name: "Расчёты".into(),
            objects: vec!["ERP:Document.Данные".into()],
            basis: SuggestionBasis::Calls,
            internal_sites: 5,
            ..Default::default()
        },
    ]
}

/// Module changes, four types of module pairs and one component pair.
fn sample_history(keys: &[ModuleKey]) -> HistoryInfo {
    HistoryInfo {
        modules: keys
            .iter()
            .map(|key| ModuleHistory {
                module: key.clone(),
                wide_commit_share: 0.25,
                commits: 8,
                tasks: 3,
                hotspot: true,
                pain: true,
                ..Default::default()
            })
            .collect(),
        pairs: vec![
            ChangePair {
                a: keys[0].clone(),
                b: keys[1].clone(),
                shared: 5,
                degree: 0.625,
                ..Default::default()
            },
            ChangePair {
                a: keys[0].clone(),
                b: keys[2].clone(),
                shared: 3,
                degree: 0.375,
                same_component: true,
                ..Default::default()
            },
            ChangePair {
                a: keys[1].clone(),
                b: keys[2].clone(),
                shared: 4,
                degree: 0.5,
                ..Default::default()
            },
            ChangePair {
                a: keys[1].clone(),
                b: keys[2].clone(),
                shared: 2,
                degree: 0.5,
                same_family: true,
                ..Default::default()
            },
        ],
        component_pairs: vec![ComponentChangePair {
            a: component("Продажи"),
            b: component("Склад"),
            shared: 6,
            degree: 0.75,
            ..Default::default()
        }],
        ccp_inside_share: Some(0.25),
        ..Default::default()
    }
}
