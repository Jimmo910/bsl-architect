#![forbid(unsafe_code)]
//! Recheck reference rules against saved reports that use the current schema.
use bsla_core::{ReportMode, fs};
use serde::Serialize;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Serialize)]
struct Counts {
    mode: ReportMode,
    findings: BTreeMap<String, usize>,
    checks: BTreeMap<String, usize>,
    matches_saved: bool,
}

fn main() -> anyhow::Result<()> {
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    anyhow::ensure!(
        !files.is_empty(),
        "Provide at least one path to architecture.json"
    );
    let mut rows = Vec::new();
    for file in files {
        let report = bsla_report::parse_report(&fs::read_text(file)?).map_err(anyhow::Error::msg)?;
        let result = bsla_rules::evaluate(&bsla_rules::RuleInput {
            head: &report.head,
            head_metrics: &report.head_metrics,
            base: report.base.as_ref().zip(report.base_metrics.as_ref()),
            diff: report.diff.as_ref(),
            settings: &report.settings.effective,
            history: report.history.as_ref(),
            history_changed_modules: None,
        });
        let mut findings = BTreeMap::new();
        let mut checks = BTreeMap::new();
        let mut matches_saved = true;
        for rule in ["server-calls", "complexity-growth"] {
            let actual: Vec<_> = result.findings.iter().filter(|f| f.rule == rule).collect();
            let saved: Vec<_> = report.findings.iter().filter(|f| f.rule == rule).collect();
            matches_saved &= actual == saved;
            findings.insert(rule.into(), actual.len());
            checks.insert(rule.into(), result.checks.iter().filter(|c| c.id == rule).count());
        }
        rows.push(Counts {
            mode: report.mode,
            findings,
            checks,
            matches_saved,
        });
    }
    println!("{}", serde_json::to_string_pretty(&rows)?);
    anyhow::ensure!(
        rows.iter().all(|r| r.matches_saved),
        "Reference findings in the saved report differ from the current results"
    );
    Ok(())
}
