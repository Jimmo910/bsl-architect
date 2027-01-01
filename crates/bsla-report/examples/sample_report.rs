#![forbid(unsafe_code)]
//! Standalone example maps for a small split, a large project and a query.

use bsla_core::*;
use bsla_report::render_html;

fn method(name: &str, line: u32, export: bool) -> Method {
    Method {
        name: name.into(),
        kind: MethodKind::Function,
        export,
        line_start: line,
        line_end: line + 4,
        name_line: line,
        header_end_line: line,
        name_col: 8,
        params: vec!["ТекстЗапроса".into()],
        parameters: vec![Param {
            name: "ТекстЗапроса".into(),
            ..Default::default()
        }],
        regions: vec!["ПрограммныйИнтерфейс".into()],
        visibility: Visibility::Public,
        complexity: 1,
        body_hash: "0123456789abcdef".repeat(4),
        signature_hash: "abcdef0123456789".repeat(4),
        body_sketch: vec![1, 2, 3],
        ..Default::default()
    }
}

fn module(name: &str, role: ProjectRole) -> Module {
    let project = if role == ProjectRole::Test {
        "yaxunit"
    } else {
        "ERP"
    };
    let mut first = method("ПолучитьПакет", 3, true);
    first.line_end = 18;
    Module {
        key: ModuleKey::new(project, &format!("CommonModule.{name}"), None),
        project: project.into(),
        role,
        kind: ModuleKind::CommonModule,
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        path: format!("{project}/src/CommonModules/{name}/Module.bsl"),
        belonging: Belonging::Own,
        lines: 40,
        methods: vec![first, method("Служебная", 20, false)],
        ..Default::default()
    }
}

fn edge(from: &Module, to: &Module, line: u32, target_method: &str) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: if to.kind == ModuleKind::ManagerModule {
            CallForm::Manager
        } else {
            CallForm::CommonModule
        },
        source: EdgeSource::Both,
        from_module: Some(from.key.clone()),
        from_method: Some(from.methods[0].name.clone()),
        from_object: None,
        to: Target::Internal {
            module: to.key.clone(),
            method: target_method.into(),
        },
        file: from.path.clone(),
        line,
        col: 0,
        method_line: line,
        method_col: 18,
        method_end_col: 18 + target_method.encode_utf16().count() as u32,
    }
}

fn metrics(m: &Module) -> ModuleMetrics {
    ModuleMetrics {
        module: m.key.clone(),
        lcom4: m.methods.len() as u32,
        lcom4_groups: m.methods.iter().map(|f| vec![f.name.clone()]).collect(),
        topic_source: TopicSource::Lcom4,
        topics: m
            .methods
            .iter()
            .enumerate()
            .map(|(i, f)| Topic {
                name: format!("Component {}", i + 1),
                source: TopicSource::Lcom4,
                methods: vec![f.name.clone()],
            })
            .collect(),
        topic_count: m.methods.iter().filter(|f| f.export).count() as u32,
        lines: m.lines,
        methods: m.methods.len() as u32,
        exports: m.methods.iter().filter(|f| f.export).count() as u32,
        ..Default::default()
    }
}

fn snapshot(modules: Vec<Module>, edges: Vec<Edge>, label: &str) -> Snapshot {
    Snapshot {
        object_belongings: Default::default(),
        subsystems: vec![],
        revision: Revision {
            sha: Some(if label == "BEFORE" { "c0de00ed" } else { "10481abc" }.into()),
            dirty: false,
            label: label.into(),
        },
        projects: vec![
            Project {
                name: "ERP".into(),
                role: ProjectRole::Production,
                configuration_name: "ПримерERP".into(),
                uuid: "erp".into(),
                is_extension: true,
                name_prefix: Some("ПадьЛуг_".into()),
            },
            Project {
                name: "yaxunit".into(),
                role: ProjectRole::Test,
                configuration_name: "Тесты".into(),
                uuid: "tests".into(),
                is_extension: true,
                name_prefix: None,
            },
        ],
        modules,
        edges,
        unresolved: vec![],
        unparsed: vec![],
        discrepancies: vec![],
        unclassified_receivers: 0,
    }
}

