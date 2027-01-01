//! History totals, module sizes, callers, activity and co-changed pairs.
use super::context::{Context, fields};
use bsla_core::boundaries::counted_word;
use bsla_core::{GraphMetrics, HistoryInfo, ModuleKey, Snapshot};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// History section, `null` when unavailable.
pub(super) fn section(context: &Context) -> Value {
    let report = context.report;
    report.history.as_ref().map_or(Value::Null, |h| {
        // Use the history snapshot (base in diff, head in analyze) and
        // the same placement helper as the subsystem quality summary.
        let snapshot = report.base.as_ref().unwrap_or(&report.head);
        let stats = report.base_metrics.as_ref().unwrap_or(&report.head_metrics);
        let mut value = fields(
            json!(h),
            &[
                "since",
                "until",
                "commits_total",
                "commits_used",
                "commits_with_task",
                "modules",
                "pairs",
                "component_pairs",
                "ccp_inside_share",
            ],
        );
        value["modules"] = module_rows(h, snapshot, stats);
        value["pairs"] = pair_rows(h, stats);
        value
    })
}

/// History rows with module size and caller file count from the history snapshot.
fn module_rows(h: &HistoryInfo, snapshot: &Snapshot, stats: &GraphMetrics) -> Value {
    let sizes: BTreeMap<_, _> = snapshot.modules.iter().map(|m| (&m.key, m.lines)).collect();
    let callers: BTreeMap<_, _> = stats.modules.iter().map(|m| (&m.module, m.ca_files)).collect();
    json!(
        h.modules
            .iter()
            .map(|m| {
                let mut row = fields(
                    json!(m),
                    &[
                        "module",
                        "commits",
                        "tasks",
                        "wide_commit_share",
                        "hotspot",
                        "pain",
                    ],
                );
                row["lines"] = json!(sizes.get(&m.module).copied().unwrap_or(0));
                row["ca_files"] = json!(callers.get(&m.module).copied().unwrap_or(0));
                row["activity"] = json!(format!(
                    "{} {}, {} {}",
                    m.commits,
                    counted_word(m.commits as usize, ["change", "changes"]),
                    m.tasks,
                    counted_word(m.tasks as usize, ["task", "tasks"])
                ));
                row
            })
            .collect::<Vec<_>>()
    )
}

/// Co-changed pairs with a flag indicating placement of both modules in components.
fn pair_rows(h: &HistoryInfo, stats: &GraphMetrics) -> Value {
    let placed = crate::summary::PlacedObjects::new(&stats.components);
    let has_component = |key: &ModuleKey| placed.contains(key);
    json!(
        h.pairs
            .iter()
            .map(|p| {
                let mut row = json!(p);
                row["both_placed"] = json!(has_component(&p.a) && has_component(&p.b));
                row
            })
            .collect::<Vec<_>>()
    )
}
