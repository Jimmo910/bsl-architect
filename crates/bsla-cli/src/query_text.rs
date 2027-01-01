//! Render a query as a tree with call sites.
use bsla_core::{Direction, Edge, ModuleKey, QueryResult, Target, name};
use std::collections::BTreeMap;

type Node = (ModuleKey, Option<String>);

/// Use the same root labels as the findings and architecture map.
pub fn render_reference(
    query: &QueryResult,
    metrics: &bsla_core::GraphMetrics,
    labels: &bsla_core::label::LabelContext,
) -> String {
    let mut text = String::new();
    for root in &query.reference {
        let label = root
            .method
            .as_ref()
            .map_or_else(|| labels.module(&root.module), |m| labels.method(&root.module, m));
        let chain = bsla_report::reference_chain_text(&root.chain, metrics, labels);
        let history = root
            .wide_commit_share
            .map_or_else(|| "unavailable".into(), bsla_core::boundaries::percent);
        text.push_str(&format!("Reference for {label}:\n  Depth (hops): {}. Chain: {chain}.\n  Shotgun surgery (calling modules): {}.\n  Share of wide commits: {history}.\n", root.depth, root.callers));
        if root.envy.is_empty() {
            text.push_str("  No feature envy candidates.\n");
        }
        for envy in &root.envy {
            text.push_str(&format!(
                "  Feature envy in {} (line {}). Call sites targeting {}: {}. Internal call sites: {}.\n",
                labels.method(&root.module, &envy.method),
                envy.line,
                labels.module(&envy.target),
                envy.sites,
                envy.internal_sites
            ));
        }
    }
    text
}

fn title(node: &Node, labels: &bsla_core::label::LabelContext) -> String {
    node.1
        .as_ref()
        .map_or_else(|| labels.module(&node.0), |method| labels.method(&node.0, method))
}

pub fn render(query: &QueryResult, labels: &bsla_core::label::LabelContext) -> String {
    let mut text = String::new();
    for (callers, heading) in [(true, "Callers"), (false, "Callees")] {
        if (callers && query.direction == Direction::Callees)
            || (!callers && query.direction == Direction::Callers)
        {
            continue;
        }
        text.push_str(&format!("{heading}:\n"));
        let mut adjacency: BTreeMap<ModuleKey, Vec<&Edge>> = BTreeMap::new();
        for site in &query.sites {
            let module = if callers {
                match &site.to {
                    Target::Internal { module, .. } => Some(module),
                    _ => None,
                }
            } else {
                site.from_module.as_ref()
            };
            if let Some(module) = module {
                adjacency.entry(module.clone()).or_default().push(site);
            }
        }
        for root in &query.roots {
            let node = (root.module.clone(), root.method.clone());
            text.push_str(&format!("{}\n", title(&node, labels)));
            walk(&node, callers, query.depth, &adjacency, &mut text, labels);
        }
    }
    text
}