fn report(head: Snapshot, head_metrics: GraphMetrics, mode: ReportMode) -> Report {
    Report {
        schema_version: SCHEMA_VERSION.into(),
        tool: ToolInfo {
            analyzer_version: "0.2.0".into(),
            bsl_ls_version: "1.1.0-rc.10".into(),
            java_version: "21".into(),
        },
        mode,
        run_mode: RunMode::Warn,
        settings: SettingsBlock {
            file: None,
            effective: Settings::default(),
            deviations: vec![],
        },
        summary: Summary {
            modules: head.modules.len() as u32,
            methods: head.modules.iter().map(|m| m.methods.len() as u32).sum(),
            edges: head.edges.len() as u32,
            cycles: head_metrics.cycles.len() as u32,
            unresolved: head.unresolved.len() as u32,
            unparsed: head.unparsed.len() as u32,
            discrepancies_unexplained: head
                .discrepancies
                .iter()
                .filter(|d| d.explained.is_none())
                .count() as u32,
            findings_info: 0,
            findings_warn: 0,
            findings_block: 0,
            exit_code: 0,
            exit_reason: "No findings".into(),
        },
        head,
        head_metrics,
        base: None,
        base_metrics: None,
        diff: None,
        query: None,
        ..Default::default()
    }
}

fn set_findings(report: &mut Report, findings: Vec<Finding>) {
    report.summary.findings_info = findings.iter().filter(|f| f.level == Level::Info).count() as u32;
    report.summary.findings_warn = findings.iter().filter(|f| f.level == Level::Warn).count() as u32;
    report.summary.findings_block = findings.iter().filter(|f| f.level == Level::Block).count() as u32;
    report.summary.exit_code = if report.summary.findings_block > 0 {
        1
    } else if report.summary.findings_warn > 0 {
        74
    } else {
        0
    };
    report.summary.exit_reason = if report.summary.exit_code == 0 {
        "No warnings or blocking findings".into()
    } else {
        format!(
            "Warnings: {}, blocking findings: {}",
            report.summary.findings_warn, report.summary.findings_block
        )
    };
    report.findings = findings;
}

fn describe_sample_topics(report: &mut Report) {
    report.settings.file = Some("bsl-architect.toml".into());
    report.settings.deviations = vec![Deviation {
        key: "topics".into(),
        default: "no topics configured".into(),
        value: report
            .settings
            .effective
            .topics
            .iter()
            .map(|t| format!("{}: {} / {}", t.name, t.modules.join(", "), t.methods.join(", ")))
            .collect::<Vec<_>>()
            .join("; "),
    }];
}

