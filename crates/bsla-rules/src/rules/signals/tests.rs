#![allow(clippy::needless_update)]
use super::*;
use crate::{Evaluation, decide, evaluate};

fn module(name: &str) -> Module {
    Module {
        key: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
        name: name.into(),
        owner: format!("CommonModule.{name}"),
        project: "Рабочий".into(),
        kind: ModuleKind::CommonModule,
        path: format!("Рабочий/{name}.bsl"),
        ..Default::default()
    }
}
fn method(name: &str) -> Method {
    Method {
        name: name.into(),
        export: true,
        name_line: 1,
        line_start: 1,
        line_end: 3,
        body_hash: name.into(),
        ..Default::default()
    }
}
fn site(from: &Module, to: &Module) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Own,
        from_module: Some(from.key.clone()),
        from_method: None,
        from_object: None,
        to: Target::Internal {
            module: to.key.clone(),
            method: "Запуск".into(),
        },
        file: from.path.clone(),
        line: 1,
        col: 0,
        method_line: 1,
        method_col: 0,
        method_end_col: 6,
    }
}
fn graph(modules: Vec<ModuleMetrics>) -> GraphMetrics {
    GraphMetrics {
        modules,
        ..Default::default()
    }
}
fn snapshot(modules: Vec<Module>) -> Snapshot {
    Snapshot {
        modules,
        ..Default::default()
    }
}
fn measured(module: &Module, ce: u32, ca_files: u32) -> ModuleMetrics {
    ModuleMetrics {
        module: module.key.clone(),
        ce,
        ca_files,
        instability: (ce + ca_files != 0).then(|| f64::from(ce) / f64::from(ce + ca_files)),
        ..Default::default()
    }
}
fn settings(rule: &str) -> Settings {
    Settings {
        rules: [(rule.into(), Settings::default().rules[rule].clone())].into(),
        ..Default::default()
    }
}
fn run(
    head: &Snapshot,
    hm: &GraphMetrics,
    base: &Snapshot,
    bm: &GraphMetrics,
    diff: &DiffResult,
    settings: &Settings,
) -> Evaluation {
    evaluate(&RuleInput {
        history: None,
        history_changed_modules: None,
        head,
        head_metrics: hm,
        base: Some((base, bm)),
        diff: Some(diff),
        settings,
    })
}
#[test]
fn sdp_new_dependency_and_exact_gap() {
    let (a, b) = (module("Устойчивый"), module("Изменчивый"));
    let head = snapshot(vec![a.clone(), b.clone()]);
    let mut diff = DiffResult {
        sites_added: vec![site(&a, &b)],
        edges_added: vec![ModuleEdgeDelta {
            from: a.key.clone(),
            to: b.key.clone(),
            sites: 1,
        }],
        ..Default::default()
    };
    let hm = graph(vec![measured(&a, 1, 9), measured(&b, 8, 2)]);
    let found = run(&head, &hm, &head, &hm, &diff, &settings("sdp"));
    assert_eq!(found.findings.len(), 1);
    assert_eq!(
        found.findings[0].message,
        "`Устойчивый` now depends on `Изменчивый`. Instability: 0.10 and 0.80. Changes to the less stable module may affect the stable one."
    );
    assert_eq!(found.checks.iter().filter(|c| c.id == "sdp").count(), 0);
    assert_eq!(decide(&found.findings, RunMode::Block).code, 0);
    for (ce, ca, expected) in [(2, 8, false), (3, 7, true), (0, 0, false), (0, 1, false)] {
        let hm = graph(vec![measured(&a, 1, 9), measured(&b, ce, ca)]);
        let result = run(&head, &hm, &head, &hm, &diff, &settings("sdp"));
        assert_eq!(result.findings.len(), usize::from(expected));
        assert_eq!(
            result.checks.iter().filter(|c| c.id == "sdp").count(),
            usize::from(!expected)
        );
    }
    let mut config = settings("sdp");
    config.thresholds.sdp_gap = 0.3;
    assert!(!exceeds_gap(&measured(&a, 1, 10), &measured(&b, 43, 67), 0.3)); // 43/110 - 1/11 = 0.3
    assert!(exceeds_gap(&measured(&a, 1, 10), &measured(&b, 44, 66), 0.3));
    assert!(!exceeds_gap(&measured(&a, 1, 1), &measured(&b, 1, 1), -0.0));
    let sites = std::mem::take(&mut diff.sites_added);
    assert_eq!(run(&head, &hm, &head, &hm, &diff, &config).findings, vec![]);
    diff.sites_added = sites;
    diff.edges_added.clear();
    assert_eq!(run(&head, &hm, &head, &hm, &diff, &config).findings, vec![]);
}

