use bsla_core::*;

pub(super) fn summary(report: &Report) -> Vec<String> {
    let labels = bsla_core::label::LabelContext::new(&report.head, report.base.as_ref());
    let working = |key: &ModuleKey| {
        report
            .head
            .modules
            .iter()
            .any(|m| &m.key == key && m.role == ProjectRole::Production)
    };
    let mut gods: Vec<_> = report
        .head_metrics
        .modules
        .iter()
        .filter(|m| m.god && working(&m.module))
        .collect();
    gods.sort_by(|a, b| b.lines.cmp(&a.lines).then(a.module.cmp(&b.module)));
    let mut server: Vec<_> = report
        .head
        .modules
        .iter()
        .filter(|m| {
            m.role == ProjectRole::Production
                && m.kind == ModuleKind::CommonModule
                && m.common.as_ref().is_some_and(|c| c.server_call)
                && m.methods.iter().any(|method| method.export)
        })
        .collect();
    let exports = |m: &Module| {
        m.methods
            .iter()
            .filter(|method| method.export)
            .map(|method| name::fold(&method.name))
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    };
    server.sort_by(|a, b| exports(b).cmp(&exports(a)).then(a.key.cmp(&b.key)));
    let test_gods = report
        .head_metrics
        .modules
        .iter()
        .filter(|m| {
            m.god
                && report
                    .head
                    .modules
                    .iter()
                    .any(|module| module.key == m.module && module.role == ProjectRole::Test)
        })
        .count();
    let mut result = vec![format!(
        "Overloaded production modules: {}, test modules: {}. Stable dependency violations: {}. Server entry points: {}, modules: {}.",
        gods.len(),
        test_gods,
        report.head_metrics.sdp_violations.len(),
        server.iter().map(|m| exports(m)).sum::<usize>(),
        server.len()
    )];
    let mut entries = Vec::new();
    for m in &gods {
        entries.push(format!(
            "- {}: lines {}, exports {}, Cohesion {}, Outgoing coupling {}.",
            crate::comment::code(&labels.module(&m.module)),
            m.lines,
            m.exports,
            m.lcom4,
            m.ce
        ));
    }
    result.extend(super::listing("Overloaded production modules:", entries));
    let mut groups: Vec<_> = report
        .head_metrics
        .modules
        .iter()
        .filter(|m| working(&m.module) && m.caller_groups.len() >= 2)
        .collect();
    groups.sort_by(|a, b| {
        b.caller_groups
            .len()
            .cmp(&a.caller_groups.len())
            .then(a.module.cmp(&b.module))
    });
    let mut entries = Vec::new();
    for m in &groups {
        entries.push(format!(
            "- {}: production caller groups {}, exports {}.",
            crate::comment::code(&labels.module(&m.module)),
            m.caller_groups.len(),
            m.exports
        ));
    }
    result.extend(super::listing("Production caller groups:", entries));
    let mut entries = Vec::new();
    for m in &server {
        entries.push(format!(
            "- {}: entry points {}.",
            crate::comment::code(&labels.module(&m.key)),
            exports(m)
        ));
    }
    result.extend(super::listing("Server interfaces:", entries));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summary_counts_all_data_and_orders_labels_without_technical_keys() {
        let key = ModuleKey::new("Рабочий", "Document.Заказ", Some("ManagerModule"));
        let server_key = ModuleKey::new("Рабочий", "CommonModule.Сервер", None);
        let report = Report {
            head: Snapshot {
                modules: vec![
                    Module {
                        key: key.clone(),
                        project: "Рабочий".into(),
                        owner: "Document.Заказ".into(),
                        part: Some("ManagerModule".into()),
                        kind: ModuleKind::ManagerModule,
                        ..Default::default()
                    },
                    Module {
                        key: server_key,
                        project: "Рабочий".into(),
                        owner: "CommonModule.Сервер".into(),
                        name: "Сервер".into(),
                        kind: ModuleKind::CommonModule,
                        common: Some(CommonModuleProps {
                            server_call: true,
                            ..Default::default()
                        }),
                        methods: vec![Method {
                            export: true,
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            head_metrics: GraphMetrics {
                modules: vec![ModuleMetrics {
                    module: key,
                    lines: 1200,
                    exports: 20,
                    lcom4: 5,
                    ce: 4,
                    god: true,
                    caller_groups: vec![CallerGroup::default(), CallerGroup::default()],
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        let rows = summary(&report);
        assert_eq!(
            rows,
            vec![
                "Overloaded production modules: 1, test modules: 0. Stable dependency violations: 0. Server entry points: 1, modules: 1.",
                "Overloaded production modules:",
                "- `Document.Заказ/Manager`: lines 1200, exports 20, Cohesion 5, Outgoing coupling 4.",
                "Production caller groups:",
                "- `Document.Заказ/Manager`: production caller groups 2, exports 20.",
                "Server interfaces:",
                "- `Сервер`: entry points 1."
            ]
        );
    }
}

#[cfg(test)]
mod summary_render_tests {
    use super::*;
    #[test]
    fn server_summary_counts_names_and_agrees_with_export_metrics() {
        let key = ModuleKey::new("Рабочий", "CommonModule.Сервер", None);
        let report = Report {
            head: Snapshot {
                modules: vec![Module {
                    key: key.clone(),
                    name: "Сервер".into(),
                    project: "Рабочий".into(),
                    kind: ModuleKind::CommonModule,
                    common: Some(CommonModuleProps {
                        server_call: true,
                        ..Default::default()
                    }),
                    methods: ["Версия", "ВЕРСИЯ"]
                        .into_iter()
                        .map(|name| Method {
                            name: name.into(),
                            export: true,
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            head_metrics: GraphMetrics {
                modules: vec![ModuleMetrics {
                    module: key,
                    exports: 1,
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            summary(&report)[0],
            "Overloaded production modules: 0, test modules: 0. Stable dependency violations: 0. Server entry points: 1, modules: 1."
        );
        assert_eq!(summary(&report)[2], "- `Сервер`: entry points 1.");
    }
    #[test]
    fn gods_include_test_modules_and_zero_export_servers_do_not_count() {
        let key = ModuleKey::new("Тесты", "CommonModule.ЮТОбщий", None);
        let mut empty = Module {
            key: ModuleKey::new("Рабочий", "CommonModule.ПустойСервер", None),
            name: "ПустойСервер".into(),
            kind: ModuleKind::CommonModule,
            common: Some(CommonModuleProps {
                server_call: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        empty.methods = vec![Method {
            export: false,
            ..Default::default()
        }];
        let mut server = empty.clone();
        server.key = ModuleKey::new("Рабочий", "CommonModule.Сервер", None);
        server.name = "Сервер".into();
        server.methods[0].export = true;
        let report = Report {
            head: Snapshot {
                modules: vec![
                    Module {
                        key: key.clone(),
                        role: ProjectRole::Test,
                        ..Default::default()
                    },
                    empty,
                    server,
                ],
                ..Default::default()
            },
            head_metrics: GraphMetrics {
                modules: vec![ModuleMetrics {
                    module: key,
                    god: true,
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        let rows = summary(&report);
        assert_eq!(
            rows[0],
            "Overloaded production modules: 0, test modules: 1. Stable dependency violations: 0. Server entry points: 1, modules: 1."
        );
        assert_eq!(
            rows.iter()
                .filter(|s| s.starts_with("- `Сервер`:"))
                .cloned()
                .collect::<Vec<_>>(),
            vec!["- `Сервер`: entry points 1."]
        );
    }
}
