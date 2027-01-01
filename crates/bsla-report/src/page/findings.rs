//! Visible finding fields without links back to the map itself.
use super::context::fields;
use bsla_core::{Finding, Report};
use serde_json::{Value, json};

/// Strip the map reference from shortened findings, retaining the remainder
/// or fallback ellipsis. Preserve unabridged messages.
fn without_map_reference(text: &str) -> String {
    text.replace(bsla_core::boundaries::MAP_REFERENCE, "")
}

pub(super) fn section(report: &Report) -> Value {
    json!(report.findings.iter().map(row).collect::<Vec<_>>())
}

fn row(f: &Finding) -> Value {
    let mut row = fields(
        json!(f),
        &[
            "rule", "level", "module", "title", "message", "advice", "cause", "sites",
        ],
    );
    // Leave the JSON report and comment unchanged.
    for key in ["title", "message", "advice"] {
        if let Some(Value::String(text)) = row.get_mut(key) {
            *text = without_map_reference(text);
        }
    }
    let message = without_map_reference(&f.message);
    let advice = f.advice.as_deref().map(without_map_reference);
    row["message_parts"] = json!(bsla_core::label::prose_parts(&message));
    row["advice_parts"] = json!(advice.as_deref().map(bsla_core::label::prose_parts));
    row
}
