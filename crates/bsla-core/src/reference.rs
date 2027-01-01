//! Reference metrics for methods and query roots.
use crate::{CallForm, Edge, EdgeKind, Method, MethodContext, Module, ModuleKey, ModuleKind, Target, name};
use serde::{Deserialize, Serialize};

/// Candidate for moving a method closer to its data.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Envy {
    pub method: String,
    /// Declaration name line distinguishing branches with the same name.
    pub line: u32,
    pub target: ModuleKey,
    pub sites: u32,
    pub internal_sites: u32,
}

/// Direct server round trips from a client method.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ServerCalls {
    pub method: String,
    /// Location of a specific declaration, as in MethodRef.line.
    pub line: u32,
    pub sites: u32,
    pub in_loop: u32,
}

/// Root metrics independent of QueryNode traversal depth.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, PartialOrd)]
pub struct QueryReference {
    pub module: ModuleKey,
    #[serde(deserialize_with = "required_option")]
    pub method: Option<String>,
    pub depth: u32,
    pub chain: Vec<ModuleKey>,
    pub callers: u32,
    #[serde(deserialize_with = "required_option")]
    pub wide_commit_share: Option<f64>,
    pub envy: Vec<Envy>,
}

/// Index declarations by name and position for sequential site processing.
pub struct CallerIndex<'a> {
    methods: std::collections::BTreeMap<String, Vec<&'a Method>>,
}

impl<'a> CallerIndex<'a> {
    pub fn new(module: &'a Module) -> Self {
        let mut methods: std::collections::BTreeMap<_, Vec<_>> = std::collections::BTreeMap::new();
        for method in &module.methods {
            methods.entry(name::fold(&method.name)).or_default().push(method);
        }
        for declarations in methods.values_mut() {
            declarations.sort_by_key(|method| (method.name_line, method.name_col));
        }
        Self { methods }
    }

    /// Use the caller name and site column for declarations on the same line.
    pub fn method(&self, edge: &Edge) -> Option<&'a Method> {
        let from = edge.from_method.as_ref()?;
        let declarations = self.methods.get(&name::fold(from))?;
        let index = declarations
            .partition_point(|method| (method.name_line, method.name_col) <= (edge.line, edge.col));
        let method = *declarations.get(index.checked_sub(1)?)?;
        (method.line_start..=method.line_end)
            .contains(&edge.line)
            .then_some(method)
    }
}

/// Shared site classification for metrics and Finding.sites. Alternative branches are incompatible.
pub fn is_server_call(caller: &Module, method: &Method, edge: &Edge, target: Option<&Module>) -> bool {
    if edge.kind != EdgeKind::Call || effective_context(caller, method) != MethodContext::Client {
        return false;
    }
    match &edge.to {
        Target::Internal {
            module,
            method: called,
        } if module == &caller.key => {
            let mut available = caller
                .methods
                .iter()
                .filter(|candidate| {
                    name::eq(&candidate.name, called)
                        && candidate.compilation_branches.iter().all(|(group, branch)| {
                            method
                                .compilation_branches
                                .get(group)
                                .is_none_or(|current| current == branch)
                        })
                })
                .peekable();
            available.peek().is_some()
                && available.all(|candidate| {
                    matches!(
                        effective_context(caller, candidate),
                        MethodContext::Server | MethodContext::ServerNoContext
                    )
                })
        }
        Target::Internal { .. } => target.is_some_and(|target| {
            target.kind == ModuleKind::CommonModule
                && target.common.as_ref().is_some_and(|common| common.server_call)
        }),
        Target::External { module, .. } => {
            let folded = name::fold(module);
            edge.form == CallForm::CommonModule
                && (folded.ends_with("вызовсервера") || folded.ends_with("servercall"))
        }
    }
}

/// Preserve explicit context. Only forms default to server execution.
pub fn effective_context(module: &Module, method: &Method) -> MethodContext {
    if module.kind == ModuleKind::FormModule && method.context == MethodContext::Unspecified {
        MethodContext::Server
    } else {
        method.context.clone()
    }
}

/// Require the nullable field to be present even when null.
pub(crate) fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GraphMetrics, ModuleMetrics, QueryResult};
    #[test]
    fn normalization_orders_reference_data_but_preserves_chain_direction() {
        let key = |n: &str| ModuleKey::new("П", &format!("CommonModule.{n}"), None);
        let mut query = QueryResult {
            reference: ["Я", "А"]
                .map(|n| QueryReference {
                    module: key(n),
                    chain: vec![key("Я"), key("А")],
                    envy: ["Я", "А"]
                        .map(|n| Envy {
                            method: n.into(),
                            line: 1,
                            ..Default::default()
                        })
                        .into(),
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        };
        query.normalize();
        assert_eq!(
            query
                .reference
                .iter()
                .map(|r| r.module.clone())
                .collect::<Vec<_>>(),
            vec![key("А"), key("Я")]
        );
        assert_eq!(query.reference[0].chain, vec![key("Я"), key("А")]);
        assert_eq!(
            query.reference[0]
                .envy
                .iter()
                .map(|e| e.method.as_str())
                .collect::<Vec<_>>(),
            vec!["А", "Я"]
        );
        let values: Vec<_> = [2, 1]
            .map(|n| ModuleMetrics {
                module: key("А"),
                depth: n,
                pass_through: n,
                server_calls: ["Я", "А"]
                    .map(|n| ServerCalls {
                        method: n.into(),
                        line: 1,
                        ..Default::default()
                    })
                    .into(),
                ..Default::default()
            })
            .into();
        let mut graph = GraphMetrics {
            modules: values.clone(),
            ..Default::default()
        };
        let mut reverse = GraphMetrics {
            modules: values.into_iter().rev().collect(),
            ..Default::default()
        };
        graph.normalize();
        reverse.normalize();
        assert_eq!(graph, reverse);
        assert_eq!(
            graph.modules.iter().map(|m| m.depth).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(
            graph.modules[0]
                .server_calls
                .iter()
                .map(|s| s.method.as_str())
                .collect::<Vec<_>>(),
            vec!["А", "Я"]
        );
    }
}
