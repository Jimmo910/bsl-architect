use crate::input::RuleInput;
use bsla_core::*;
use std::collections::BTreeSet;

/// Exit code and reason for the final log line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExitDecision {
    pub code: i32,
    pub reason: String,
}

/// Findings and passed checks across all families.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Evaluation {
    pub findings: Vec<Finding>,
    pub checks: Vec<Check>,
}

impl std::ops::Deref for Evaluation {
    type Target = [Finding];
    fn deref(&self) -> &Self::Target {
        &self.findings
    }
}

/// Evaluate families while preserving JSON finding order.
pub fn evaluate(input: &RuleInput<'_>) -> Evaluation {
    let mut out = crate::rules::Findings {
        settings: input.settings,
        labels: bsla_core::label::LabelContext::new(input.head, input.base.map(|(base, _)| base)),
        items: vec![],
        checks: vec![],
        base_side_cell: Default::default(),
    };
    for family in crate::rules::FAMILIES {
        family(input, &mut out);
    }
    out.items.sort_by(|a, b| {
        b.level
            .cmp(&a.level)
            .then_with(|| a.rule.cmp(&b.rule))
            .then_with(|| a.module.cmp(&b.module))
            .then_with(|| a.cmp(b))
    });
    Evaluation {
        findings: out.items,
        checks: out.checks,
    }
}

/// Return 0 for information, 74 for warnings and 1 for blocking findings.
pub fn decide(findings: &[Finding], run_mode: RunMode) -> ExitDecision {
    let blocks: BTreeSet<_> = findings
        .iter()
        .filter(|f| f.level == Level::Block)
        .map(|f| f.rule.as_str())
        .collect();
    if !blocks.is_empty() && run_mode == RunMode::Block {
        return ExitDecision {
            code: 1,
            reason: format!(
                "Blocking rule violations: {}",
                blocks.into_iter().collect::<Vec<_>>().join(", ")
            ),
        };
    }
    if !blocks.is_empty() {
        return ExitDecision {
            code: 74,
            reason: format!(
                "Warnings present. In warn mode these blocking rules count as warnings: {}",
                blocks.into_iter().collect::<Vec<_>>().join(", ")
            ),
        };
    }
    if findings.iter().any(|f| f.level == Level::Warn) {
        return ExitDecision {
            code: 74,
            reason: "Warnings present".into(),
        };
    }
    ExitDecision {
        code: 0,
        reason: "no findings".into(),
    }
}
