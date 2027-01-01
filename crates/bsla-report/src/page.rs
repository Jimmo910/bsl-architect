//! Compact page model with visible fields and shared string and record tables.
//!
//! Each section builds its data independently. Combine them here
//! and let the JSON serializer order the keys alphabetically.
use bsla_core::{Report, ReportMode};
use serde_json::{Value, json};

mod components;
mod context;
mod diff;
mod findings;
mod graph;
mod history;
mod hooks;
mod labels;
mod metrics;
mod pack;
mod query;
mod rows;
mod snapshot;
#[cfg(test)]
mod tests;

pub(crate) use pack::pack;

use context::Context;

pub(crate) fn model(report: &Report) -> Value {
    let context = Context::new(report);
    let (head, head_metrics) = snapshot::head(&context);
    let (base, base_metrics) = snapshot::base(&context);
    let mut page = json!({"schema_version":report.schema_version,"tool":report.tool,"mode":report.mode,"run_mode":report.run_mode,
        "settings":report.settings,"head":head,"head_metrics":head_metrics,"base":base,"base_metrics":base_metrics,
        "labels":labels::dictionary(&context),
        "components":components::section(&context),
        "boundaries":components::boundaries(&context),"hooks":hooks::section(&context),"history":history::section(&context),
        "history_note":report.history_note,"checks":report.checks,
        "sdp_violations":report.head_metrics.sdp_violations,
        "diff":diff::section(&context),"query":query::section(&context),
        "findings":findings::section(report),"summary":report.summary});
    if report.mode == ReportMode::Query {
        drop_project_sections(&mut page);
    }
    labels::prune(&mut page);
    page
}

/// Query maps omit project and comparison sections.
fn drop_project_sections(page: &mut Value) {
    if let Some(fields) = page.as_object_mut() {
        for key in [
            "components",
            "boundaries",
            "hooks",
            "history",
            "history_note",
            "checks",
            "sdp_violations",
            "findings",
        ] {
            fields.remove(key);
        }
    }
    if let Some(labels) = page["labels"].as_object_mut() {
        labels.remove("components");
    }
}
