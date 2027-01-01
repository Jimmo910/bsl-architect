// Keep Default in full fixtures so shared types can grow.
#![allow(clippy::needless_update)]
use super::*;

fn module() -> Module {
    Module {
        key: ModuleKey::new("П", "Document.Заказ", Some("Form.Основная")),
        project: "П".into(),
        owner: "Document.Заказ".into(),
        kind: ModuleKind::FormModule,
        part: Some("Form.Основная".into()),
        methods: vec![method("Первый", 1, 21), method("Второй", 10, 25)],
        ..Default::default()
    }
}
fn method(name: &str, line: u32, complexity: u32) -> Method {
    Method {
        name: name.into(),
        name_line: line,
        line_start: line,
        line_end: line + 8,
        context: MethodContext::Client,
        complexity,
        ..Default::default()
    }
}
fn run(
    head: &Module,
    base: &Module,
    calls: ServerCalls,
    diff: &DiffResult,
    settings: &Settings,
) -> Vec<Finding> {
    crate::evaluate(&RuleInput {
        head: &Snapshot {
            modules: vec![head.clone()],
            ..Default::default()
        },
        head_metrics: &GraphMetrics {
            modules: vec![ModuleMetrics {
                module: head.key.clone(),
                server_calls: vec![calls],
                ..Default::default()
            }],
            ..Default::default()
        },
        base: Some((
            &Snapshot {
                modules: vec![base.clone()],
                ..Default::default()
            },
            &GraphMetrics::default(),
        )),
        diff: Some(diff),
        settings,
        history: None,
        history_changed_modules: None,
    })
    .findings
    .into_iter()
    .filter(|f| ["server-calls", "complexity-growth"].contains(&f.rule.as_str()))
    .collect()
}
fn changed(m: &Module, line: u32, base_line: u32) -> DiffResult {
    DiffResult {
        methods_changed: vec![MethodChange {
            module: m.key.clone(),
            base_module: m.key.clone(),
            method: "Второй".into(),
            base_method: "Второй".into(),
            line,
            base_line,
            ..Default::default()
        }],
        ..Default::default()
    }
}
#[test]
fn server_calls_requires_changed_declaration_and_excess_or_loop() {
    let head = module();
    let settings = Settings::default();
    let diff = changed(&head, 10, 10);
    for (sites, in_loop, change, expected) in [
        (4, 0, true, 1),
        (3, 0, true, 0),
        (1, 1, true, 1),
        (2, 0, true, 0),
        (100, 10, false, 0),
    ] {
        let d = if change {
            diff.clone()
        } else {
            DiffResult::default()
        };
        let f = run(
            &head,
            &head,
            ServerCalls {
                method: "Второй".into(),
                line: 10,
                sites,
                in_loop,
                ..Default::default()
            },
            &d,
            &settings,
        );
        assert_eq!(f.len(), expected);
        if expected == 1 {
            assert_eq!(f[0].rule, "server-calls");
            assert_eq!(f[0].value, Some(sites.into()));
            assert_eq!(f[0].threshold, Some(3));
            assert_eq!(
                f[0].message,
                format!(
                    "Client method `Document.Заказ/Form.Основная.Второй` (line 10): server calls {sites}, in loops {in_loop}. Each call requires a server round trip (standard 487)."
                )
            );
        }
    }
    let d = DiffResult {
        methods_added: vec![MethodRef {
            module: head.key.clone(),
            method: "Второй".into(),
            line: 10,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        run(
            &head,
            &head,
            ServerCalls {
                method: "Второй".into(),
                line: 10,
                sites: 4,
                ..Default::default()
            },
            &d,
            &settings
        )[0]
        .rule,
        "server-calls"
    );
}
#[test]
fn complexity_growth_requires_base_over_threshold_and_strict_growth() {
    let base = module();
    let mut head = base.clone();
    let d = changed(&head, 10, 10);
    let settings = Settings::default();
    for (before, after, has_change, expected) in [
        (21, 22, true, 1),
        (20, 21, true, 0),
        (25, 25, true, 0),
        (25, 24, true, 0),
        (30, 31, false, 0),
        (1, 30, true, 0),
    ] {
        let mut base = base.clone();
        base.methods[1].complexity = before;
        head.methods[1].complexity = after;
        let diff = if has_change {
            d.clone()
        } else {
            DiffResult::default()
        };
        let f = run(&head, &base, ServerCalls::default(), &diff, &settings);
        assert_eq!(f.len(), expected, "{before} -> {after}");
        if expected == 1 {
            assert_eq!(f[0].rule, "complexity-growth");
            assert_eq!(f[0].base_value, Some(21));
            assert_eq!(f[0].value, Some(22));
            assert_eq!(
                f[0].message,
                "Cyclomatic complexity of method `Document.Заказ/Form.Основная.Второй` (line 10) increased from 21 to 22."
            );
        }
    }
    let diff = DiffResult {
        methods_added: vec![MethodRef {
            module: head.key.clone(),
            method: "Второй".into(),
            line: 10,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        run(&head, &base, ServerCalls::default(), &diff, &settings),
        vec![]
    );
}
#[test]
fn duplicate_names_use_only_exact_head_and_base_lines() {
    let mut base = module();
    base.methods[0].name = "Одинаковый".into();
    base.methods[1].name = "Одинаковый".into();
    base.methods[0].complexity = 100;
    let mut head = base.clone();
    head.methods[1].complexity = 26;
    let mut d = changed(&head, 10, 10);
    d.methods_changed[0].method = "Одинаковый".into();
    d.methods_changed[0].base_method = "Одинаковый".into();
    let f = run(
        &head,
        &base,
        ServerCalls {
            method: "Одинаковый".into(),
            line: 1,
            sites: 100,
            ..Default::default()
        },
        &d,
        &Settings::default(),
    );
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].rule, "complexity-growth");
    assert_eq!(f[0].base_value, Some(25));
    assert_eq!(f[0].value, Some(26));
    let f = run(
        &head,
        &base,
        ServerCalls {
            method: "Одинаковый".into(),
            line: 10,
            sites: 4,
            ..Default::default()
        },
        &d,
        &Settings::default(),
    );
    assert_eq!(
        f.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(),
        vec!["complexity-growth", "server-calls"]
    );
}
#[test]
fn reference_rules_honor_all_levels_and_add_no_checks_in_project_mode() {
    let base = module();
    let mut head = base.clone();
    head.methods[1].complexity = 26;
    let d = changed(&head, 10, 10);
    for level in [RuleLevel::Info, RuleLevel::Warn, RuleLevel::Block, RuleLevel::Off] {
        let mut s = Settings::default();
        s.rules.insert("server-calls".into(), level.clone());
        s.rules.insert("complexity-growth".into(), level.clone());
        let f = run(
            &head,
            &base,
            ServerCalls {
                method: "Второй".into(),
                line: 10,
                sites: 4,
                ..Default::default()
            },
            &d,
            &s,
        );
        let expected = match level {
            RuleLevel::Info => Some(Level::Info),
            RuleLevel::Warn => Some(Level::Warn),
            RuleLevel::Block => Some(Level::Block),
            RuleLevel::Off => None,
        };
        assert_eq!(f.len(), if expected.is_some() { 2 } else { 0 });
        for item in f {
            assert_eq!(Some(item.level), expected);
        }
    }
    let result = crate::evaluate(&RuleInput {
        head: &Snapshot {
            modules: vec![head.clone()],
            ..Default::default()
        },
        head_metrics: &GraphMetrics {
            modules: vec![ModuleMetrics {
                module: head.key,
                server_calls: vec![ServerCalls {
                    line: 10,
                    sites: 20,
                    in_loop: 2,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
        base: None,
        diff: None,
        settings: &Settings::default(),
        history: None,
        history_changed_modules: None,
    });
    assert_eq!(result.findings, vec![]);
    assert_eq!(result.checks, vec![]);
}
#[test]
fn reference_threshold_settings_are_typed_and_report_deviations() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("bsl-architect.toml");
    bsla_core::fs::write_text(&config, "[thresholds]\nserver_calls = 7\ncomplexity = 30\n").unwrap();
    let loaded = crate::load(dir.path(), None).unwrap();
    assert_eq!(loaded.settings.thresholds.server_calls, 7);
    assert_eq!(loaded.settings.thresholds.complexity, 30);
    assert_eq!(
        loaded
            .deviations
            .iter()
            .map(|d| (d.key.as_str(), d.default.as_str(), d.value.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("thresholds.complexity", "20", "30"),
            ("thresholds.server_calls", "3", "7")
        ]
    );
    for invalid in ["-1", "1.5", "\"три\""] {
        bsla_core::fs::write_text(
            &config,
            format!("[thresholds]\nserver_calls = {invalid}\n").as_str(),
        )
        .unwrap();
        assert!(
            crate::load(dir.path(), None)
                .unwrap_err()
                .to_string()
                .contains("thresholds.server_calls")
        );
    }
}

#[test]
fn reference_rules_only_report_changed_production_declarations() {
    let mut base = module();
    for role in [ProjectRole::Production, ProjectRole::Test] {
        base.role = role.clone();
        let mut head = base.clone();
        head.methods[1].complexity = 26;
        let diff = changed(&head, 10, 10);
        let result = run(
            &head,
            &base,
            ServerCalls {
                method: "Второй".into(),
                line: 10,
                sites: 4,
                ..Default::default()
            },
            &diff,
            &Settings::default(),
        );
        assert_eq!(
            result.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(),
            if role == ProjectRole::Production {
                vec!["complexity-growth", "server-calls"]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn declarations_on_the_same_line_are_selected_by_name_on_both_sides() {
    let mut base = module();
    base.methods[1].line_start = 1;
    base.methods[1].name_line = 1;
    base.methods[0].complexity = 1;
    base.methods[1].complexity = 21;
    let mut head = base.clone();
    head.methods[1].complexity = 22;
    let diff = changed(&head, 1, 1);
    let calls = ServerCalls {
        method: "Первый".into(),
        line: 1,
        sites: 4,
        ..Default::default()
    };
    let found = run(&head, &base, calls, &diff, &Settings::default());
    assert_eq!(
        found.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(),
        vec!["complexity-growth"]
    );
    assert_eq!((found[0].base_value, found[0].value), (Some(21), Some(22)));
    let mut diff = DiffResult {
        methods_added: vec![MethodRef {
            module: head.key.clone(),
            method: "Второй".into(),
            line: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    let calls = ServerCalls {
        method: "Первый".into(),
        line: 1,
        sites: 4,
        ..Default::default()
    };
    assert_eq!(
        run(&head, &base, calls.clone(), &diff, &Settings::default()),
        vec![]
    );
    diff.methods_added[0].method = "Первый".into();
    assert_eq!(
        run(&head, &base, calls, &diff, &Settings::default())[0].rule,
        "server-calls"
    );
}