/// Two exported methods from one library move to separate topics.
pub fn diff_report() -> Report {
    let mut old = module("ПадьЛуг_Заплаты", ProjectRole::Production);
    old.lines = 1295;
    old.methods = vec![
        method("ПолучитьПакет", 3, true),
        method("ДобавитьОтбор", 20, true),
        method("Служебная", 30, false),
    ];
    let mut caller = module("ПадьЛуг_Заказы", ProjectRole::Production);
    caller.lines = 570;
    caller.methods[0].export = false;
    caller.methods[0].line_start = 500;
    caller.methods[0].name_line = 500;
    caller.methods[0].line_end = 540;
    caller.methods[1].line_start = 550;
    caller.methods[1].name_line = 550;
    caller.methods[1].line_end = 560;
    let mut first = module("ПадьЛуг_ЗаплатыПакеты", ProjectRole::Production);
    first.methods = vec![method("ПолучитьПакет", 3, true), method("Служебная", 20, false)];
    let mut second = module("ПадьЛуг_ЗаплатыОтбор", ProjectRole::Production);
    second.methods = vec![method("ДобавитьОтбор", 3, true)];
    let test = module("ОМ_Заплаты", ProjectRole::Test);
    let mut head = snapshot(
        vec![test.clone(), caller.clone(), second.clone(), first.clone()],
        vec![
            edge(&caller, &first, 514, "ПолучитьПакет"),
            edge(&caller, &second, 520, "ДобавитьОтбор"),
            edge(&test, &first, 8, "ПолучитьПакет"),
        ],
        "AFTER",
    );
    head.modules.sort_by(|a, b| a.key.cmp(&b.key));
    head.edges.sort();
    let mut base = snapshot(
        vec![caller.clone(), old.clone(), test.clone()],
        vec![
            edge(&caller, &old, 514, "ПолучитьПакет"),
            edge(&caller, &old, 520, "ДобавитьОтбор"),
            edge(&test, &old, 8, "ПолучитьПакет"),
        ],
        "BEFORE",
    );
    base.modules.sort_by(|a, b| a.key.cmp(&b.key));
    base.edges.sort();
    let mut old_stats = metrics(&old);
    old_stats.topic_source = TopicSource::Split;
    old_stats.topic_count = 2;
    old_stats.topics = vec![
        Topic {
            name: first.key.0.clone(),
            source: TopicSource::Split,
            methods: vec!["ПолучитьПакет".into(), "Служебная".into()],
        },
        Topic {
            name: second.key.0.clone(),
            source: TopicSource::Split,
            methods: vec!["ДобавитьОтбор".into()],
        },
    ];
    old_stats.ca_files = 1;
    old_stats.ca_sites = 2;
    old_stats.ca_test_files = 1;
    old_stats.ca_test_sites = 1;
    old_stats.instability = Some(0.0);
    old_stats.callers = vec![CallerUsage {
        module: caller.key.clone(),
        test: false,
        sites: 2,
        methods_used: vec!["ПолучитьПакет".into(), "ДобавитьОтбор".into()],
        exports_total: 2,
        topics_used: vec![first.key.0.clone(), second.key.0.clone()],
    }];
    old_stats.callers.push(CallerUsage {
        module: test.key.clone(),
        test: true,
        sites: 1,
        methods_used: vec!["ПолучитьПакет".into()],
        exports_total: 2,
        topics_used: vec![first.key.0.clone()],
    });
    let mut before_caller = metrics(&caller);
    before_caller.ce = 1;
    before_caller.ce_sites = 2;
    before_caller.instability = Some(1.0);
    before_caller.callees = vec![CalleeUsage {
        module: old.key.clone(),
        sites: 2,
    }];
    let mut before_test = metrics(&test);
    before_test.ce = 1;
    before_test.ce_sites = 1;
    before_test.instability = Some(1.0);
    before_test.callees = vec![CalleeUsage {
        module: old.key.clone(),
        sites: 1,
    }];
    let mut base_metrics = GraphMetrics {
        components: Default::default(),
        modules: vec![before_caller, old_stats, before_test],
        ..Default::default()
    };
    base_metrics.modules.sort_by(|a, b| a.module.cmp(&b.module));
    let mut stats: Vec<_> = head.modules.iter().map(metrics).collect();
    for s in &mut stats {
        if s.module == caller.key {
            s.ce = 2;
            s.ce_sites = 2;
            s.instability = Some(1.0);
            s.callees = vec![
                CalleeUsage {
                    module: first.key.clone(),
                    sites: 1,
                },
                CalleeUsage {
                    module: second.key.clone(),
                    sites: 1,
                },
            ];
        } else if s.module == first.key || s.module == second.key {
            // Each split part has one configured topic.
            s.topic_source = TopicSource::Settings;
            s.topics = vec![Topic {
                name: if s.module == first.key {
                    "Packages"
                } else {
                    "Filter"
                }
                .into(),
                source: TopicSource::Settings,
                methods: if s.module == first.key {
                    first.methods.iter().map(|m| m.name.clone()).collect()
                } else {
                    second.methods.iter().map(|m| m.name.clone()).collect()
                },
            }];
            s.ca_files = 1;
            s.ca_sites = 1;
            s.instability = Some(0.0);
            s.callers = vec![CallerUsage {
                module: caller.key.clone(),
                test: false,
                sites: 1,
                methods_used: vec![
                    if s.module == first.key {
                        "ПолучитьПакет"
                    } else {
                        "ДобавитьОтбор"
                    }
                    .into(),
                ],
                exports_total: 1,
                topics_used: vec![s.topics[0].name.clone()],
            }];
            if s.module == first.key {
                s.ca_test_files = 1;
                s.ca_test_sites = 1;
                s.callers.push(CallerUsage {
                    module: test.key.clone(),
                    test: true,
                    sites: 1,
                    methods_used: vec!["ПолучитьПакет".into()],
                    exports_total: 1,
                    topics_used: vec![s.topics[0].name.clone()],
                });
            }
        } else if s.module == test.key {
            s.ce = 1;
            s.ce_sites = 1;
            s.instability = Some(1.0);
            s.callees = vec![CalleeUsage {
                module: first.key.clone(),
                sites: 1,
            }];
        }
    }
    let mut r = report(
        head,
        GraphMetrics {
            components: Default::default(),
            modules: stats,
            ..Default::default()
        },
        ReportMode::Diff,
    );
    r.base = Some(base);
    r.base_metrics = Some(base_metrics);
    let deltas = [
        (DeltaRelation::Removed, Some(old.key.clone()), None),
        (DeltaRelation::Added, None, Some(first.key.clone())),
        (DeltaRelation::Added, None, Some(second.key.clone())),
        (
            DeltaRelation::Changed,
            Some(caller.key.clone()),
            Some(caller.key.clone()),
        ),
    ]
    .into_iter()
    .map(|(relation, base_module, head_module)| MetricDelta {
        relation,
        base: r
            .base_metrics
            .as_ref()
            .and_then(|g| g.modules.iter().find(|m| Some(&m.module) == base_module.as_ref()))
            .cloned(),
        head: r
            .head_metrics
            .modules
            .iter()
            .find(|m| Some(&m.module) == head_module.as_ref())
            .cloned(),
        base_module,
        head_module,
    })
    .collect();
    r.diff = Some(DiffResult {
        modules_added: vec![first.key.clone(), second.key.clone()],
        modules_removed: vec![old.key.clone()],
        modules_split: vec![Split {
            from: old.key.clone(),
            into: vec![first.key.clone(), second.key.clone()],
            methods: 3,
        }],
        modules_changed: vec![caller.key.clone()],
        methods_moved: old
            .methods
            .iter()
            .map(|m| MovedMethod {
                method: m.name.clone(),
                from: old.key.clone(),
                to: if m.name == "ДобавитьОтбор" {
                    second.key.clone()
                } else {
                    first.key.clone()
                },
                to_method: m.name.clone(),
                basis: MoveBasis::NameAndBody,
                base_line: m.name_line,
                line: m.name_line,
            })
            .collect(),
        edges_added: vec![
            ModuleEdgeDelta {
                from: caller.key.clone(),
                to: first.key.clone(),
                sites: 1,
            },
            ModuleEdgeDelta {
                from: caller.key.clone(),
                to: second.key.clone(),
                sites: 1,
            },
        ],
        edges_removed: vec![ModuleEdgeDelta {
            from: caller.key.clone(),
            to: old.key.clone(),
            sites: 2,
        }],
        sites_added: r.head.edges.clone(),
        sites_removed: r.base.as_ref().map(|s| s.edges.clone()).unwrap_or_default(),
        metric_deltas: deltas,
        exports_changed: [("ПолучитьПакет", 514), ("ДобавитьОтбор", 520)]
            .into_iter()
            .map(|(method, line)| {
                let mut callers = vec![SiteRef {
                    file: caller.path.clone(),
                    line,
                }];
                if method == "ПолучитьПакет" {
                    callers.push(SiteRef {
                        file: test.path.clone(),
                        line: 8,
                    });
                }
                callers.sort();
                ExportChange {
                    module: old.key.clone(),
                    method: method.into(),
                    change: ExportChangeKind::Moved,
                    callers_base: callers.clone(),
                    callers_head: callers,

                    compatibility: Compatibility::NotApplicable,
                    ..Default::default()
                }
            })
            .collect(),
        ..Default::default()
    });
    let mut findings = vec![Finding {
        rule: "ce".into(),
        level: Level::Warn,
        module: Some(caller.key.clone()),
        title: "module depends on more modules".into(),
        advice: Some("check whether the new dependency is necessary.".into()),
        message: "Outgoing coupling increased from 1 to 2 modules".into(),
        value: Some(2),
        base_value: Some(1),
        ..Default::default()
    }];
    for (method, line) in [("ПолучитьПакет", 514), ("ДобавитьОтбор", 520)] {
        findings.push(Finding {
            rule: "export-changed".into(),
            level: Level::Info,
            module: Some(old.key.clone()),
            title: "exported method with callers changed".into(),
            advice: Some("check compatibility with all callers.".into()),
            message: format!("Exported method {method} moved to another module"),
            sites: vec![SiteRef {
                file: caller.path.clone(),
                line,
            }],
            ..Default::default()
        });
    }
    r.settings.effective.topics = vec![
        TopicRule {
            name: "Packages".into(),
            modules: vec![first.name.clone()],
            methods: first.methods.iter().map(|m| m.name.clone()).collect(),
        },
        TopicRule {
            name: "Filter".into(),
            modules: vec![second.name.clone()],
            methods: second.methods.iter().map(|m| m.name.clone()).collect(),
        },
    ];
    describe_sample_topics(&mut r);
    set_findings(&mut r, findings);
    r
}

