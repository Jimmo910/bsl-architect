//! Revision snapshot with modules, edges, external endpoints, provenance and totals.
use super::context::{Context, LIMIT, touches_scope};
use super::graph;
use super::hooks::hook_model;
use super::rows::{edge_row, method_label_parts};
use bsla_core::{
    Edge, EdgeKind, EdgeSource, GraphMetrics, Method, Module, ModuleKey, ProjectRole, Snapshot, Target,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Roles<'a> = BTreeMap<&'a ModuleKey, &'a ProjectRole>;
type BaseComplexity<'a> = BTreeMap<(&'a ModuleKey, u32), u32>;

/// One revision with metrics and any selected query sites.
struct View<'a> {
    context: &'a Context<'a>,
    snapshot: &'a Snapshot,
    stats: &'a GraphMetrics,
    query: Option<&'a [Edge]>,
    is_head: bool,
}

/// Head revision and metric graph.
pub(super) fn head(context: &Context) -> (Value, Value) {
    let report = context.report;
    View {
        context,
        snapshot: &report.head,
        stats: &report.head_metrics,
        query: context.query_sites,
        is_head: true,
    }
    .build()
}

/// Base revision, present only for comparisons.
pub(super) fn base(context: &Context) -> (Value, Value) {
    let report = context.report;
    if report.mode != bsla_core::ReportMode::Diff {
        return (Value::Null, Value::Null);
    }
    report.base.as_ref().zip(report.base_metrics.as_ref()).map_or(
        (Value::Null, Value::Null),
        |(snapshot, stats)| {
            View {
                context,
                snapshot,
                stats,
                query: None,
                is_head: false,
            }
            .build()
        },
    )
}

impl<'a> View<'a> {
    fn build(&self) -> (Value, Value) {
        let snapshot = self.snapshot;
        let graph = graph::section(self.context, self.stats, self.query.is_some());
        let edges = self.edge_rows();
        let endpoints = self.endpoints(&graph, &edges);
        // Store query sites once in query.sites and reuse them in the browser.
        let edges = if self.query.is_some() { vec![] } else { edges };
        (
            json!({"revision":snapshot.revision,"modules":self.modules(),"edges":edges,"endpoints":endpoints,
            "provenance":self.provenance(),"totals":self.totals(),"unclassified_receivers":snapshot.unclassified_receivers}),
            graph,
        )
    }

    /// Query module rows contain only name, label, path and role.
    fn modules(&self) -> Vec<Value> {
        let labels = &self.context.labels;
        let base_complexity = self.base_complexity();
        self.snapshot
            .modules
            .iter()
            .filter(|m| self.context.selected(&m.key.0))
            .map(|m| {
                if self.query.is_some() {
                    return json!({"key":m.key,"name":m.name,"label":labels.module(&m.key),"path":m.path,"role":m.role});
                }
                json!({"key": m.key, "name": m.name, "label": labels.module(&m.key), "project": m.project, "role": m.role,
                "kind": m.kind, "belonging": m.belonging, "path": m.path,
                "has_state":!m.module_vars.is_empty(),"common":m.common.as_ref().map(|c| json!({"server_call":c.server_call,"privileged":c.privileged})),
                "data_objects":m.data_objects.iter().map(|o| labels.object(&format!("{}:{o}",m.project))).collect::<Vec<_>>(),
                "methods": m.methods.iter().map(|method| self.method_row(m, method, &base_complexity)).collect::<Vec<_>>()})
            })
            .collect()
    }