#[test]
fn sdp_requires_production_complete_enabled_diff() {
    let (a, mut b) = (module("А"), module("Б"));
    let mut head = snapshot(vec![a.clone(), b.clone()]);
    let hm = graph(vec![measured(&a, 1, 9), measured(&b, 8, 2)]);
    let diff = DiffResult {
        sites_added: vec![site(&a, &b)],
        edges_added: vec![ModuleEdgeDelta {
            from: a.key.clone(),
            to: b.key.clone(),
            sites: 1,
        }],
        ..Default::default()
    };
    let found = run(&head, &hm, &head, &hm, &diff, &settings("sdp"));
    assert_eq!(found.findings.len(), 1);
    assert_eq!(
        found.findings[0].sites,
        [SiteRef {
            file: a.path.clone(),
            line: 1
        }]
    );
    b.role = ProjectRole::Test;
    head.modules[1] = b;
    assert_eq!(
        run(&head, &hm, &head, &hm, &diff, &settings("sdp")).findings,
        vec![]
    );
    head.unparsed.push(UnparsedFile {
        file: "ошибка.bsl".into(),
        line: None,
        reason: "error".into(),
    });
    assert_eq!(
        run(&head, &hm, &head, &hm, &diff, &settings("sdp")).checks,
        vec![]
    );
    let mut config = settings("sdp");
    config.rules.insert("sdp".into(), RuleLevel::Off);
    assert_eq!(run(&head, &hm, &head, &hm, &diff, &config).findings, vec![]);
}