// Derive example metrics directly from edges without running the analyzer.
fn sample_metrics(modules: &[Module], edges: &[Edge]) -> Vec<ModuleMetrics> {
    use std::collections::{BTreeMap, BTreeSet};
    let by_key: BTreeMap<_, _> = modules.iter().map(|m| (&m.key, m)).collect();
    modules
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let mut s = metrics(m);
            s.topic_source = TopicSource::Settings;
            s.topics = (0..=i % 3)
                .map(|j| Topic {
                    name: format!("Topic {}", j + 1),
                    source: TopicSource::Settings,
                    methods: m
                        .methods
                        .iter()
                        .enumerate()
                        .filter(|(n, _)| n % (i % 3 + 1) == j)
                        .map(|(_, f)| f.name.clone())
                        .collect(),
                })
                .filter(|t| !t.methods.is_empty())
                .collect();
            let export_names: BTreeSet<_> = m
                .methods
                .iter()
                .filter(|f| f.export)
                .map(|f| f.name.as_str())
                .collect();
            s.topic_count = s
                .topics
                .iter()
                .filter(|t| t.methods.iter().any(|name| export_names.contains(name.as_str())))
                .count() as u32;
            let mut outgoing: BTreeMap<ModuleKey, u32> = BTreeMap::new();
            let mut incoming: BTreeMap<ModuleKey, Vec<&Edge>> = BTreeMap::new();
            let mut own_calls = BTreeSet::new();
            for e in edges {
                let Target::Internal { module: to, method } = &e.to else {
                    continue;
                };
                let Some(from) = &e.from_module else { continue };
                if from == &m.key
                    && to != &m.key
                    && (m.role == ProjectRole::Test || by_key[to].role == ProjectRole::Production)
                {
                    *outgoing.entry(to.clone()).or_default() += 1;
                }
                if to == &m.key {
                    if from == &m.key {
                        own_calls.insert(method.clone());
                    } else {
                        incoming.entry(from.clone()).or_default().push(e);
                    }
                }
            }
            s.ce = outgoing.len() as u32;
            s.ce_sites = outgoing.values().sum();
            s.callees = outgoing
                .into_iter()
                .map(|(module, sites)| CalleeUsage { module, sites })
                .collect();
            s.callers = incoming
                .into_iter()
                .map(|(module, list)| {
                    let used: BTreeSet<_> = list
                        .iter()
                        .filter_map(|e| match &e.to {
                            Target::Internal { method, .. } if export_names.contains(method.as_str()) => {
                                Some(method.clone())
                            }
                            _ => None,
                        })
                        .collect();
                    let topics_used = s
                        .topics
                        .iter()
                        .filter(|t| t.methods.iter().any(|f| used.contains(f)))
                        .map(|t| t.name.clone())
                        .collect();
                    CallerUsage {
                        test: by_key[&module].role == ProjectRole::Test,
                        module,
                        sites: list.len() as u32,
                        methods_used: used.into_iter().collect(),
                        exports_total: s.exports,
                        topics_used,
                    }
                })
                .collect();
            s.ca_files = s.callers.iter().filter(|c| !c.test).count() as u32;
            s.ca_sites = s.callers.iter().filter(|c| !c.test).map(|c| c.sites).sum();
            s.ca_test_files = s.callers.iter().filter(|c| c.test).count() as u32;
            s.ca_test_sites = s.callers.iter().filter(|c| c.test).map(|c| c.sites).sum();
            if s.ce + s.ca_files > 0 {
                s.instability =
                    Some((f64::from(s.ce) / f64::from(s.ce + s.ca_files) * 10000.0).round() / 10000.0);
            }
            if !own_calls.is_empty() {
                s.lcom4_groups = vec![vec![m.methods[0].name.clone(), "ТолькоВнутри".into()]];
                s.lcom4_groups.extend(
                    m.methods
                        .iter()
                        .filter(|f| f.name != m.methods[0].name && f.name != "ТолькоВнутри")
                        .map(|f| vec![f.name.clone()]),
                );
                s.lcom4 = s.lcom4_groups.len() as u32;
            }
            if m.role == ProjectRole::Production
                && matches!(m.kind, ModuleKind::CommonModule | ModuleKind::ManagerModule)
            {
                s.unused_exports = m
                    .methods
                    .iter()
                    .filter(|f| f.export)
                    .filter_map(|f| {
                        if s.callers
                            .iter()
                            .any(|c| !c.test && c.methods_used.contains(&f.name))
                        {
                            return None;
                        }
                        let state = if own_calls.contains(&f.name) {
                            UnusedState::InternalOnly
                        } else if s
                            .callers
                            .iter()
                            .any(|c| c.test && c.methods_used.contains(&f.name))
                        {
                            UnusedState::TestsOnly
                        } else {
                            UnusedState::NoCalls
                        };
                        Some(UnusedExport {
                            method: f.name.clone(),
                            state,
                        })
                    })
                    .collect();
            }
            s
        })
        .collect()
}

