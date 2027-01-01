//! Visible module metrics, method labels and topic assignments.
use super::context::{Context, fields};
use bsla_core::label::LabelContext;
use bsla_core::{ModuleKey, ModuleMetrics, Report, Topic, TopicSource};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Module metric fields used on the page.
const FIELDS: [&str; 27] = [
    "module",
    "ce",
    "ca_files",
    "ca_sites",
    "ca_test_files",
    "ca_test_sites",
    "instability",
    "lcom4",
    "lcom4_groups",
    "topic_source",
    "topics",
    "topic_count",
    "region_topics",
    "lines",
    "methods",
    "exports",
    "callers",
    "callees",
    "externals",
    "unused_exports",
    "caller_groups",
    "god",
    "envy",
    "depth",
    "depth_next",
    "server_calls",
    "pass_through",
];

pub(super) fn module(context: &Context, value: &ModuleMetrics) -> Value {
    let labels = &context.labels;
    let mut result = fields(json!(value), &FIELDS);
    label_methods(&mut result, labels, &value.module);
    result["caller_groups"] = caller_groups(labels, value);
    label_used_methods(&mut result, labels, &value.module);
    label_split_topics(&mut result, context, value);
    result
}

/// Method labels for feature envy and server calls.
fn label_methods(result: &mut Value, labels: &LabelContext, module: &ModuleKey) {
    for field in ["envy", "server_calls"] {
        for row in result[field].as_array_mut().into_iter().flatten() {
            if let Some(method) = row["method"].as_str() {
                row["label"] = json!(labels.method(module, method));
            }
        }
    }
}

fn caller_groups(labels: &LabelContext, value: &ModuleMetrics) -> Value {
    json!(
        value
            .caller_groups
            .iter()
            .map(|g| json!({"methods":g.methods,"method_labels":g.methods.iter().map(|m| labels.method(&value.module,m)).collect::<Vec<_>>(),"callers":g.callers}))
            .collect::<Vec<_>>()
    )
}

/// Labels of exports used by each caller.
fn label_used_methods(result: &mut Value, labels: &LabelContext, module: &ModuleKey) {
    for row in result["callers"].as_array_mut().into_iter().flatten() {
        for method in row["methods_used"].as_array_mut().into_iter().flatten() {
            if let Some(name) = method.as_str() {
                *method = json!(labels.method(module, name));
            }
        }
    }
}

/// Use destination module labels for topics derived from a split.
fn label_split_topics(result: &mut Value, context: &Context, value: &ModuleMetrics) {
    let topics = value
        .topics
        .iter()
        .zip(result["topics"].as_array_mut().into_iter().flatten());
    for (topic, row) in topics {
        if topic.source != TopicSource::Split {
            continue;
        }
        let destinations = split_destinations(context.report, value, topic);
        row["label"] = json!(
            destinations
                .iter()
                .map(|key| context.labels.module(key))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
}

/// Find destinations from moved methods, falling back to module splits.
fn split_destinations<'a>(
    report: &'a Report,
    value: &ModuleMetrics,
    topic: &Topic,
) -> BTreeSet<&'a ModuleKey> {
    let moved: BTreeSet<_> = report
        .diff
        .iter()
        .flat_map(|d| &d.methods_moved)
        .filter(|m| {
            m.from == value.module
                && topic
                    .methods
                    .iter()
                    .any(|name| bsla_core::name::eq(name, &m.method))
        })
        .map(|m| &m.to)
        .collect();
    let candidates: BTreeSet<_> = if moved.is_empty() {
        report
            .diff
            .iter()
            .flat_map(|d| &d.modules_split)
            .filter(|s| s.from == value.module || s.into.contains(&value.module))
            .flat_map(|s| std::iter::once(&s.from).chain(&s.into))
            .collect()
    } else {
        moved
    };
    candidates
        .into_iter()
        .filter(|key| {
            report
                .head
                .modules
                .iter()
                .chain(report.base.iter().flat_map(|s| &s.modules))
                .any(|m| {
                    &m.key == *key && (bsla_core::name::eq(&m.name, &topic.name) || m.key.0 == topic.name)
                })
        })
        .collect()
}
