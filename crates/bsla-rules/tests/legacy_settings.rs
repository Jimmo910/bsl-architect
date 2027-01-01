#![forbid(unsafe_code)]

use bsla_core::*;
use bsla_rules::{RuleInput, evaluate};

#[test]
fn outgoing_dependency_growth_requires_strict_increase_even_below_threshold() {
    let module = Module {
        key: ModuleKey::new("П", "CommonModule.Работа", None),
        project: "П".into(),
        owner: "CommonModule.Работа".into(),
        name: "Работа".into(),
        ..Default::default()
    };
    let snapshot = Snapshot {
        modules: vec![module.clone()],
        ..Default::default()
    };
    let target = ModuleKey::new("П", "CommonModule.Цель", None);
    let metric = |ce, callees| GraphMetrics {
        modules: vec![ModuleMetrics {
            module: module.key.clone(),
            ce,
            callees,
            ..Default::default()
        }],
        ..Default::default()
    };
    let base = metric(4, vec![]);
    // Growth requires a new dependency with a new call site.
    let difference = DiffResult {
        sites_added: vec![Edge {
            kind: EdgeKind::Call,
            from_module: Some(module.key.clone()),
            to: Target::Internal {
                module: target.clone(),
                method: "Вызов".into(),
            },
            file: "П/Работа.bsl".into(),
            line: 5,
            ..Default::default()
        }],
        ..Default::default()
    };
    let settings = Settings {
        rules: [("ce".into(), RuleLevel::Warn)].into(),
        ..Default::default()
    };
    // Existing modules must grow strictly and exceed half the threshold (5 > 6 / 2). All cases add a
    // dependency and site so the comparison isolates strict growth.
    let arrived = vec![CalleeUsage {
        module: target,
        sites: 1,
    }];
    for (ce, expected) in [(3, vec![]), (4, vec![]), (5, vec![(Some(5), Some(4), Some(6))])] {
        let head = metric(ce, arrived.clone());
        let actual = evaluate(&RuleInput {
            head: &snapshot,
            head_metrics: &head,
            base: Some((&snapshot, &base)),
            diff: Some(&difference),
            settings: &settings,
            history: None,
            history_changed_modules: None,
        });
        assert_eq!(
            actual
                .findings
                .iter()
                .map(|f| (f.value, f.base_value, f.threshold))
                .collect::<Vec<_>>(),
            expected
        );
    }
}