fn walk(
    root: &Node,
    callers: bool,
    remaining: u32,
    adjacency: &BTreeMap<ModuleKey, Vec<&Edge>>,
    text: &mut String,
    labels: &bsla_core::label::LabelContext,
) {
    enum Step<'a> {
        Expand(Node, bool, u32, usize),
        Site(&'a Edge, String, usize),
    }
    let mut stack = vec![Step::Expand(root.clone(), root.1.is_none(), remaining, 1)];
    let mut expanded = BTreeMap::new();
    while let Some(step) = stack.pop() {
        let (node, whole_module, remaining, depth) = match step {
            Step::Site(site, display, depth) => {
                text.push_str(&format!(
                    "{}{display} - {}:{}\n",
                    "  ".repeat(depth),
                    site.file,
                    site.line
                ));
                continue;
            }
            Step::Expand(node, whole_module, remaining, depth) => (node, whole_module, remaining, depth),
        };
        // None denotes the whole module at the root and only the body at a reached node.
        if remaining == 0 || (callers && node.1.is_none() && !whole_module) {
            continue;
        }
        let identity = (node.0.clone(), node.1.as_deref().map(name::fold), whole_module);
        if expanded
            .get(&identity)
            .is_some_and(|previous| *previous >= remaining)
        {
            continue;
        }
        expanded.insert(identity, remaining);
        for site in adjacency.get(&node.0).into_iter().flatten().rev() {
            let (next, current_method, display) = if callers {
                let Target::Internal { method, .. } = &site.to else {
                    continue;
                };
                let next = site
                    .from_module
                    .as_ref()
                    .map(|m| (m.clone(), site.from_method.clone()));
                let display = next.as_ref().map_or_else(
                    || site.from_object.clone().unwrap_or_default(),
                    |n| title(n, labels),
                );
                (next, Some(method.as_str()), display)
            } else {
                let next = match &site.to {
                    Target::Internal { module, method } => Some((module.clone(), Some(method.clone()))),
                    _ => None,
                };
                let display = match &site.to {
                    Target::Internal { .. } => next.as_ref().map(|n| title(n, labels)).unwrap_or_default(),
                    Target::External { module, method } => {
                        format!("{}.{method}", labels.external_module(module))
                    }
                };
                (next, site.from_method.as_deref(), display)
            };
            if !whole_module
                && match (&node.1, current_method) {
                    (Some(wanted), Some(current)) => !name::eq(wanted, current),
                    (None, None) => false,
                    _ => true,
                }
            {
                continue;
            }
            if let Some(next) = next {
                stack.push(Step::Expand(next, false, remaining - 1, depth + 1));
            }
            stack.push(Step::Site(site, display, depth));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn render(query: &QueryResult) -> String {
        super::render(
            query,
            &bsla_core::label::LabelContext::new(&bsla_core::Snapshot::default(), None),
        )
    }
    use bsla_core::*;
    use std::collections::BTreeSet;
    #[test]
    fn conditional_query_prints_one_root_and_each_branch_site_once() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/conditional-methods/head");
        let settings = Settings::default();
        let model = bsla_model::load(&root, &settings);
        let mut own = bsla_bsl::extract(&root, &model, &settings);
        let module = own.modules.iter_mut().find(|m| m.name == "Расчёты").unwrap();
        module.methods[1].name = "ИТОГ".into();
        for edge in &mut own.edges {
            if edge.from_module.as_ref() == Some(&module.key) && edge.line == 7 {
                edge.from_method = Some("ИТОГ".into());
            }
        }
        let snapshot = bsla_graph::merge(
            own,
            &LspIndex {
                server_version: "test".into(),
                references: BTreeMap::new(),
                symbols: BTreeMap::new(),
            },
            model.projects,
            Revision::default(),
            &BTreeSet::new(),
        );
        let query = bsla_graph::query(&snapshot, &["Расчёты.Итог".into()], Direction::Callees, 1);
        assert_eq!(
            query.roots,
            vec![QueryNode {
                module: ModuleKey("Рабочий:CommonModule.Расчёты".into()),
                method: Some("Итог".into()),
                depth: 0,
            }]
        );
        assert_eq!(
            render(&query),
            concat!(
                "Callees:\nРасчёты.Итог\n",
                "  Сервис.Сервер - Рабочий/src/CommonModules/Расчёты/Module.bsl:3\n",
                "  Сервис.Клиент - Рабочий/src/CommonModules/Расчёты/Module.bsl:7\n",
            )
        );
    }

    #[test]
    fn query_tree_shows_calls_from_method_and_module_body_and_respects_depth() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/common-module-call/head");
        let settings = Settings::default();
        let model = bsla_model::load(&root, &settings);
        let own = bsla_bsl::extract(&root, &model, &settings);
        let snapshot = bsla_graph::merge(
            own,
            &LspIndex {
                server_version: "test".into(),
                references: BTreeMap::new(),
                symbols: BTreeMap::new(),
            },
            model.projects,
            Revision {
                sha: None,
                dirty: false,
                label: "test".into(),
            },
            &BTreeSet::new(),
        );
        let query = bsla_graph::query(&snapshot, &["Сервис".into()], Direction::Callers, 1);
        assert_eq!(
            render(&query),
            "Callers:\nСервис\n  Вызовы.Запуск - Рабочий/src/CommonModules/Вызовы/Module.bsl:2\n  Вызовы - Рабочий/src/CommonModules/Вызовы/Module.bsl:7\n"
        );
        let query = bsla_graph::query(&snapshot, &["Сервис".into()], Direction::Callers, 0);
        assert_eq!(render(&query), "Callers:\nСервис\n");
        let query = bsla_graph::query(&snapshot, &["Вызовы.Запуск".into()], Direction::Callees, 1);
        assert_eq!(
            render(&query),
            "Callees:\nВызовы.Запуск\n  Сервис.Обработать - Рабочий/src/CommonModules/Вызовы/Module.bsl:2\n"
        );
    }
}

