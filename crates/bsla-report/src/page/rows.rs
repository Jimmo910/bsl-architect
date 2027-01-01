//! Rows shared across page sections.
use bsla_core::label::LabelContext;
use bsla_core::{Edge, ModuleKey, Target};
use serde_json::{Value, json};

/// Split a qualified method label into module prefix and method name.
pub(super) fn method_label_parts(labels: &LabelContext, key: &ModuleKey, method: &str) -> Value {
    let label = labels.method(key, method);
    let prefix = format!("{}.", labels.module(key));
    label
        .strip_prefix(&prefix)
        .map_or_else(|| json!([label]), |name| json!([prefix, name]))
}

/// Edge row with strings later replaced by shared table indices.
pub(super) fn edge_row(edge: &Edge) -> Value {
    let (external, module, method) = match &edge.to {
        Target::Internal { module, method } => (false, &module.0, method),
        Target::External { module, method } => (true, module, method),
    };
    // Strings become shared table indices. Enum codes stay unchanged.
    // Zero marks an absent optional string. String indices are negative.
    json!([
        edge.from_module
            .as_ref()
            .map_or_else(|| json!(0), |key| json!(key)),
        edge.from_method
            .as_ref()
            .map_or_else(|| json!(0), |name| json!(name)),
        edge.from_object
            .as_ref()
            .map_or_else(|| json!(0), |name| json!(name)),
        u8::from(external),
        module,
        method,
        edge.file,
        edge.line,
        edge.kind,
        edge.source
    ])
}

/// List of edge rows.
pub(super) fn edge_rows(edges: &[Edge]) -> Vec<Value> {
    edges.iter().map(edge_row).collect()
}