    /// Base complexity of changed methods by head module and line.
    fn base_complexity(&self) -> BaseComplexity<'a> {
        let report = self.context.report;
        report
            .diff
            .iter()
            .flat_map(|d| &d.methods_changed)
            .filter_map(|change| {
                let method = report
                    .base
                    .as_ref()?
                    .modules
                    .iter()
                    .find(|m| m.key == change.base_module)?
                    .methods
                    .iter()
                    .find(|m| m.name_line == change.base_line)?;
                Some(((&change.module, change.line), method.complexity))
            })
            .collect()
    }

    fn method_row(&self, module: &Module, method: &Method, base_complexity: &BaseComplexity) -> Value {
        let labels = &self.context.labels;
        let mut row = json!({"name":method.name,"label":method_label_parts(labels,&module.key,&method.name),"export":method.export,
            "line_start":method.line_start,"line_end":method.line_end,"name_line":method.name_line,
            "regions":method.regions,"visibility":method.visibility,"context":method.context,
            "parameters":method.parameters,"complexity":method.complexity,"hook":hook_model(labels,&module.key,method)});
        if self.is_head
            && let Some(complexity) = base_complexity.get(&(&module.key, method.name_line))
        {
            row["base_complexity"] = json!(complexity);
        }
        row
    }

    /// Rows for edges in scope or selected by the query.
    fn edge_rows(&self) -> Vec<Value> {
        self.query
            .unwrap_or(&self.snapshot.edges)
            .iter()
            .filter(|e| touches_scope(self.context, e))
            .map(edge_row)
            .collect()
    }

    /// Only names and roles are needed for visible endpoints outside the scope.
    fn endpoints(&self, graph: &Value, edges: &[Value]) -> Vec<Value> {
        let labels = &self.context.labels;
        let mut referenced = BTreeSet::new();
        strings(graph, &mut referenced);
        for edge in edges {
            strings(edge, &mut referenced);
        }
        self.snapshot
            .modules
            .iter()
            .filter(|m| !self.context.selected(&m.key.0) && referenced.contains(m.key.0.as_str()))
            .map(|m| json!({"key":m.key,"name":m.name,"label":labels.module(&m.key),"role":m.role,"path":m.path}))
            .collect()
    }

    /// Edge sources and analyzer discrepancies with lists capped at `LIMIT`.
    fn provenance(&self) -> Value {
        let snapshot = self.snapshot;
        let sources = self.source_counts();
        let mut explained = BTreeMap::<String, usize>::new();
        let mut kinds = BTreeMap::<String, usize>::new();
        for d in &snapshot.discrepancies {
            *kinds
                .entry(json!(d.kind).as_str().unwrap_or_default().into())
                .or_default() += 1;
            if let Some(reason) = &d.explained {
                *explained.entry(reason.clone()).or_default() += 1;
            }
        }
        let unexplained: Vec<_> = snapshot
            .discrepancies
            .iter()
            .filter(|d| d.explained.is_none())
            .collect();
        let external: Vec<_> = snapshot
            .edges
            .iter()
            .filter(|e| matches!(e.to, Target::External { .. }))
            .collect();
        json!({"sources":sources,"explained":explained,"kinds":kinds,
            "discrepancies_total":unexplained.len(),"unresolved_total":snapshot.unresolved.len(),
            "unparsed_total":snapshot.unparsed.len(),"external_total":external.len(),
            "discrepancies":unexplained.into_iter().take(LIMIT).collect::<Vec<_>>(),
            "unresolved":snapshot.unresolved.iter().take(LIMIT).collect::<Vec<_>>(),
            "unparsed":snapshot.unparsed.iter().take(LIMIT).collect::<Vec<_>>(),
            "external":external.into_iter().take(LIMIT).map(edge_row).collect::<Vec<_>>()})
    }

    /// Count edges for all three sources including zero counts.
    fn source_counts(&self) -> BTreeMap<String, usize> {
        let mut sources =
            BTreeMap::<String, usize>::from([("lsp".into(), 0), ("own".into(), 0), ("both".into(), 0)]);
        for e in &self.snapshot.edges {
            let key = match e.source {
                EdgeSource::Lsp => "lsp",
                EdgeSource::Own => "own",
                EdgeSource::Both => "both",
            };
            *sources.entry(key.into()).or_default() += 1;
        }
        sources
    }

    fn totals(&self) -> Value {
        let snapshot = self.snapshot;
        let stats = self.stats;
        let roles: Roles = snapshot.modules.iter().map(|m| (&m.key, &m.role)).collect();
        json!({"modules":snapshot.modules.len(),"methods":snapshot.modules.iter().map(|m|m.methods.len()).sum::<usize>(),
            "edges":snapshot.edges.len(),"cycles":stats.cycles.len(),"lines":stats.modules.iter().map(|m|u64::from(m.lines)).sum::<u64>(),
            "topics":stats.modules.iter().map(|m|u64::from(m.topic_count)).sum::<u64>(),
            "caller_files":self.caller_files(&roles, false),"test_caller_files":self.caller_files(&roles, true),
            "working_sites":self.working_sites(&roles)})
    }

    /// Count files calling other modules in production or tests.
    fn caller_files(&self, roles: &Roles, test: bool) -> usize {
        self.snapshot
            .edges
            .iter()
            .filter(|e| {
                e.kind == EdgeKind::Call && matches!(&e.to, Target::Internal {module,..}
                if e.from_module.as_ref() != Some(module) && (test || roles.get(module) == Some(&&ProjectRole::Production))) &&
                e.from_module.as_ref().and_then(|key| roles.get(key)).is_some_and(|role|
                    (**role == ProjectRole::Test) == test)
            })
            .map(|e| &e.file)
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// Count call sites between distinct production modules.
    fn working_sites(&self, roles: &Roles) -> usize {
        self.snapshot
            .edges
            .iter()
            .filter(|e| {
                e.kind == EdgeKind::Call
                    && matches!(&e.to,Target::Internal{module,..}
            if e.from_module.as_ref()!=Some(module) && roles.get(module)==Some(&&ProjectRole::Production))
                    && e.from_module.as_ref().and_then(|key| roles.get(key))
                        == Some(&&ProjectRole::Production)
            })
            .count()
    }
}

/// Collect all strings recursively.
fn strings<'a>(value: &'a Value, found: &mut BTreeSet<&'a str>) {
    match value {
        Value::String(s) => {
            found.insert(s);
        }
        Value::Array(values) => {
            for value in values {
                strings(value, found);
            }
        }
        Value::Object(values) => {
            for value in values.values() {
                strings(value, found);
            }
        }
        _ => {}
    }
}