/// Sample project with 1,500 modules, 15,000 sites and three independent three-module cycles.
pub fn project_report() -> Report {
    let mut modules: Vec<_> = (0..1500)
        .map(|i| {
            let role = if i >= 1470 {
                ProjectRole::Test
            } else {
                ProjectRole::Production
            };
            let mut m = module(&format!("Модуль{i:04}"), role);
            m.lines = 50 + (i * 37 % 2951);
            if i % 3 == 0 {
                m.belonging = Belonging::Adopted;
            }
            if m.role == ProjectRole::Production {
                let (kind, owner, part, directory) = match i % 5 {
                    0 => (
                        ModuleKind::ManagerModule,
                        "Document",
                        Some("ManagerModule"),
                        "Documents",
                    ),
                    2 => (
                        ModuleKind::ObjectModule,
                        "Document",
                        Some("ObjectModule"),
                        "Documents",
                    ),
                    3 => (
                        ModuleKind::FormModule,
                        "DataProcessor",
                        Some("Form.Форма"),
                        "DataProcessors",
                    ),
                    4 => (
                        ModuleKind::CommandModule,
                        "CommonCommand",
                        Some("CommandModule"),
                        "CommonCommands",
                    ),
                    _ => (ModuleKind::CommonModule, "CommonModule", None, "CommonModules"),
                };
                m.kind = kind;
                m.owner = format!("{owner}.{}", m.name);
                m.part = part.map(String::from);
                m.key = ModuleKey::new(&m.project, &m.owner, part);
                let suffix = if m.kind == ModuleKind::FormModule {
                    "Forms/Форма/Module.bsl"
                } else if m.kind == ModuleKind::ManagerModule {
                    "ManagerModule.bsl"
                } else if m.kind == ModuleKind::ObjectModule {
                    "ObjectModule.bsl"
                } else {
                    "Module.bsl"
                };
                m.path = format!("ERP/src/{directory}/{}/{suffix}", m.name);
            }
            if m.role == ProjectRole::Production
                && matches!(m.kind, ModuleKind::CommonModule | ModuleKind::ManagerModule)
            {
                m.methods.extend([
                    method("НетВызовов", 25, true),
                    method("ТолькоТесты", 32, true),
                    method("ТолькоВнутри", 39, true),
                ]);
            }
            m
        })
        .collect();
    let mut edges = Vec::with_capacity(15000);
    for (i, m) in modules.iter().enumerate() {
        if i < 9 {
            edges.push(edge(m, &modules[i / 3 * 3 + (i + 1) % 3], 5, "ПолучитьПакет"));
        } else if i < 1470 {
            let count = if i % 8 == 0 { 25 } else { i % 13 };
            for j in 1..=count.min(1469 - i) {
                edges.push(edge(m, &modules[i + j], 3 + j as u32, "ПолучитьПакет"));
            }
        }
        if m.methods.iter().any(|f| f.name == "ТолькоВнутри") {
            let mut internal = edge(m, m, 24, "ТолькоВнутри");
            internal.from_method = Some("Служебная".into());
            internal.form = CallForm::Internal;
            edges.push(internal);
            edges.push(edge(&modules[1470 + i % 30], m, 5 + i as u32 / 30, "ТолькоТесты"));
        }
    }
    // Additional sites change call counts while preserving dependencies and SCCs.
    let originals = edges.clone();
    let mut last_lines = std::collections::BTreeMap::new();
    for e in &edges {
        let line = last_lines.entry(e.file.clone()).or_insert(0);
        *line = (*line).max(e.line);
    }
    let mut cursor = 0;
    while edges.len() < 15000 {
        let mut next = originals[cursor % originals.len()].clone();
        let line = last_lines.entry(next.file.clone()).or_insert(0);
        *line += 1;
        next.line = *line;
        next.method_line = next.line;
        edges.push(next);
        cursor += 1;
    }
    for m in &mut modules {
        m.lines = m.lines.max(
            edges
                .iter()
                .filter(|e| e.from_module.as_ref() == Some(&m.key))
                .map(|e| e.line + 2)
                .max()
                .unwrap_or(0),
        );
        m.methods[0].line_end = m.lines - 1;
        // Generated sites lie inside one large method. Internal methods and other exports follow.
        let mut line = m.lines + 1;
        for f in m.methods.iter_mut().skip(1) {
            f.line_start = line;
            f.name_line = line;
            f.line_end = line + 4;
            line += 7;
        }
        m.lines = line;
    }
    // The large method spans every generated site including this internal call.
    for e in &mut edges {
        if let Some(from) = modules.iter().find(|m| Some(&m.key) == e.from_module.as_ref()) {
            e.from_method = Some(from.methods[0].name.clone());
        }
    }
    let mut stats = sample_metrics(&modules, &edges);
    stats.sort_by(|a, b| a.module.cmp(&b.module));
    edges.sort();
    let cycles = (0..3)
        .map(|group| {
            let mut keys: Vec<_> = modules[group * 3..group * 3 + 3]
                .iter()
                .map(|m| m.key.clone())
                .collect();
            keys.sort();
            let mut cycle_edges = Vec::new();
            for from in &keys {
                for to in &keys {
                    let sites = edges
                        .iter()
                        .filter(|e| {
                            e.from_module.as_ref() == Some(from)
                                && matches!(&e.to,Target::Internal{module,..} if module==to)
                                && from != to
                        })
                        .count() as u32;
                    if sites > 0 {
                        cycle_edges.push(CycleEdge {
                            from: from.clone(),
                            to: to.clone(),
                            sites,
                        });
                    }
                }
            }
            Cycle {
                modules: keys,
                edges: cycle_edges,
            }
        })
        .collect();
    let mut violations = Vec::new();
    for from in &stats {
        for callee in &from.callees {
            if let Some(to) = stats.iter().find(|s| s.module == callee.module)
                && let (Some(a), Some(b)) = (from.instability, to.instability)
                && a < b
                && modules
                    .iter()
                    .any(|m| m.key == from.module && m.role == ProjectRole::Production)
            {
                violations.push(SdpViolation {
                    from: from.module.clone(),
                    to: to.module.clone(),
                    from_instability: a,
                    to_instability: b,
                });
            }
        }
    }
    modules.sort_by(|a, b| a.key.cmp(&b.key));
    let mut r = report(
        snapshot(modules, edges, "Large project"),
        GraphMetrics {
            components: Default::default(),
            modules: stats,
            cycles,
            sdp_violations: violations,

            ..Default::default()
        },
        ReportMode::Project,
    );
    r.settings.effective.topics = r
        .head_metrics
        .modules
        .iter()
        .flat_map(|s| {
            let name = r
                .head
                .modules
                .iter()
                .find(|m| m.key == s.module)
                .map(|m| m.name.clone())
                .unwrap_or_default();
            s.topics.iter().map(move |t| TopicRule {
                name: t.name.clone(),
                modules: vec![name.clone()],
                methods: t.methods.clone(),
            })
        })
        .collect();
    describe_sample_topics(&mut r);
    set_findings(
        &mut r,
        vec![Finding {
            rule: "new-cycle".into(),
            level: Level::Warn,
            title: "new dependency cycle".into(),
            advice: Some("break the cycle by extracting shared logic or reversing calls.".into()),
            message: "Found three independent cycles of three modules each".into(),
            value: Some(3),
            ..Default::default()
        }],
    );
    r
}

