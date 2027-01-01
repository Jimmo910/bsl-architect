#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::needless_update)]
//! Exercise populated and empty sections with hand-built data.
#[path = "html_support/dom.rs"]
mod dom;
#[path = "../examples/sample_report.rs"]
#[allow(dead_code)]
mod samples;
use bsla_core::*;
use std::io::Write;
use std::process::{Command, Stdio};

/// Order manager module key.
fn order_key() -> ModuleKey {
    ModuleKey::new("ERP", "Document.Заказ", Some("ManagerModule"))
}

/// Data common module key.
fn data_key() -> ModuleKey {
    ModuleKey::new("ERP", "CommonModule.Данные", None)
}

// Use defaults for fields unrelated to this scenario.
fn sample() -> Report {
    let mut r = samples::diff_report();
    r.mode = ReportMode::Project;
    r.base = None;
    r.base_metrics = None;
    r.diff = None;
    r.settings.effective.architecture = ArchitectureSettings {
        layers: vec![ArchitectureLayers {
            name: "Слои".into(),
            order: vec!["Интерфейс".into(), "Данные".into()],
        }],
        ..Default::default()
    };
    let a = order_key();
    let b = data_key();
    r.head.modules = sample_modules(&a, &b);
    let edge = r.head.edges[0].clone();
    r.head.edges.clear();
    r.head.edges.push(Edge {
        from_module: Some(a.clone()),
        to: Target::External {
            module: "Documents.Основание".into(),
            method: "Проверить".into(),
        },
        file: "ERP/А.bsl".into(),
        line: 4,
        ..edge
    });
    r.head_metrics = sample_metrics(&a, &b);
    r.head_metrics.components = sample_components(&a, &b);
    r.head_metrics.boundaries = sample_boundaries(&a, &b);
    r.head_metrics.sdp_violations = vec![SdpViolation {
        from: a.clone(),
        to: b.clone(),
        from_instability: 0.1,
        to_instability: 0.8,
    }];
    r.history = Some(sample_history(&a, &b));
    r.findings = sample_findings(&a, &b);
    r.checks = vec![Check {
        id: "parse".into(),
        text: "All files parsed.".into(),
    }];
    r
}