#[cfg(test)]
mod traversal_tests {
    use super::*;
    fn render(query: &QueryResult) -> String {
        super::render(
            query,
            &bsla_core::label::LabelContext::new(&bsla_core::Snapshot::default(), None),
        )
    }
    use bsla_core::*;

    fn site(from: &str, method: Option<&str>, to: &str, target: &str, line: u32) -> Edge {
        Edge {
            kind: EdgeKind::Call,
            form: CallForm::CommonModule,
            source: EdgeSource::Both,
            from_module: Some(ModuleKey(from.into())),
            from_method: method.map(str::to_owned),
            from_object: None,
            to: Target::Internal {
                module: ModuleKey(to.into()),
                method: target.into(),
            },
            file: format!("{from}.bsl"),
            line,
            col: 0,
            method_line: line,
            method_col: 0,
            method_end_col: 1,
        }
    }
    fn query(
        roots: &[(&str, Option<&str>)],
        sites: Vec<Edge>,
        direction: Direction,
        depth: u32,
    ) -> QueryResult {
        QueryResult {
            reference: vec![],
            masks: vec![],
            direction,
            depth,
            roots: roots
                .iter()
                .map(|(m, method)| QueryNode {
                    module: ModuleKey((*m).into()),
                    method: method.map(str::to_owned),
                    depth: 0,
                })
                .collect(),
            nodes: vec![],
            sites,
        }
    }

    #[test]
    fn doubled_chain_expands_each_continuation_once() {
        for length in [8, 30] {
            let sites = (0..length)
                .flat_map(|i| {
                    [
                        site(
                            &format!("М{i}"),
                            Some("Метод"),
                            &format!("М{}", i + 1),
                            "Метод",
                            1,
                        ),
                        site(
                            &format!("М{i}"),
                            Some("Метод"),
                            &format!("М{}", i + 1),
                            "Метод",
                            2,
                        ),
                    ]
                })
                .collect();
            let text = render(&query(
                &[("М0", Some("Метод"))],
                sites,
                Direction::Callees,
                length,
            ));
            assert_eq!(text.lines().count(), 2 + 2 * length as usize);
            for i in 0..length {
                assert_eq!(text.matches(&format!("М{i}.bsl:1\n")).count(), 1);
                assert_eq!(text.matches(&format!("М{i}.bsl:2\n")).count(), 1);
            }
        }
    }

    #[test]
    fn reached_body_has_no_incoming_method_callers_even_with_multiple_roots() {
        let result = query(
            &[("Б", Some("М")), ("А", Some("Другой"))],
            vec![
                site("А", None, "Б", "М", 1),
                site("В", Some("М"), "А", "Другой", 2),
            ],
            Direction::Callers,
            2,
        );
        assert_eq!(
            render(&result),
            "Callers:\nБ.М\n  А - А.bsl:1\nА.Другой\n  В.М - В.bsl:2\n"
        );
    }