/// Traverse from orders to two new modules with exact sites including line 514.
pub fn query_report() -> Report {
    let mut r = diff_report();
    r.mode = ReportMode::Query;
    r.base = None;
    r.base_metrics = None;
    r.diff = None;
    set_findings(&mut r, vec![]);
    let roots: Vec<_> = r
        .head
        .modules
        .iter()
        .filter(|m| m.name == "ПадьЛуг_Заказы")
        .map(|m| QueryNode {
            module: m.key.clone(),
            method: None,
            depth: 0,
        })
        .collect();
    let mut nodes = roots.clone();
    nodes.extend(
        r.head
            .modules
            .iter()
            .filter(|m| m.name.starts_with("ПадьЛуг_Заплаты"))
            .map(|m| QueryNode {
                module: m.key.clone(),
                method: None,
                depth: 1,
            }),
    );
    r.query = Some(QueryResult {
        reference: vec![],
        masks: vec!["ПадьЛуг_Заказы".into()],
        direction: Direction::Callees,
        depth: 2,
        roots,
        nodes,
        sites: r
            .head
            .edges
            .iter()
            .filter(|e| e.file.contains("ПадьЛуг_Заказы/"))
            .cloned()
            .collect(),
    });
    r
}

/// Comparison without splits covering added, removed and edited modules.
pub fn plain_diff_report() -> Report {
    let mut report = diff_report();
    if let Some(diff) = &mut report.diff {
        diff.modules_split.clear();
        diff.methods_moved.clear();
    }
    report
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for (name, report) in [
        ("diff", diff_report()),
        ("diff-plain", plain_diff_report()),
        ("project", project_report()),
        ("query", query_report()),
    ] {
        fs::write_text(format!("out/{name}.html"), &render_html(&report))?;
    }
    Ok(())
}
