//! Page labels for modules, external targets, components and data objects.
use super::context::{Context, LIMIT};
use bsla_core::{Edge, ReportMode, Snapshot, Target};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Labels for all sections before pruning.
pub(super) fn dictionary(context: &Context) -> Value {
    json!({"modules":module_labels(context),"external":external_labels(context),
        "components":component_labels(context),"objects":object_labels(context)})
}

fn module_labels(context: &Context) -> Value {
    let report = context.report;
    let labels: BTreeMap<_, _> = report
        .head
        .modules
        .iter()
        .chain(report.base.iter().flat_map(|s| &s.modules))
        .map(|m| (&m.key, context.labels.module(&m.key)))
        .collect();
    json!(labels)
}

fn external_labels(context: &Context) -> Value {
    let report = context.report;
    let labels: BTreeMap<_, _> = report
        .head
        .edges
        .iter()
        .chain(report.base.iter().flat_map(|s| &s.edges))
        .filter_map(|e| match &e.to {
            Target::External { module, .. } => Some((module, context.labels.external_module(module))),
            Target::Internal { .. } => None,
        })
        .collect();
    json!(labels)
}

/// Label data objects at visible edge sources by file and object.
fn object_labels(context: &Context) -> Value {
    let report = context.report;
    let snapshots =
        std::iter::once(&report.head).chain(report.base.iter().filter(|_| report.mode == ReportMode::Diff));
    let labels: BTreeMap<_, _> = snapshots
        .flat_map(|snapshot| {
            snapshot.edges.iter().filter_map(move |edge| {
                let object = edge.from_object.as_ref()?;
                if !displayed(context, snapshot, edge) {
                    return None;
                }
                Some((
                    format!("{}#{object}", edge.file),
                    context
                        .labels
                        .object(&format!("{}:{object}", project_of(snapshot, edge))),
                ))
            })
        })
        .collect();
    json!(labels)
}

/// Include selected edges in scope and external calls shown on the page.
fn displayed(context: &Context, snapshot: &Snapshot, edge: &Edge) -> bool {
    context.query_sites.is_none_or(|sites| sites.contains(edge))
        && context.scope.as_ref().is_none_or(|keys| {
            edge.from_module.as_ref().is_some_and(|m| keys.contains(&m.0))
                || matches!(&edge.to, Target::Internal {module,..} if keys.contains(&module.0))
        })
        || snapshot
            .edges
            .iter()
            .filter(|e| matches!(e.to, Target::External { .. }))
            .take(LIMIT)
            .any(|e| e == edge)
}

/// Choose the longest project name prefix of the file path.
fn project_of<'a>(snapshot: &'a Snapshot, edge: &Edge) -> &'a str {
    snapshot
        .projects
        .iter()
        .filter(|p| edge.file.starts_with(&format!("{}/", p.name)))
        .max_by_key(|p| p.name.len())
        .map_or("", |p| p.name.as_str())
}

fn component_labels(context: &Context) -> Value {
    let report = context.report;
    let labels = &context.labels;
    let components = &report.head_metrics.components;
    let labels: BTreeMap<_, _> = components
        .components
        .iter()
        .chain(report.base_metrics.iter().flat_map(|m| &m.components.components))
        .map(|c| (&c.key, labels.component(&c.key)))
        .chain(
            components
                .containers
                .iter()
                .map(|c| (&c.key, labels.component(&c.key))),
        )
        .chain(
            components
                .suggestions
                .iter()
                .flat_map(|s| &s.current)
                .map(|k| (k, labels.component(k))),
        )
        .chain(
            report
                .history
                .iter()
                .flat_map(|h| &h.component_pairs)
                .flat_map(|p| [&p.a, &p.b])
                .map(|k| (k, labels.component(k))),
        )
        // A part user may be absent from other label sources.
        .chain(
            components
                .components
                .iter()
                .flat_map(|c| c.group_users.iter().flatten())
                .map(|u| (&u.component, labels.component(&u.component))),
        )
        .collect();
    json!(labels)
}

/// Snapshot rows already include visible module labels.
/// Keep only other labels referenced by full lists.
pub(super) fn prune(page: &mut Value) {
    let Some(mut labels) = page.as_object_mut().and_then(|p| p.remove("labels")) else {
        return;
    };
    retain_referenced(&mut labels, page);
    page["labels"] = labels;
}

fn retain_referenced(labels: &mut Value, page: &Value) {
    let mut needed = BTreeSet::new();
    referenced(page, &mut needed);
    let mut present = BTreeSet::new();
    for side in ["head", "base"] {
        for field in ["modules", "endpoints"] {
            for row in page[side][field].as_array().into_iter().flatten() {
                if let Some(key) = row["key"].as_str() {
                    present.insert(key);
                }
            }
        }
    }
    if let Some(modules) = labels["modules"].as_object_mut() {
        modules.retain(|key, _| needed.contains(key.as_str()) && !present.contains(key.as_str()));
    }
    if let Some(external) = labels["external"].as_object_mut() {
        external.retain(|key, _| needed.contains(key.as_str()));
    }
}

/// Collect strings and object keys recursively.
fn referenced<'a>(value: &'a Value, result: &mut BTreeSet<&'a str>) {
    match value {
        Value::String(s) => {
            result.insert(s);
        }
        Value::Array(rows) => {
            for row in rows {
                referenced(row, result);
            }
        }
        Value::Object(rows) => {
            for (key, row) in rows {
                result.insert(key);
                referenced(row, result);
            }
        }
        _ => {}
    }
}
