//! Revision comparison with labels and visible fields only.
use super::context::Context;
use super::rows::edge_rows;
use bsla_core::label::{LabelContext, removed_call_target};
use bsla_core::{DiffResult, ModuleKey, Report, ReportMode};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Omit fields unused on the page. Snapshots already contain method lists.
const HIDDEN: [&str; 5] = [
    "unresolved_added",
    "methods_added",
    "methods_changed",
    "methods_renamed",
    "hooks_changed",
];

/// Comparison section, `null` outside diff mode.
pub(super) fn section(context: &Context) -> Value {
    let report = context.report;
    let labels = &context.labels;
    let Some(d) = report.diff.as_ref().filter(|_| report.mode == ReportMode::Diff) else {
        return Value::Null;
    };
    let mut value = json!(d);
    let (body_changes, body_lines) = body_changes(report, d);
    value["body_changes"] = json!(body_changes);
    value["body_lines"] = json!(body_lines);
    if let Some(fields) = value.as_object_mut() {
        for key in HIDDEN {
            fields.remove(key);
        }
    }
    value["exports_changed"] = exports_changed(labels, d);
    value["removed_calls"] = removed_calls(report, labels, d);
    if let Some(rows) = value["modules_renamed"].as_array_mut() {
        for row in rows {
            if let Some(row) = row.as_object_mut() {
                row.remove("uuid");
            }
        }
    }
    value["sites_added"] = json!(edge_rows(&d.sites_added));
    value["sites_removed"] = json!(edge_rows(&d.sites_removed));
    value["metric_deltas"] = json!(
        d.metric_deltas
            .iter()
            .map(|d| json!({"relation":d.relation,"base_module":d.base_module,"head_module":d.head_module}))
            .collect::<Vec<_>>()
    );
    value
}

/// Count changed normalized bodies and list their lines by module.
/// Include internal methods without callers. Additions and removals
/// change the method list separately from matched body changes.
fn body_changes<'a>(
    report: &'a Report,
    d: &'a DiffResult,
) -> (BTreeMap<&'a ModuleKey, usize>, BTreeMap<&'a ModuleKey, Vec<u32>>) {
    let before: BTreeMap<_, _> = report
        .base
        .iter()
        .flat_map(|s| &s.modules)
        .flat_map(|m| {
            m.methods
                .iter()
                .map(move |method| ((&m.key, method.name_line), method))
        })
        .collect();
    let after: BTreeMap<_, _> = report
        .head
        .modules
        .iter()
        .flat_map(|m| {
            m.methods
                .iter()
                .map(move |method| ((&m.key, method.name_line), method))
        })
        .collect();
    let mut body_changes = BTreeMap::<_, usize>::new();
    let mut body_lines = BTreeMap::<_, Vec<_>>::new();
    for change in &d.methods_changed {
        if let Some((base, head)) = before
            .get(&(&change.base_module, change.base_line))
            .zip(after.get(&(&change.module, change.line)))
            && base.body_hash != head.body_hash
        {
            *body_changes.entry(&change.module).or_default() += 1;
            body_lines.entry(&change.module).or_default().push(change.line);
        }
    }
    (body_changes, body_lines)
}

fn exports_changed(labels: &LabelContext, d: &DiffResult) -> Value {
    json!(
        d.exports_changed
            .iter()
            .map(|change| {
                let mut row = json!(change);
                row["label"] = json!(labels.method(&change.module, &change.method));
                row
            })
            .collect::<Vec<_>>()
    )
}

/// Label a removed call using the base module or an external fallback.
fn removed_calls(report: &Report, labels: &LabelContext, d: &DiffResult) -> Value {
    json!(
        d.removed_calls
            .iter()
            .map(|call| {
                let mut row = json!(call);
                row["label"] = json!(
                    report
                        .base
                        .as_ref()
                        .and_then(|base| removed_call_target(base, call))
                        .map_or_else(
                            || format!("{}.{}", labels.external_module(&call.module), call.method),
                            |target| labels.method(&target, &call.method)
                        )
                );
                row
            })
            .collect::<Vec<_>>()
    )
}
