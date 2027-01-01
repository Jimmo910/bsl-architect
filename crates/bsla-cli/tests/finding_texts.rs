#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Check singular and plural forms in split and dependency growth messages.
use bsla_core::*;

fn module(name: &str) -> Module {
    Module {
        key: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
        name: name.into(),
        kind: ModuleKind::CommonModule,
        role: ProjectRole::Production,
        ..Default::default()
    }
}

#[test]
fn coupling_growth_agrees_with_dependency_count() {
    // Only one takes the singular. Counts ending in one, such as 21, still take the plural.
    for (count, phrase) in [
        (1, "one more module"),
        (2, "2 more modules"),
        (5, "5 more modules"),
        (11, "11 more modules"),
        (21, "21 more modules"),
    ] {
        let caller = module("Клиент");
        let mut head = Snapshot {
            modules: vec![caller.clone()],
            ..Default::default()
        };
        let mut current = ModuleMetrics {
            module: caller.key.clone(),
            ce: count,
            ..Default::default()
        };
        for index in 0..count {
            let target = module(&format!("Цель{index}"));
            current.callees.push(CalleeUsage {
                module: target.key.clone(),
                sites: 1,
            });
            head.modules.push(target);
        }
        let base = Snapshot {
            modules: vec![caller.clone()],
            ..Default::default()
        };
        let bm = GraphMetrics {
            modules: vec![ModuleMetrics {
                module: caller.key.clone(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let hm = GraphMetrics {
            modules: vec![current],
            ..Default::default()
        };
        let mut settings = Settings::default();
        settings.rules.retain(|rule, _| rule == "ce");
        // With a ce threshold of 1, any growth exceeds half the threshold.
        settings.thresholds.ce = 1;
        let diff = DiffResult {
            edges_added: head
                .modules
                .iter()
                .skip(1)
                .map(|target| ModuleEdgeDelta {
                    from: caller.key.clone(),
                    to: target.key.clone(),
                    sites: 1,
                })
                .collect(),
            sites_added: head
                .modules
                .iter()
                .skip(1)
                .map(|target| Edge {
                    kind: EdgeKind::Call,
                    from_module: Some(caller.key.clone()),
                    to: Target::Internal {
                        module: target.key.clone(),
                        method: "Выполнить".into(),
                    },
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let result = bsla_rules::evaluate(&bsla_rules::RuleInput {
            head: &head,
            head_metrics: &hm,
            base: Some((&base, &bm)),
            diff: Some(&diff),
            settings: &settings,
            history: None,
            history_changed_modules: None,
        });
        assert_eq!(result.findings.len(), 1);
        assert!(
            result.findings[0]
                .message
                .starts_with(&format!("`Клиент` now depends on {phrase} (")),
            "{}",
            result.findings[0].message
        );
    }
}

#[test]
fn usage_split_agrees_with_part_count() {
    for (count, phrase) in [
        (1, "1 module"),
        (2, "2 modules"),
        (5, "5 modules"),
        (11, "11 modules"),
        (21, "21 modules"),
    ] {
        let donor = module("Донор");
        let base = Snapshot {
            modules: vec![donor.clone()],
            ..Default::default()
        };
        let head = Snapshot {
            modules: (0..count).map(|i| module(&format!("Часть{i}"))).collect(),
            ..Default::default()
        };
        let bm = GraphMetrics {
            modules: vec![ModuleMetrics {
                module: donor.key.clone(),
                caller_groups: vec![
                    CallerGroup {
                        methods: vec!["Расчёт".into()],
                        ..Default::default()
                    },
                    CallerGroup {
                        methods: vec!["Отбор".into()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let hm = GraphMetrics::default();
        let diff = DiffResult {
            modules_split: vec![Split {
                from: donor.key,
                into: head.modules.iter().map(|m| m.key.clone()).collect(),
                methods: 2,
            }],
            ..Default::default()
        };
        let mut settings = Settings::default();
        settings.rules.retain(|rule, _| rule == "export-usage");
        let result = bsla_rules::evaluate(&bsla_rules::RuleInput {
            head: &head,
            head_metrics: &hm,
            base: Some((&base, &bm)),
            diff: Some(&diff),
            settings: &settings,
            history: None,
            history_changed_modules: None,
        });
        assert_eq!(result.findings.len(), 1);
        assert!(
            result.findings[0]
                .message
                .starts_with(&format!("`Донор` split into {phrase}. Base groups:")),
            "{}",
            result.findings[0].message
        );
    }
}