fn added(m: &Module) -> MethodRef {
    MethodRef {
        module: m.key.clone(),
        method: "Новый".into(),
        line: 1,
        ..Default::default()
    }
}
fn moved(from: &ModuleKey, to: &ModuleKey, method: &str) -> MovedMethod {
    MovedMethod {
        from: from.clone(),
        to: to.clone(),
        method: method.into(),
        to_method: method.into(),
        basis: MoveBasis::NameAndBody,
        base_line: 1,
        line: 1,
    }
}
fn groups() -> Vec<CallerGroup> {
    [(["А", "Б"], "Первый"), (["В", "Г"], "Второй")]
        .into_iter()
        .map(|(methods, caller)| {
            let mut group = CallerGroup {
                methods: methods.map(String::from).into(),
                ..Default::default()
            };
            group.callers = vec![module(caller).key];
            group
        })
        .collect()
}
fn usage_metric(m: &Module, exports: u32) -> ModuleMetrics {
    ModuleMetrics {
        module: m.key.clone(),
        exports,
        ca_files: 2,
        caller_groups: groups(),
        callers: ["Первый", "Второй"]
            .into_iter()
            .enumerate()
            .map(|(i, n)| CallerUsage {
                module: module(n).key,
                sites: 2,
                methods_used: groups()[i].methods.clone(),
                exports_total: exports,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}
#[test]
fn export_usage_growth_and_exclusion() {
    let mut m = module("Сервис");
    m.methods = vec![method("Новый")];
    let mut diff = DiffResult {
        methods_added: vec![added(&m)],
        ..Default::default()
    };
    let head = snapshot(vec![m.clone(), module("Первый"), module("Второй")]);
    let mut hm = graph(vec![usage_metric(&m, 5)]);
    let bm = graph(vec![usage_metric(&m, 4)]);
    let mut config = settings("export-usage");
    config.usage.min_exports = 4;
    config.usage.min_callers = 2;
    let found = run(&head, &hm, &head, &bm, &diff, &config);
    assert_eq!(found.findings.len(), 1);
    assert!(
        found.findings[0]
            .message
            .contains("part 1: methods 2 (`А`, `Б`), callers 1 (`Первый`), group share: 2/5 (40.0%)")
    );
    assert!(
        found.findings[0]
            .message
            .contains("part 2: methods 2 (`В`, `Г`), callers 1 (`Второй`), group share: 2/5 (40.0%)")
    );
    assert!(found.findings[0].message.contains("(40.0%); part 2:"));
    assert_eq!(decide(&found.findings, RunMode::Block).code, 0);
    assert_eq!(
        run(&head, &hm, &snapshot(vec![]), &graph(vec![]), &diff, &config)
            .findings
            .len(),
        1
    );
    hm.modules[0].exports = 4;
    diff.methods_added.clear();
    assert_eq!(run(&head, &hm, &head, &bm, &diff, &config).findings, vec![]);
    hm.modules[0].exports = 5;
    diff.methods_added = vec![added(&m)];
    hm.modules[0].caller_groups.truncate(1);
    assert_eq!(run(&head, &hm, &head, &bm, &diff, &config).findings, vec![]);
    hm.modules[0].caller_groups = groups();
    config.usage.exclude = vec!["сЕР*".into()];
    assert_eq!(run(&head, &hm, &head, &bm, &diff, &config).findings, vec![]);
    config.usage.exclude.clear();
    config.usage.min_callers = 3;
    assert_eq!(run(&head, &hm, &head, &bm, &diff, &config).findings, vec![]);
}

#[test]
fn export_usage_split_uses_shared_moved_methods() {
    let (m, a, b) = (module("Донор"), module("Расчёты"), module("Тексты"));
    let base = snapshot(vec![m.clone(), module("Первый"), module("Второй")]);
    let head = snapshot(vec![a.clone(), b.clone(), module("Первый"), module("Второй")]);
    let mut old = usage_metric(&m, 4);
    old.topics = vec![
        Topic {
            name: a.name.clone(),
            source: TopicSource::Split,
            methods: groups()[0].methods.clone(),
        },
        Topic {
            name: b.name.clone(),
            source: TopicSource::Split,
            methods: groups()[1].methods.clone(),
        },
    ];
    let diff = DiffResult {
        modules_split: vec![Split {
            from: m.key.clone(),
            into: vec![a.key.clone(), b.key.clone()],
            methods: 4,
        }],
        methods_moved: vec![
            moved(&m.key, &a.key, "А"),
            moved(&m.key, &a.key, "Б"),
            moved(&m.key, &b.key, "В"),
            moved(&m.key, &b.key, "Г"),
        ],
        ..Default::default()
    };
    let found = run(
        &head,
        &graph(vec![]),
        &base,
        &graph(vec![old]),
        &diff,
        &settings("export-usage"),
    );
    assert_eq!(found.findings.len(), 1);
    assert!(
        found.findings[0]
            .message
            .contains("part 1 → `Расчёты`; part 2 → `Тексты`")
    );
}

#[test]
fn god_module_growth_crossing_and_three_thresholds() {
    let m = module("Большой");
    let head = snapshot(vec![m.clone()]);
    let old = ModuleMetrics {
        module: m.key.clone(),
        lines: 1200,
        exports: 20,
        lcom4: 5,
        ce: 4,
        god: true,
        ..Default::default()
    };
    let diff = DiffResult::default();
    // Require at least 100 lines of growth and a new dependency for Outgoing coupling growth.
    for field in 0..3 {
        let mut new = old.clone();
        match field {
            0 => new.lines += 100,
            1 => new.exports += 1,
            _ => new.lcom4 += 1,
        }
        let found = run(
            &head,
            &graph(vec![new]),
            &head,
            &graph(vec![old.clone()]),
            &diff,
            &settings("god-module"),
        );
        // With line count unchanged, Cohesion growth alone does not count as module growth.
        assert_eq!(found.findings.len(), usize::from(field != 2));
        assert_eq!(
            found.checks.iter().filter(|c| c.id == "god-module").count(),
            usize::from(field == 2)
        );
    }
    for old_god in [false, true] {
        let mut before = old.clone();
        before.god = old_god;
        let result = run(
            &head,
            &graph(vec![old.clone()]),
            &head,
            &graph(vec![before]),
            &diff,
            &settings("god-module"),
        );
        assert_eq!(result.findings.len(), usize::from(!old_god));
        assert_eq!(
            result.checks.iter().filter(|c| c.id == "god-module").count(),
            usize::from(old_god)
        );
    }
    let mut new = old.clone();
    new.lines -= 1;
    assert_eq!(
        run(
            &head,
            &graph(vec![new]),
            &head,
            &graph(vec![old.clone()]),
            &diff,
            &settings("god-module")
        )
        .findings,
        vec![]
    );
    let mut new = old.clone();
    new.god = false;
    new.exports = 19;
    new.lines += 1;
    assert_eq!(
        run(
            &head,
            &graph(vec![new]),
            &head,
            &graph(vec![old]),
            &diff,
            &settings("god-module")
        )
        .findings,
        vec![]
    );
}

#[test]
fn server_api_only_new_exports_and_privilege() {
    let mut m = module("Серверный");
    m.methods = vec![method("Запуск")];
    let config = settings("server-api");
    let diff = DiffResult {
        methods_added: vec![MethodRef {
            module: m.key.clone(),
            method: "Запуск".into(),
            line: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    for server_call in [false, true] {
        for export in [false, true] {
            for privileged in [false, true] {
                m.common = Some(CommonModuleProps {
                    server: true,
                    server_call,
                    privileged,
                    ..Default::default()
                });
                m.methods[0].export = export;
                let head = snapshot(vec![m.clone()]);
                let found = run(
                    &head,
                    &graph(vec![]),
                    &snapshot(vec![]),
                    &graph(vec![]),
                    &diff,
                    &config,
                );
                assert_eq!(found.findings.len(), usize::from(server_call && export));
                if server_call && export {
                    assert_eq!(found.findings[0].message.contains("privileged"), privileged);
                    assert_eq!(
                        found.findings[0].sites,
                        vec![SiteRef {
                            file: m.path.clone(),
                            line: 1
                        }]
                    );
                }
                assert_eq!(
                    run(
                        &head,
                        &graph(vec![]),
                        &head,
                        &graph(vec![]),
                        &DiffResult::default(),
                        &config
                    )
                    .findings,
                    vec![]
                );
            }
        }
    }
}

#[test]
fn server_api_reports_existing_method_that_gained_export() {
    let mut m = module("Серверный");
    m.common = Some(CommonModuleProps {
        server_call: true,
        ..Default::default()
    });
    m.methods = vec![method("Открытый")];
    let head = snapshot(vec![m.clone()]);
    let mut old = m.clone();
    old.methods[0].export = false;
    let mut base = snapshot(vec![old]);
    let metrics = graph(vec![]);
    let mut diff = DiffResult {
        methods_changed: vec![MethodChange {
            module: m.key.clone(),
            method: "Открытый".into(),
            base_module: m.key.clone(),
            base_method: "Открытый".into(),
            base_line: 1,
            line: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    let config = settings("server-api");
    let found = run(&head, &metrics, &base, &metrics, &diff, &config);
    assert_eq!(found.findings.len(), 1);
    assert_eq!(found.findings[0].rule, "server-api");
    assert_eq!(
        found.findings[0].message,
        "New exported method `Серверный.Открытый` is available to clients via a server call. Check permissions and parameters on the server."
    );
    // Editing an exposed method body adds no entry point.
    base.modules[0].methods[0].export = true;
    assert_eq!(
        run(&head, &metrics, &base, &metrics, &diff, &config).findings,
        vec![]
    );
    // Removing an export does not expand the server interface.
    m.methods[0].export = false;
    assert_eq!(
        run(&snapshot(vec![m]), &metrics, &base, &metrics, &diff, &config).findings,
        vec![]
    );
    // Use only the changed declaration pair published by bsla-diff.
    diff.methods_changed.clear();
    base.modules[0].methods[0].export = false;
    assert_eq!(
        run(&head, &metrics, &base, &metrics, &diff, &config).findings,
        vec![]
    );
}

#[test]
fn all_signal_rules_are_silent_in_analyze() {
    let mut m = module("Серверный");
    m.methods = vec![method("Запуск")];
    m.common = Some(CommonModuleProps {
        server_call: true,
        ..Default::default()
    });
    let head = snapshot(vec![m.clone()]);
    let hm = graph(vec![ModuleMetrics {
        module: m.key,
        god: true,
        caller_groups: groups(),
        ..Default::default()
    }]);
    assert_eq!(
        evaluate(&RuleInput {
            history: None,
            history_changed_modules: None,
            head: &head,
            head_metrics: &hm,
            base: None,
            diff: None,
            settings: &Settings::default()
        })
        .iter()
        .filter(|f| ["sdp", "export-usage", "god-module", "server-api"].contains(&f.rule.as_str()))
        .count(),
        0
    );
}

#[test]
fn region_topics_growth_rules_and_priority() {
    let m = module("Темы");
    let head = snapshot(vec![m.clone()]);
    for (source, before, after, expected) in [
        (TopicSource::Regions, 1, 2, 1),
        (TopicSource::Lcom4, 0, 1, 0),
        (TopicSource::Lcom4, 0, 2, 1),
        (TopicSource::Regions, 2, 2, 0),
    ] {
        let bm = graph(vec![ModuleMetrics {
            module: m.key.clone(),
            topic_source: source.clone(),
            topic_count: before,
            region_topics: if source == TopicSource::Regions { before } else { 0 },
            ..Default::default()
        }]);
        let hm = graph(vec![ModuleMetrics {
            module: m.key.clone(),
            topic_source: TopicSource::Regions,
            topic_count: after,
            ..Default::default()
        }]);
        let config = settings("topics");
        assert_eq!(
            run(&head, &hm, &head, &bm, &DiffResult::default(), &config)
                .findings
                .len(),
            expected
        );
        assert_eq!(
            run(
                &head,
                &hm,
                &snapshot(vec![]),
                &graph(vec![]),
                &DiffResult::default(),
                &config
            )
            .findings,
            vec![]
        );
        assert_eq!(
            evaluate(&RuleInput {
                history: None,
                history_changed_modules: None,
                head: &head,
                head_metrics: &hm,
                base: None,
                diff: None,
                settings: &config
            })
            .findings,
            vec![]
        );
    }
}

#[test]
fn shared_label_guard_for_every_signal_rule_and_levels() {
    for document in [false, true] {
        let mut m = module("Заказ");
        if document {
            m.owner = "Document.Заказ".into();
            m.part = Some("ManagerModule".into());
            m.key = ModuleKey::new("Рабочий", &m.owner, m.part.as_deref());
            m.name = "Document.Заказ/ManagerModule".into();
            m.kind = ModuleKind::ManagerModule;
        }
        m.methods = vec![method("Новый")];
        let mut server = module("Сосед");
        server.methods = vec![method("НоваяТочка")];
        server.common = Some(CommonModuleProps {
            server_call: true,
            ..Default::default()
        });
        let head = snapshot(vec![
            m.clone(),
            server.clone(),
            module("Первый"),
            module("Второй"),
        ]);
        let labels = bsla_core::label::LabelContext::new(&head, None);
        let bm = graph(vec![usage_metric(&m, 19)]);
        let mut current = usage_metric(&m, 20);
        current.god = true;
        current.lines = 1200;
        current.lcom4 = 5;
        current.ce = 4;
        current.ca_files = 36;
        current.instability = Some(0.1);
        let hm = graph(vec![current, measured(&server, 8, 2)]);
        let diff = DiffResult {
            sites_added: vec![site(&m, &server)],
            edges_added: vec![ModuleEdgeDelta {
                from: m.key.clone(),
                to: server.key.clone(),
                sites: 1,
            }],
            methods_added: vec![
                added(&m),
                MethodRef {
                    module: server.key.clone(),
                    method: "НоваяТочка".into(),
                    line: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let rules = ["god-module", "export-usage", "sdp", "server-api"];
        let mut config = Settings {
            rules: Settings::default()
                .rules
                .into_iter()
                .filter(|(r, _)| rules.contains(&r.as_str()))
                .collect(),
            ..Default::default()
        };
        config.usage.min_exports = 4;
        config.usage.min_callers = 2;
        let mut base = head.clone();
        base.modules
            .iter_mut()
            .find(|m| m.key == server.key)
            .unwrap()
            .methods
            .clear();
        let result = run(&head, &hm, &base, &bm, &diff, &config);
        assert_eq!(result.findings.len(), rules.len());
        assert_eq!(
            result
                .findings
                .iter()
                .map(|f| f.rule.as_str())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(rules)
        );
        for f in result.findings {
            let text = format!("{} {} {:?}", f.title, f.message, f.advice);
            let label = if f.rule == "server-api" {
                labels.method(&server.key, "НоваяТочка")
            } else {
                labels.module(&m.key)
            };
            assert!(f.message.contains(&label), "{}: {text}", f.rule);
            crate::tests::assert_display_labels(&text, if document { &["Заказ/Manager"] } else { &[] });
        }
        for rule in rules {
            for (level, expected) in [
                (RuleLevel::Info, Some(Level::Info)),
                (RuleLevel::Warn, Some(Level::Warn)),
                (RuleLevel::Block, Some(Level::Block)),
                (RuleLevel::Off, None),
            ] {
                let mut config = config.clone();
                config.rules = [(rule.into(), level)].into();
                let found = run(&head, &hm, &base, &bm, &diff, &config);
                assert_eq!(
                    found
                        .findings
                        .iter()
                        .map(|f| (f.rule.as_str(), f.level.clone()))
                        .collect::<Vec<_>>(),
                    expected.map(|level| vec![(rule, level)]).unwrap_or_default()
                );
            }
        }
    }
}

#[test]
fn signal_checks_require_both_complete_revisions_and_enabled_rules() {
    let head = snapshot(vec![module("Чистый")]);
    let metrics = graph(vec![]);
    let diff = DiffResult::default();
    let mut config = Settings {
        rules: [
            ("god-module".into(), RuleLevel::Warn),
            ("sdp".into(), RuleLevel::Info),
        ]
        .into(),
        ..Default::default()
    };
    let checks = |head: &Snapshot, base: &Snapshot, config: &Settings| {
        run(head, &metrics, base, &metrics, &diff, config).checks
    };
    assert_eq!(
        checks(&head, &head, &config),
        vec![
            Check {
                id: "modules".into(),
                text: "No new or removed modules.".into(),
            },
            Check {
                id: "god-module".into(),
                text: "No new overloaded modules.".into(),
            },
            Check {
                id: "sdp".into(),
                text: "No new dependencies from stable modules to less stable ones.".into(),
            },
        ]
    );
    let mut incomplete = head.clone();
    incomplete.unparsed.push(UnparsedFile {
        file: "Рабочий/Ошибка.bsl".into(),
        line: Some(1),
        reason: "unmatched region".into(),
    });
    assert_eq!(checks(&head, &incomplete, &config), vec![]);
    assert_eq!(checks(&incomplete, &head, &config), vec![]);
    config.rules.insert("god-module".into(), RuleLevel::Off);
    config.rules.insert("sdp".into(), RuleLevel::Off);
    assert_eq!(
        checks(&head, &head, &config),
        vec![Check {
            id: "modules".into(),
            text: "No new or removed modules.".into(),
        }]
    );
}

#[test]
fn sdp_compares_unrounded_ratios_and_handles_full_counter_range() {
    let (a, b) = (module("Основа"), module("Изменяемый"));
    let mut from = measured(&a, 1, 9);
    let mut to = measured(&b, 20001, 79999);
    // Both targets round to 0.20 but the true difference differs from 0.1.
    from.instability = Some(0.1);
    to.instability = Some(0.2);
    assert!(exceeds_gap(&from, &to, 0.1));
    to.ce = 19999;
    to.ca_files = 80001;
    assert!(!exceeds_gap(&from, &to, 0.1));
    let from = measured(&a, 1, u32::MAX - 1);
    let mut to = measured(&b, u32::MAX - 1, 1);
    to.ce = u32::MAX;
    to.ca_files = u32::MAX;
    assert!(exceeds_gap(&from, &to, 0.1));
    assert!(!exceeds_gap(&from, &to, 0.5));
    assert!(exceeds_gap(&from, &to, f64::MIN_POSITIVE));
    for gap in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
        assert!(!exceeds_gap(&from, &to, gap));
    }
}

#[test]
fn god_module_ignores_test_growth_and_keeps_clean_check() {
    let mut m = module("ЮТОбщий");
    m.role = ProjectRole::Test;
    let base = ModuleMetrics {
        module: m.key.clone(),
        lines: 1195,
        exports: 48,
        lcom4: 43,
        ce: 12,
        god: true,
        ..Default::default()
    };
    let head = ModuleMetrics {
        lines: 1295, // An increase of 100 would trigger a production finding.
        ..base.clone()
    };
    let snapshot = snapshot(vec![m]);
    let found = run(
        &snapshot,
        &graph(vec![head]),
        &snapshot,
        &graph(vec![base]),
        &DiffResult::default(),
        &settings("god-module"),
    );
    assert_eq!(found.findings, vec![]);
    assert_eq!(found.checks.iter().filter(|c| c.id == "god-module").count(), 1);
}

#[test]
fn usage_group_share_counts_union_of_overlapping_callers() {
    let mut m = module("Сервис");
    m.methods = ["А", "Б", "В", "Г", "Д"].into_iter().map(method).collect();
    let snapshot = snapshot(vec![
        m.clone(),
        module("Первый"),
        module("Второй"),
        module("Третий"),
    ]);
    let mut metric = usage_metric(&m, 5);
    metric.ca_files = 3;
    metric.caller_groups[0].methods = vec!["А".into(), "Б".into(), "В".into()];
    metric.caller_groups[1].methods = vec!["Г".into(), "Д".into()];
    metric.callers[1].methods_used = vec!["Г".into(), "Д".into()];
    metric.caller_groups[0].callers.push(module("Третий").key.clone());
    metric.callers.push(CallerUsage {
        module: module("Третий").key,
        methods_used: vec!["Б".into(), "В".into()],
        exports_total: 5,
        sites: 2,
        ..Default::default()
    });
    let mut base = snapshot.clone();
    base.modules[0].methods.pop();
    let mut config = settings("export-usage");
    config.usage.min_exports = 4;
    config.usage.min_callers = 2;
    let found = run(
        &snapshot,
        &graph(vec![metric]),
        &base,
        &graph(vec![usage_metric(&m, 4)]),
        &DiffResult {
            methods_added: vec![MethodRef {
                module: m.key.clone(),
                method: "Д".into(),
                line: 1,
                ..Default::default()
            }],
            ..Default::default()
        },
        &config,
    );
    assert_eq!(found.findings.len(), 1);
    let text = &found.findings[0].message;
    assert!(text.contains("group share: 3/5 (60.0%)"), "{text}");
}

#[test]
fn server_api_does_not_assign_an_added_private_branch_to_existing_export() {
    let mut old = module("Серверный");
    old.common = Some(CommonModuleProps {
        server_call: true,
        ..Default::default()
    });
    old.methods = vec![Method {
        name_line: 2,
        line_start: 2,
        ..method("Итог")
    }];
    let mut head = old.clone();
    head.methods.push(Method {
        export: false,
        name_line: 5,
        line_start: 5,
        ..method("Итог")
    });
    let diff = DiffResult {
        methods_added: vec![MethodRef {
            module: old.key.clone(),
            method: "Итог".into(),
            line: 5,
            ..Default::default()
        }],
        ..Default::default()
    };
    for export in [false, true] {
        head.methods[1].export = export;
        let found = run(
            &snapshot(vec![head.clone()]),
            &graph(vec![]),
            &snapshot(vec![old.clone()]),
            &graph(vec![]),
            &diff,
            &settings("server-api"),
        )
        .findings;
        assert_eq!(found, vec![]);
    }
}

#[test]
fn split_methods_with_equal_names_in_two_projects_keep_exact_destinations() {
    let (donor, first) = (module("Донор"), module("Сервис"));
    let mut second = first.clone();
    second.project = "Другой".into();
    second.key = ModuleKey::new("Другой", &second.owner, None);
    let mut metric = usage_metric(&donor, 4);
    metric.topics = vec![Topic {
        name: "Сервис".into(),
        source: TopicSource::Split,
        methods: groups()[0].methods.clone(),
    }];
    let diff = DiffResult {
        modules_split: vec![Split {
            from: donor.key.clone(),
            into: vec![first.key.clone(), second.key.clone()],
            methods: 4,
        }],
        methods_moved: vec![
            moved(&donor.key, &first.key, "А"),
            moved(&donor.key, &second.key, "В"),
        ],
        ..Default::default()
    };
    let found = run(
        &snapshot(vec![first, second]),
        &graph(vec![]),
        &snapshot(vec![donor]),
        &graph(vec![metric]),
        &diff,
        &settings("export-usage"),
    );
    assert_eq!(found.findings.len(), 1);
    assert!(
        found.findings[0]
            .message
            .contains("part 1 → `Рабочий: Сервис`; part 2 → `Другой: Сервис`")
    );
}

#[test]
fn server_api_unique_head_can_gain_export_when_all_base_branches_were_private() {
    let mut old = module("Серверный");
    old.common = Some(CommonModuleProps {
        server_call: true,
        ..Default::default()
    });
    old.methods = vec![
        Method {
            export: false,
            name_line: 2,
            line_start: 2,
            ..method("Итог")
        },
        Method {
            export: false,
            name_line: 5,
            line_start: 5,
            ..method("Итог")
        },
    ];
    let mut head = old.clone();
    head.methods.truncate(1);
    head.methods[0].export = true;
    let diff = DiffResult {
        methods_changed: vec![MethodChange {
            module: head.key.clone(),
            method: "Итог".into(),
            base_module: old.key.clone(),
            base_method: "Итог".into(),
            base_line: 2,
            line: 2,
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = run(
        &snapshot(vec![head.clone()]),
        &graph(vec![]),
        &snapshot(vec![old]),
        &graph(vec![]),
        &diff,
        &settings("server-api"),
    );
    assert_eq!(found.findings.len(), 1);
    assert_eq!(
        found.findings[0].sites,
        vec![SiteRef {
            file: head.path,
            line: 2
        }]
    );
}