    #[test]
    fn a_shorter_path_reopens_a_node_with_more_remaining_depth() {
        let result = query(
            &[("А", Some("М"))],
            vec![
                site("А", Some("М"), "Б", "М", 1),
                site("А", Some("М"), "Г", "М", 2),
                site("Б", Some("М"), "Г", "М", 3),
                site("Г", Some("М"), "Д", "М", 4),
                site("Д", Some("М"), "Е", "М", 5),
                site("Е", Some("М"), "А", "М", 6),
            ],
            Direction::Callees,
            3,
        );
        let text = render(&result);
        assert_eq!(text.matches("Д.bsl:5").count(), 1);
        assert_eq!(text.matches("Е.bsl:6").count(), 0);
        assert_eq!(text.lines().count(), 8);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod reference_tests {
    use super::*;
    use bsla_core::*;
    #[test]
    fn query_cycle_is_one_element_containing_the_requested_module() {
        let key = |name: &str| ModuleKey::new("П", &format!("CommonModule.{name}"), None);
        let snapshot = Snapshot {
            modules: ["А", "Б", "В"]
                .map(|name| Module {
                    key: key(name),
                    name: name.into(),
                    project: "П".into(),
                    kind: ModuleKind::CommonModule,
                    ..Default::default()
                })
                .into(),
            edges: [("А", "Б"), ("Б", "А"), ("Б", "В")]
                .map(|(from, to)| Edge {
                    kind: EdgeKind::Call,
                    form: CallForm::CommonModule,
                    source: EdgeSource::Own,
                    from_module: Some(key(from)),
                    from_method: None,
                    from_object: None,
                    to: Target::Internal {
                        module: key(to),
                        method: "М".into(),
                    },
                    file: format!("{from}.bsl"),
                    line: 1,
                    col: 0,
                    method_line: 1,
                    method_col: 0,
                    method_end_col: 1,
                })
                .into(),
            ..Default::default()
        };
        let metrics = bsla_graph::metrics(&snapshot, &Settings::default(), &Default::default());
        let labels = label::LabelContext::new(&snapshot, None);
        let query =
            bsla_graph::query_with_reference(&snapshot, &["Б".into()], Direction::Both, 0, &metrics, None);
        // Keys represent collapsed nodes. The first cycle includes Б even though А represents it.
        assert_eq!(query.reference[0].chain, vec![key("А"), key("В")]);
        assert_eq!(query.reference[0].module, key("Б"));
        assert!(
            render_reference(&query, &metrics, &labels)
                .contains("Depth (hops): 1. Chain: cycle: `А`, `Б` → `В`.")
        );
    }
    #[test]
    fn reference_text_and_json_show_chain_shotgun_history_and_envy() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reference-metrics/head");
        let settings = Settings::default();
        let model = bsla_model::load(&root, &settings);
        let own = bsla_bsl::extract(&root, &model, &settings);
        assert_eq!(own.unparsed, vec![]);
        let snapshot = Snapshot {
            modules: own.modules,
            edges: own.edges,
            ..Default::default()
        };
        let metrics = bsla_graph::metrics(&snapshot, &settings, &Default::default());
        let key = ModuleKey::new("Рабочий", "CommonModule.Обработчики", None);
        let history = HistoryInfo {
            modules: vec![ModuleHistory {
                module: key.clone(),
                wide_commit_share: 0.25,
                ..Default::default()
            }],
            ..Default::default()
        };
        let labels = bsla_core::label::LabelContext::new(&snapshot, None);
        for available in [false, true] {
            let q = bsla_graph::query_with_reference(
                &snapshot,
                &["Обработчики.Обработать".into()],
                Direction::Both,
                0,
                &metrics,
                available.then_some(&history),
            );
            let text = render_reference(&q, &metrics, &labels);
            assert!(
                text.contains("Depth (hops): 2. Chain: `Обработчики` → `ПередачаВызовСервера` → `Данные`."),
                "{text}"
            );
            assert!(text.contains("Shotgun surgery (calling modules): 0."));
            assert!(text.contains(if available {
                "Share of wide commits: 25.0%."
            } else {
                "Share of wide commits: unavailable."
            }));
            assert!(text.contains(
                "Feature envy in Обработчики.Обработать (line 7). Call sites targeting ПередачаВызовСервера: 11. Internal call sites: 0."
            ));
            let json = serde_json::to_value(&q).unwrap();
            assert_eq!(json["roots"][0]["depth"], 0);
            assert_eq!(json["reference"][0]["depth"], 2);
            assert_eq!(
                json["reference"][0]["wide_commit_share"],
                if available {
                    serde_json::json!(0.25)
                } else {
                    serde_json::Value::Null
                }
            );
            assert_eq!(
                json["reference"][0]["chain"],
                serde_json::json!([
                    key.0,
                    "Рабочий:CommonModule.ПередачаВызовСервера",
                    "Рабочий:CommonModule.Данные"
                ])
            );
        }
    }
}

#[cfg(test)]
mod percentage_tests {
    use super::*;
    use bsla_core::*;

    #[test]
    fn query_percentage_uses_one_decimal_and_rounds_half_up() {
        let query = QueryResult {
            reference: vec![QueryReference {
                module: ModuleKey::new("П", "CommonModule.Расчёты", None),
                wide_commit_share: Some(0.0625),
                ..Default::default()
            }],
            ..Default::default()
        };
        let text = render_reference(
            &query,
            &GraphMetrics::default(),
            &label::LabelContext::new(&Snapshot::default(), None),
        );
        assert!(text.contains("Share of wide commits: 6.3%."), "{text}");
    }
}
