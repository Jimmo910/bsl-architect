//! Component and boundary sections with object labels and placement and split hints.
use super::context::{Context, fields};
use bsla_core::label::LabelContext;
use bsla_core::{ComponentKey, ModuleKey, PlacementHintKind};
use serde_json::{Value, json};

/// Visible component section fields.
const FIELDS: [&str; 9] = [
    "coverage",
    "components",
    "edges",
    "mutual",
    "cycles",
    "contract_violations",
    "containers",
    "unplaced",
    "suggestions",
];

/// Visible component row fields.
const COMPONENT_FIELDS: [&str; 12] = [
    "key",
    "objects",
    "modules",
    "lines",
    "ce",
    "ca",
    "instability",
    "groups",
    "mixed",
    "share",
    "dump",
    "group_users",
];

/// Use shared labels for objects and proposed or existing targets.
/// Resolve `group_users` through the component dictionary.
/// Keep `hint.basis` in the snake_case format used by the report.
pub(super) fn section(context: &Context) -> Value {
    let labels = &context.labels;
    let components = &context.report.head_metrics.components;
    let mut section = fields(json!(components), &FIELDS);
    section["components"] = component_rows(context);
    label_group_objects(&mut section, labels);
    label_container_objects(&mut section, labels);
    label_unplaced(&mut section, context);
    label_suggestions(&mut section, context);
    section
}

fn component_rows(context: &Context) -> Value {
    let report = context.report;
    json!(
        report
            .head_metrics
            .components
            .components
            .iter()
            .map(|c| {
                let mut row = fields(json!(c), &COMPONENT_FIELDS);
                // Use the same check for distinct users as the subsystem cohesion rule
                // and the summary of parts that can be separated.
                row["separate_users"] =
                    json!(c.separate_users(report.settings.effective.components.min_group));
                row
            })
            .collect::<Vec<_>>()
    )
}

/// Label objects in component parts.
fn label_group_objects(section: &mut Value, labels: &LabelContext) {
    for row in section["components"].as_array_mut().into_iter().flatten() {
        for group in row["groups"].as_array_mut().into_iter().flatten() {
            label_objects(group, labels);
        }
    }
}

/// Label objects directly assigned to containers.
fn label_container_objects(section: &mut Value, labels: &LabelContext) {
    for row in section["containers"].as_array_mut().into_iter().flatten() {
        label_objects(&mut row["direct_objects"], labels);
    }
}

/// Replace object keys with labels.
fn label_objects(objects: &mut Value, labels: &LabelContext) {
    for object in objects.as_array_mut().into_iter().flatten() {
        if let Some(key) = object.as_str() {
            *object = json!(labels.object(key));
        }
    }
}

/// Unplaced object labels, containers and hint targets.
fn label_unplaced(section: &mut Value, context: &Context) {
    let labels = &context.labels;
    let components = &context.report.head_metrics.components;
    let rows = section["unplaced"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .zip(&components.unplaced);
    for (row, object) in rows {
        row["object"] = json!(labels.object(&object.object));
        row["containers"] = json!(
            components
                .containers
                .iter()
                .filter(|c| c.direct_objects.contains(&object.object))
                .map(|c| labels.component(&c.key))
                .collect::<Vec<_>>()
        );
        if let Some(hint) = &object.hint {
            let key = match hint.kind {
                PlacementHintKind::Existing => ComponentKey(hint.target.clone()),
                PlacementHintKind::Suggested => ComponentKey::new(
                    object.object.split_once(':').map_or("", |(project, _)| project),
                    &hint.target,
                ),
            };
            row["hint"]["target"] = json!(labels.component(&key));
        }
    }
}

/// Split hints with component and object labels.
fn label_suggestions(section: &mut Value, context: &Context) {
    let labels = &context.labels;
    let rows = section["suggestions"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .zip(&context.report.head_metrics.components.suggestions);
    for (row, suggestion) in rows {
        row["name"] = json!(labels.component(&suggestion.component_key()));
        row["objects"] = json!(
            suggestion
                .objects
                .iter()
                .map(|o| labels.object(o))
                .collect::<Vec<_>>()
        );
    }
}

/// Boundary violations with target method labels.
pub(super) fn boundaries(context: &Context) -> Value {
    let labels = &context.labels;
    let mut boundaries = json!(context.report.head_metrics.boundaries);
    for field in [
        "private_calls",
        "overridable_calls",
        "overridable_dependencies",
        "overridable_shape",
        "exports_outside_api",
    ] {
        let module_field = if field.ends_with("calls") || field.ends_with("dependencies") {
            "to"
        } else {
            "module"
        };
        for row in boundaries[field].as_array_mut().into_iter().flatten() {
            let key = row[module_field].as_str();
            if let Some((key, method)) = key.zip(row["method"].as_str()) {
                row["method_label"] = json!(labels.method(&ModuleKey(key.into()), method));
            }
        }
    }
    boundaries
}
