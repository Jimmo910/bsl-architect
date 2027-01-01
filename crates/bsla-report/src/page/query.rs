//! Query masks, roots, nodes, sites and labeled reference rows.
use super::context::{Context, fields};
use super::rows::edge_rows;
use bsla_core::QueryReference;
use bsla_core::ReportMode;
use serde_json::{Value, json};

/// Query section, `null` outside query mode.
pub(super) fn section(context: &Context) -> Value {
    let report = context.report;
    report
        .query
        .as_ref()
        .filter(|_| report.mode == ReportMode::Query)
        .map_or(Value::Null, |q| {
            json!({"masks":q.masks,"direction":q.direction,"depth":q.depth,"roots":q.roots,"nodes":q.nodes,
            "sites":edge_rows(&q.sites),
            "reference":q.reference.iter().map(|r| reference_row(context, r)).collect::<Vec<_>>()})
        })
}

/// Reference row with label, chain parts and feature envy method labels.
fn reference_row(context: &Context, r: &QueryReference) -> Value {
    let report = context.report;
    let labels = &context.labels;
    let mut row = fields(json!(r), &["depth", "callers", "wide_commit_share", "envy"]);
    row["label"] = json!(
        r.method
            .as_ref()
            .map_or_else(|| labels.module(&r.module), |m| labels.method(&r.module, m))
    );
    row["chain_parts"] = json!(bsla_core::label::prose_parts(&crate::reference_chain_text(
        &r.chain,
        &report.head_metrics,
        labels
    )));
    for item in row["envy"].as_array_mut().into_iter().flatten() {
        if let Some(method) = item["method"].as_str() {
            item["label"] = json!(labels.method(&r.module, method));
        }
    }
    row
}