fn sample_modules(a: &ModuleKey, b: &ModuleKey) -> Vec<Module> {
    vec![
        Module {
            key: a.clone(),
            name: "Document.Заказ/ManagerModule".into(),
            project: "ERP".into(),
            owner: "Document.Заказ".into(),
            kind: ModuleKind::ManagerModule,
            path: "ERP/А.bsl".into(),
            lines: 1200,
            module_vars: vec![ModuleVar {
                name: "Состояние".into(),
                export: false,
                line: 1,
            }],
            data_objects: vec!["Catalog.Товары".into()],
            methods: vec![Method {
                name: "Итог".into(),
                export: true,
                line_start: 3,
                line_end: 5,
                name_line: 3,
                regions: vec!["ПрограммныйИнтерфейс".into(), "Итоги".into()],
                visibility: Visibility::Public,
                context: MethodContext::Server,
                complexity: 7,
                parameters: vec![Param {
                    name: "Флаг".into(),
                    by_value: true,
                    default: Some("Истина".into()),
                    ..Default::default()
                }],
                annotations: vec![Annotation {
                    name: "Вместо".into(),
                    argument: Some("ИтогБазы".into()),
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
        Module {
            key: b.clone(),
            name: "Данные".into(),
            project: "ERP".into(),
            owner: "CommonModule.Данные".into(),
            kind: ModuleKind::CommonModule,
            path: "ERP/Б.bsl".into(),
            lines: 4000,
            methods: [3, 20]
                .into_iter()
                .map(|line| Method {
                    name: "Получить".into(),
                    export: true,
                    name_line: line,
                    line_start: line,
                    line_end: line + 2,
                    ..Default::default()
                })
                .collect(),
            common: Some(CommonModuleProps {
                server_call: true,
                privileged: true,
                ..Default::default()
            }),
            ..Default::default()
        },
    ]
}

fn sample_metrics(a: &ModuleKey, b: &ModuleKey) -> GraphMetrics {
    GraphMetrics {
        modules: vec![
            ModuleMetrics {
                module: a.clone(),
                lines: 1200,
                exports: 20,
                ca_files: 2,
                lcom4: 5,
                ce: 6,
                methods: 1,
                god: true,
                topic_source: TopicSource::Regions,
                caller_groups: vec![CallerGroup {
                    methods: vec!["Итог".into()],
                    callers: vec![b.clone()],
                    ..Default::default()
                }],
                callers: vec![CallerUsage {
                    module: b.clone(),
                    sites: 2,
                    methods_used: vec!["Итог".into()],
                    exports_total: 20,
                    ..Default::default()
                }],
                ..Default::default()
            },
            ModuleMetrics {
                module: b.clone(),
                lines: 50,
                exports: 1,
                ca_files: 10,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn sample_components(a: &ModuleKey, b: &ModuleKey) -> ComponentsReport {
    let x = ComponentKey::new("ERP", "Продажи");
    let y = ComponentKey::new("ERP", "Склад");
    ComponentsReport {
        coverage: SubsystemCoverage {
            subsystems: 2,
            components: 2,
            objects: 4,
            objects_in_own: 3,
            objects_placed: 3,
            objects_multi: 1,
            objects_none: 1,
            modules: 5,
            modules_in_own: 4,
            modules_placed: 4,
            ..Default::default()
        },
        components: vec![
            ComponentMetrics {
                key: x.clone(),
                objects: 2,
                modules: 2,
                ..Default::default()
            },
            ComponentMetrics {
                key: y.clone(),
                objects: 1,
                modules: 2,
                ..Default::default()
            },
        ],
        edges: vec![
            ComponentEdge {
                from: x.clone(),
                to: y.clone(),
                sites: 7,
                module_pairs: vec![(a.clone(), b.clone())],
                used_methods: 1,
                interface_methods: 4,
                used_modules: 1,
                interface_modules: 2,
                ..Default::default()
            },
            ComponentEdge {
                from: y.clone(),
                to: x.clone(),
                sites: 2,
                ..Default::default()
            },
        ],
        mutual: vec![(x.clone(), y.clone())],
        cycles: vec![vec![x, y]],
        contract_violations: vec![ContractViolation {
            contract: "Слои".into(),
            from: a.clone(),
            to: b.clone(),
            from_group: Some("Данные".into()),
            to_group: Some("Интерфейс".into()),
            sites: vec![SiteRef {
                file: "ERP/А.bsl".into(),
                line: 4,
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn sample_boundaries(a: &ModuleKey, b: &ModuleKey) -> BoundaryReport {
    let call = BoundaryCall {
        from: b.clone(),
        to: a.clone(),
        method: "Итог".into(),
        file: "ERP/Б.bsl".into(),
        line: 8,
        test: true,
        exempt: Some("family".into()),
        ..Default::default()
    };
    BoundaryReport {
        private_calls: vec![call.clone()],
        external_internal: vec![ExternalBoundaryCall {
            from: a.clone(),
            module: "Documents.Основание".into(),
            method: "Проверить".into(),
            file: "ERP/А.bsl".into(),
            line: 4,
            ..Default::default()
        }],
        overridable_calls: vec![BoundaryCall {
            method: "Входящий".into(),
            line: 18,
            ..call.clone()
        }],
        overridable_dependencies: vec![BoundaryCall {
            from: a.clone(),
            to: b.clone(),
            method: "Исходящий".into(),
            file: "ERP/А.bsl".into(),
            line: 28,
            ..call
        }],
        overridable_modules: vec![b.clone()],
        overridable_shape: vec![BoundaryMethod {
            module: b.clone(),
            method: "Пуск".into(),
            file: "ERP/Б.bsl".into(),
            line: 9,
            ..Default::default()
        }],
        exports_outside_api: vec![BoundaryMethod {
            module: a.clone(),
            method: "Итог".into(),
            file: "ERP/А.bsl".into(),
            line: 3,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn sample_history(a: &ModuleKey, b: &ModuleKey) -> HistoryInfo {
    HistoryInfo {
        since: "2025-12-01".into(),
        until: "2026-12-01".into(),
        commits_total: 12,
        commits_used: 10,
        commits_with_task: 8,
        modules: vec![
            ModuleHistory {
                module: a.clone(),
                commits: 8,
                tasks: 3,
                wide_commit_share: 0.25,
                hotspot: true,
                pain: true,
                ..Default::default()
            },
            ModuleHistory {
                module: b.clone(),
                commits: 4,
                tasks: 1,
                ..Default::default()
            },
        ],
        pairs: vec![ChangePair {
            a: a.clone(),
            b: b.clone(),
            shared: 3,
            degree: 0.5,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn sample_findings(a: &ModuleKey, b: &ModuleKey) -> Vec<Finding> {
    let mut findings = vec![Finding {
        rule: "ce".into(),
        level: Level::Warn,
        module: Some(a.clone()),
        title: "Increased coupling".into(),
        message: "Check new dependencies.".into(),
        advice: Some("Check calls.".into()),
        cause: Some(FindingCause::ModuleSplit {
            donor: b.clone(),
            parts: 2,
        }),
        sites: (1..=11)
            .map(|line| SiteRef {
                file: "ERP/А.bsl".into(),
                line,
            })
            .collect(),
        ..Default::default()
    }];
    findings.push(Finding {
        module: Some(b.clone()),
        sites: vec![],
        ..findings[0].clone()
    });
    findings
}

fn split_labels_report() -> Report {
    let mut r = sample();
    r.mode = ReportMode::Diff;
    let mut other = r.head.modules[0].clone();
    other.key = ModuleKey::new("Other", "Document.Заказ", Some("ManagerModule"));
    other.project = "Other".into();
    other.path = "Other/А.bsl".into();
    r.head.modules.push(other);
    let donor = r.head.modules[1].key.clone();
    let destinations = [r.head.modules[0].key.clone(), r.head.modules[2].key.clone()];
    r.head.modules[1].methods = ["Первый", "Второй"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            let line = u32::try_from(i).unwrap() + 1;
            Method {
                name: name.into(),
                name_line: line,
                line_start: line,
                line_end: line,
                export: true,
                ..Default::default()
            }
        })
        .collect();
    r.head_metrics.modules[1].topics = ["Первый", "Второй"]
        .into_iter()
        .map(|name| Topic {
            name: "Document.Заказ/ManagerModule".into(),
            source: TopicSource::Split,
            methods: vec![name.into()],
        })
        .collect();
    r.head_metrics.modules[1].topic_source = TopicSource::Split;
    r.head_metrics.modules[1].callers = vec![CallerUsage {
        module: destinations[0].clone(),
        topics_used: vec!["Document.Заказ/ManagerModule".into()],
        ..Default::default()
    }];
    r.base = Some(r.head.clone());
    r.base_metrics = Some(r.head_metrics.clone());
    r.diff = Some(DiffResult {
        modules_split: vec![Split {
            from: donor.clone(),
            into: destinations.to_vec(),
            methods: 2,
        }],
        methods_moved: ["Первый", "Второй"]
            .into_iter()
            .zip(destinations.iter())
            .map(|(name, to)| MovedMethod {
                method: name.into(),
                from: donor.clone(),
                to: to.clone(),
                to_method: name.into(),
                basis: MoveBasis::NameAndBody,
                ..Default::default()
            })
            .collect(),
        metric_deltas: r
            .head
            .modules
            .iter()
            .map(|m| MetricDelta {
                base_module: Some(m.key.clone()),
                head_module: Some(m.key.clone()),
                relation: DeltaRelation::Changed,
                base: None,
                head: None,
            })
            .collect(),
        ..Default::default()
    });
    r
}

/// Check server entry point counts for three combinations of role and common module kind.
fn server_count_pages() -> Vec<serde_json::Value> {
    [
        (ProjectRole::Production, ModuleKind::CommonModule, 1),
        (ProjectRole::Test, ModuleKind::CommonModule, 0),
        (ProjectRole::Production, ModuleKind::ManagerModule, 0),
    ]
    .into_iter()
    .map(|(role, kind, count)| {
        let mut report = sample();
        report.head.modules[1].role = role.clone();
        report.head.modules[1].kind = kind.clone();
        assert_eq!(report.head.modules[1].methods.len(), 2);
        assert_eq!(report.head_metrics.modules[1].exports, 1);
        let comment = bsla_report::render_comment(
            &report,
            &bsla_report::CommentOptions {
                artifacts_url: None,
                max_chars: 20000,
            },
        );
        assert!(
            comment.contains(&format!(
                "Server entry points: {count}, modules: {}.",
                usize::from(count > 0)
            )),
            "{comment}"
        );
        serde_json::json!([role, kind, count, comment])
    })
    .collect()
}

/// No metrics, modules, edges, history, findings or checks.
fn empty_report() -> Report {
    let mut empty = sample();
    empty.head_metrics = GraphMetrics::default();
    empty.settings.effective.architecture = ArchitectureSettings::default();
    empty.head.modules.clear();
    empty.head.edges.clear();
    empty.history = None;
    empty.history_note = Some("History disabled by --no-history.".into());
    empty.findings.clear();
    empty.checks.clear();
    empty
}

/// Compare two versions with duplicate method names, changed exports and a removed call.
fn diff_report() -> Report {
    let mut diff = sample();
    diff.mode = ReportMode::Diff;
    diff.base = Some(diff.head.clone());
    diff.base_metrics = Some(diff.head_metrics.clone());
    let a = diff.head.modules[0].key.clone();
    let mut second = diff.head.modules[0].methods[0].clone();
    second.name_line = 20;
    second.line_start = 20;
    second.line_end = 22;
    second.body_hash = "before".into();
    diff.head.modules[0].methods.push(second.clone());
    diff.base.as_mut().unwrap().modules[0].methods.push(second);
    diff.head.modules[0].methods[1].body_hash = "after".into();
    diff.head.modules[0].methods[1].name_line = 27;
    diff.head.modules[0].methods[1].line_start = 27;
    diff.head.modules[0].methods[1].line_end = 29;
    for snapshot in [&mut diff.head, diff.base.as_mut().unwrap()] {
        snapshot.modules[0].methods[0].regions[1] = "Продажи".into();
        snapshot.modules[0].methods[1].regions[1] = "Склад".into();
    }
    for metrics in [&mut diff.head_metrics, diff.base_metrics.as_mut().unwrap()] {
        metrics.modules[0].topics = ["Продажи", "Склад"]
            .into_iter()
            .map(|name| Topic {
                name: name.into(),
                source: TopicSource::Regions,
                methods: vec!["Итог".into()],
            })
            .collect();
    }
    diff.diff = Some(DiffResult {
        modules_changed: vec![a.clone()],
        removed_calls: vec![RemovedCall {
            kind: RemovedKind::Module,
            module: "Documents.Заказ".into(),
            target: Some(a.clone()),
            method: "Итог".into(),
            file: "ERP/Б.bsl".into(),
            line: 8,
            from_module: diff.head.modules[1].key.clone(),
            ..Default::default()
        }],
        methods_changed: vec![MethodChange {
            module: a.clone(),
            base_module: a.clone(),
            method: "Итог".into(),
            base_method: "Итог".into(),
            line: 27,
            base_line: 20,
            ..Default::default()
        }],
        exports_changed: vec![
            ExportChange {
                module: diff.head.modules[0].key.clone(),
                method: "Итог".into(),
                change: ExportChangeKind::SignatureChanged,
                compatibility: Compatibility::Incompatible,
                public: true,
                head_line: Some(27),
                base_line: Some(20),
                details: vec![SignatureChange::ParamRemoved {
                    name: "Флаг".into(),
                    index: 0,
                }],
                ..Default::default()
            },
            ExportChange {
                module: diff.head.modules[1].key.clone(),
                method: "Создать".into(),
                change: ExportChangeKind::Added,
                compatibility: Compatibility::Compatible,
                public: true,
                head_line: Some(9),
                ..Default::default()
            },
            ExportChange {
                module: diff.head.modules[0].key.clone(),
                method: "Итог".into(),
                change: ExportChangeKind::ExportRemoved,
                compatibility: Compatibility::Incompatible,
                head_line: Some(3),
                base_line: Some(3),
                ..Default::default()
            },
        ],
        metric_deltas: vec![MetricDelta {
            relation: DeltaRelation::Changed,
            base_module: Some(a.clone()),
            head_module: Some(a),
            base: Some(diff.base_metrics.as_ref().unwrap().modules[0].clone()),
            head: Some(diff.head_metrics.modules[0].clone()),
        }],
        ..Default::default()
    });
    diff
}

/// Instability values and the corresponding rendered comment cell.
fn instability_cases(diff: &Report) -> serde_json::Value {
    let cases: Vec<_> = [
        0.0_f64, 0.015, 0.025, 0.075, 0.125, 0.375, 0.625, 0.875, 0.9999, 1.0,
    ]
    .into_iter()
    .map(|value| {
        let mut comparison = diff.clone();
        for delta in &mut comparison.diff.as_mut().unwrap().metric_deltas {
            if let Some(stats) = &mut delta.base {
                stats.instability = Some(value);
            }
            if let Some(stats) = &mut delta.head {
                stats.instability = Some(value);
            }
        }
        let comment = bsla_report::render_comment(
            &comparison,
            &bsla_report::CommentOptions {
                artifacts_url: None,
                max_chars: 20000,
            },
        );
        let expected = comment
            .lines()
            .filter(|line| line.starts_with('|'))
            .filter_map(|line| line.split('|').nth(6))
            .map(str::trim)
            .find(|cell| cell.chars().next().is_some_and(|ch| ch.is_ascii_digit()))
            .unwrap()
            .to_owned();
        (value, expected)
    })
    .collect();
    serde_json::json!(cases)
}

/// Cohesion thresholds, LCOM4 and the corresponding comment cell.
fn cohesion_cases(diff: &Report) -> serde_json::Value {
    let cases: Vec<_> = [(0, 0, 1), (3, 5, 2), (3, 0, 4), (0, 5, 4), (3, 5, 5)]
        .into_iter()
        .map(|(yellow, red, value)| {
            let mut r = diff.clone();
            r.settings.effective.thresholds.cohesion_yellow = yellow;
            r.settings.effective.thresholds.cohesion_red = red;
            r.head_metrics.modules[0].lcom4 = value;
            r.diff.as_mut().unwrap().metric_deltas[0]
                .head
                .as_mut()
                .unwrap()
                .lcom4 = value;
            let comment = bsla_report::render_comment(
                &r,
                &bsla_report::CommentOptions {
                    artifacts_url: None,
                    max_chars: 20000,
                },
            );
            let cell = comment
                .lines()
                .find(|l| l.starts_with('|') && l.contains("Document.Заказ/Manager"))
                .unwrap()
                .split('|')
                .nth(7)
                .unwrap()
                .trim()
                .to_owned();
            (yellow, red, value, cell)
        })
        .collect();
    serde_json::json!(cases)
}

/// Ignore lines starting with # inside fenced blocks, including TOML comments in the guide.
fn guide_heading_list() -> Vec<&'static str> {
    let mut in_code_block = false;
    include_str!("../../../docs/GUIDE.md")
        .lines()
        .filter(|l| {
            if l.starts_with("```") {
                in_code_block = !in_code_block;
                return false;
            }
            !in_code_block && l.starts_with('#')
        })
        .map(|l| l.trim_start_matches('#').trim())
        .collect()
}

/// Collect the first line of every embedded guide code block in order.
fn guide_code_first_line_list() -> Vec<&'static str> {
    let mut previous_fence = false;
    let mut in_guide_code = false;
    include_str!("../../../docs/GUIDE.md")
        .lines()
        .filter(|l| {
            let opened = previous_fence;
            previous_fence = false;
            if l.starts_with("```") {
                in_guide_code = !in_guide_code;
                previous_fence = in_guide_code;
                return false;
            }
            opened
        })
        .collect()
}

/// Render the same reference lists in project and query modes.
fn reference_pages() -> (String, String) {
    let mut reference = sample();
    let source = reference.head.modules[0].key.clone();
    let target = reference.head.modules[1].key.clone();
    reference.head.modules[0].methods[0].context = MethodContext::Client;
    reference.head_metrics.modules[0].depth = 1;
    reference.head_metrics.modules[0].depth_next = Some(target.clone());
    reference.head_metrics.modules[0].envy = vec![Envy {
        method: "Итог".into(),
        line: 3,
        target: target.clone(),
        sites: 6,
        internal_sites: 1,
    }];
    reference.head_metrics.modules[0].server_calls = vec![ServerCalls {
        method: "Итог".into(),
        line: 3,
        sites: 4,
        in_loop: 1,
    }];
    reference.head_metrics.modules[1].pass_through = 1;
    let reference_html = bsla_report::render_html(&reference);
    reference.mode = ReportMode::Query;
    reference.query = Some(QueryResult {
        roots: vec![QueryNode {
            module: source.clone(),
            method: Some("Итог".into()),
            depth: 0,
        }],
        reference: vec![QueryReference {
            module: source.clone(),
            method: Some("Итог".into()),
            depth: 1,
            chain: vec![source, target],
            callers: 2,
            wide_commit_share: None,
            envy: reference.head_metrics.modules[0].envy.clone(),
        }],
        ..Default::default()
    });
    (reference_html, bsla_report::render_html(&reference))
}

/// All pages for the Node.js scenario.
fn sections_pages(server_counts: &[serde_json::Value]) -> serde_json::Value {
    let full = sample();
    let empty = empty_report();
    let diff = diff_report();
    let component_label =
        label::LabelContext::new(&full.head, None).component(&ComponentKey::new("ERP", "Продажи"));
    let instability = instability_cases(&diff);
    let cohesion = cohesion_cases(&diff);
    let guide_headings = guide_heading_list();
    let guide_code_first_lines = guide_code_first_line_list();
    let (reference_html, reference_query_html) = reference_pages();
    serde_json::json!({"reference":reference_html,"reference_query":reference_query_html,"server_counts":server_counts,"split_labels":bsla_report::render_html(&split_labels_report()),"cohesion":cohesion,"guide_headings":guide_headings,"guide_code_first_lines":guide_code_first_lines,"instability":instability,"component_label":component_label,"full":bsla_report::render_html(&full),"empty":bsla_report::render_html(&empty),"diff":bsla_report::render_html(&diff)})
}

#[test]
fn sections_behavior() {
    let server_counts = server_count_pages();
    let Some(node) = dom::node_with_jsdom("sections_behavior") else {
        return;
    };
    let pages = sections_pages(&server_counts);
    let mut child = Command::new(node)
        .args(["-e", include_str!("html_sections_behavior.js")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(pages.to_string().as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    println!("{}", String::from_utf8_lossy(&result.stdout));
}

#[test]
fn comment_guide_anchors_exist() {
    let r = samples::diff_report();
    let comment = bsla_report::render_comment(
        &r,
        &bsla_report::CommentOptions {
            artifacts_url: Some("https://example.test".into()),
            max_chars: 20000,
        },
    );
    let html = bsla_report::render_html(&r);
    let mut anchors = std::collections::BTreeSet::new();
    for tail in comment.split("architecture.html#").skip(1) {
        let anchor = tail.split([')', '"', ' ', '\n']).next().unwrap();
        anchors.insert(anchor);
        assert!(html.contains(&format!("id=\"{anchor}\"")));
    }
    assert_eq!(anchors, std::collections::BTreeSet::from(["guide"]));
}

#[test]
#[ignore = "Measures HTML size and render time for the full sample reports"]
fn saved_report_html_size_and_render_time() {
    let output = tempfile::tempdir().unwrap();
    for sample in [samples::diff_report, samples::project_report] {
        let path = output.path().join("report.json");
        bsla_core::fs::write_text(&path, &bsla_report::render_json(&sample())).unwrap();
        let report = bsla_report::parse_report(&bsla_core::fs::read_text(&path).unwrap()).unwrap();
        let started = std::time::Instant::now();
        let html = bsla_report::render_html(&report);
        let elapsed = started.elapsed();
        let (name, budget) = if report.mode == ReportMode::Diff {
            ("diff", 2_000_000)
        } else {
            ("analyze", 10_000_000)
        };
        println!(
            "{name}: HTML {} bytes, rendered in {:.3} s",
            html.len(),
            elapsed.as_secs_f64()
        );
        bsla_core::fs::write_text(output.path().join(format!("{name}.html")), &html).unwrap();
        assert!(html.len() <= budget, "{name}: {} > {budget} bytes", html.len());
    }
}

#[test]
fn local_method_renames_are_not_part_of_the_html_projection() {
    let mut report = samples::diff_report();
    let before = bsla_report::render_html(&report);
    report.diff.as_mut().unwrap().methods_renamed.push(MethodChange {
        module: report.head.modules[0].key.clone(),
        base_module: report.head.modules[0].key.clone(),
        method: "НовоеИмяТолькоДляJSON".into(),
        base_method: "ПрежнееИмяТолькоДляJSON".into(),
        line: 2,
        base_line: 1,
    });
    assert_eq!(bsla_report::render_html(&report), before);
}
