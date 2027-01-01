//! Reference summary with up to ten entries across the family.
mod index;

use bsla_core::{
    label::{LabelContext, inline_code},
    *,
};
use index::MetricsIndex;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn summary(report: &Report) -> Vec<String> {
    let labels = LabelContext::new(&report.head, report.base.as_ref());
    let working = working_modules(report);
    let metrics: Vec<_> = report
        .head_metrics
        .modules
        .iter()
        .filter(|m| working.contains(&m.module))
        .collect();
    let mut depths: Vec<_> = metrics.iter().map(|m| m.depth).collect();
    depths.sort_unstable();
    if depths.is_empty() {
        return vec![];
    }
    let envy = envy_candidates(&metrics);
    let deep = deepest(report);
    let index = MetricsIndex::new(metrics.iter().copied());
    let server = server_callers(&metrics);
    let thick = thick_modules(report, &working);
    let mut result = vec![headline(&depths, envy.len(), server.len(), thick.len())];
    result.extend(super::listing(
        "Feature envy candidates:",
        envy_entries(&envy, &labels),
    ));
    result.extend(super::ranked_listing(
        "Call depth:",
        deep.len(),
        depth_entries(report, &deep, &index, &labels),
    ));
    result.extend(super::listing(
        "Client methods with server calls:",
        server_entries(&server, &labels),
    ));
    result.extend(super::listing(
        "Modules with the Server call flag:",
        thick_entries(&thick, &index, &labels),
    ));
    result
}

// Production project modules.
fn working_modules(report: &Report) -> BTreeSet<&ModuleKey> {
    report
        .head
        .modules
        .iter()
        .filter(|m| m.role == ProjectRole::Production)
        .map(|m| &m.key)
        .collect()
}

fn envy_candidates<'a>(metrics: &[&'a ModuleMetrics]) -> Vec<(&'a ModuleKey, &'a Envy)> {
    let mut envy: Vec<_> = metrics
        .iter()
        .flat_map(|m| m.envy.iter().map(move |e| (&m.module, e)))
        .collect();
    envy.sort_by(|(a, x), (b, y)| y.sites.cmp(&x.sites).then(a.cmp(b)).then(x.cmp(y)));
    envy
}

fn server_callers<'a>(metrics: &[&'a ModuleMetrics]) -> Vec<(&'a ModuleKey, &'a ServerCalls)> {
    let mut server: Vec<_> = metrics
        .iter()
        .flat_map(|m| {
            m.server_calls
                .iter()
                .filter(|s| s.sites > 0)
                .map(move |s| (&m.module, s))
        })
        .collect();
    server.sort_by(|(a, x), (b, y)| {
        y.sites
            .cmp(&x.sites)
            .then(y.in_loop.cmp(&x.in_loop))
            .then(a.cmp(b))
            .then(x.cmp(y))
    });
    server
}

fn thick_modules<'a>(report: &'a Report, working: &BTreeSet<&ModuleKey>) -> Vec<&'a Module> {
    let mut thick: Vec<_> = report
        .head
        .modules
        .iter()
        .filter(|m| {
            working.contains(&m.key)
                && m.belonging == Belonging::Own
                && m.common.as_ref().is_some_and(|c| c.server_call)
        })
        .collect();
    thick.sort_by(|a, b| b.lines.cmp(&a.lines).then(a.key.cmp(&b.key)));
    thick
}

fn headline(depths: &[u32], envy: usize, server: usize, thick: usize) -> String {
    format!(
        "Reference metrics: feature envy candidates {envy}, depth (hops) median {}, p90 {}, maximum {}, client methods with server calls {server}, own modules with the Server call flag {thick}.",
        median(depths),
        depths[(depths.len() * 9).div_ceil(10) - 1],
        depths[depths.len() - 1],
    )
}

fn envy_entries(envy: &[(&ModuleKey, &Envy)], labels: &LabelContext) -> Vec<String> {
    envy.iter()
        .map(|(key, e)| {
            format!(
                "- {} (line {}): to {}, sites {}, internal {}.",
                inline_code(&labels.method(key, &e.method)),
                e.line,
                inline_code(&labels.module(&e.target)),
                e.sites,
                e.internal_sites
            )
        })
        .collect()
}

fn depth_entries(
    report: &Report,
    deep: &[&ModuleMetrics],
    index: &MetricsIndex,
    labels: &LabelContext,
) -> Vec<String> {
    deep.iter()
        .take(5)
        .map(|m| {
            let chain = chain(index, &m.module);
            let prefix = format!(
                "- {}: {}, chain ",
                inline_code(&labels.module(&m.module)),
                m.depth
            );
            let budget = 300_usize.saturating_sub(prefix.chars().count() + 1);
            format!(
                "{prefix}{}.",
                summary_chain_with_budget(&chain, &report.head_metrics, labels, budget)
            )
        })
        .collect()
}

fn server_entries(server: &[(&ModuleKey, &ServerCalls)], labels: &LabelContext) -> Vec<String> {
    server
        .iter()
        .map(|(key, s)| {
            format!(
                "- {} (line {}): {}, in loops {}.",
                inline_code(&labels.method(key, &s.method)),
                s.line,
                s.sites,
                s.in_loop
            )
        })
        .collect()
}

fn thick_entries(thick: &[&Module], index: &MetricsIndex, labels: &LabelContext) -> Vec<String> {
    thick
        .iter()
        .map(|m| {
            let pass = index.get(&m.key).map_or(0, |v| v.pass_through);
            format!(
                "- {}: lines {}, server entry points forwarding calls {}/{}.",
                inline_code(&labels.module(&m.key)),
                m.lines,
                pass,
                index.get(&m.key).map_or(0, |v| v.exports)
            )
        })
        .collect()
}

fn median(sorted: &[u32]) -> String {
    let sum = u64::from(sorted[(sorted.len() - 1) / 2]) + u64::from(sorted[sorted.len() / 2]);
    let half = u32::try_from(sum / 2).unwrap_or(u32::MAX);
    if sum % 2 == 0 {
        half.to_string()
    } else {
        bsla_core::boundaries::decimal(f64::from(half) + 0.5, 1)
    }
}

fn deepest(report: &Report) -> Vec<&ModuleMetrics> {
    let working: BTreeSet<_> = report
        .head
        .modules
        .iter()
        .filter(|m| m.role == ProjectRole::Production)
        .map(|m| &m.key)
        .collect();
    let non_representatives: BTreeSet<_> = report
        .head_metrics
        .cycles
        .iter()
        .flat_map(|cycle| {
            let first = cycle.modules.iter().min();
            cycle.modules.iter().filter(move |key| Some(*key) != first)
        })
        .collect();
    let mut metrics: Vec<_> = report
        .head_metrics
        .modules
        .iter()
        .filter(|m| working.contains(&m.module) && !non_representatives.contains(&m.module))
        .collect();
    metrics.sort_by(|a, b| b.depth.cmp(&a.depth).then(a.module.cmp(&b.module)));
    metrics
}

fn chain(index: &MetricsIndex, root: &ModuleKey) -> Vec<ModuleKey> {
    let mut chain = vec![root.clone()];
    #[cfg(test)]
    ops::record("chain-vertex");
    let mut next = index.get(root).and_then(|m| m.depth_next.as_ref());
    let mut seen = BTreeSet::from([root]);
    while let Some(key) = next {
        if !seen.insert(key) {
            break;
        }
        chain.push(key.clone());
        #[cfg(test)]
        ops::record("chain-vertex");
        next = index.get(key).and_then(|m| m.depth_next.as_ref());
    }
    chain
}

#[cfg(test)]
fn summary_chain(chain: &[ModuleKey], metrics: &GraphMetrics, labels: &LabelContext) -> String {
    summary_chain_with_budget(chain, metrics, labels, usize::MAX)
}

fn summary_chain_with_budget(
    chain: &[ModuleKey],
    metrics: &GraphMetrics,
    labels: &LabelContext,
    budget: usize,
) -> String {
    let vertex = |key: &ModuleKey| {
        metrics
            .cycles
            .iter()
            .find(|c| c.modules.contains(key))
            .map_or_else(
                || inline_code(&labels.module(key)),
                |cycle| {
                    let first = cycle
                        .modules
                        .iter()
                        .min_by_key(|key| name::fold(&labels.module(key)))
                        .unwrap_or(key);
                    let count = cycle.modules.len();
                    format!(
                        "cycle of {count} {} ({} and {} more)",
                        bsla_core::boundaries::counted_word(count, ["module", "modules"]),
                        inline_code(&labels.module(first)),
                        count.saturating_sub(1)
                    )
                },
            )
    };
    let vertices = chain.iter().map(vertex).collect::<Vec<_>>();
    for shown in (1..=if vertices.len() > 6 { 5 } else { vertices.len() }).rev() {
        let result = if shown == vertices.len() {
            vertices.join(" → ")
        } else {
            let first = shown.div_ceil(2);
            let last = shown / 2;
            let mut parts = vertices[..first].to_vec();
            parts.push(format!("... {} more", vertices.len() - shown));
            parts.extend_from_slice(&vertices[vertices.len() - last..]);
            parts.join(" → ")
        };
        if result.chars().count() <= budget || shown == 1 {
            return result;
        }
    }
    String::new()
}

/// Label a collapsed cycle as one vertex with all members and up to three names.
pub fn chain_text(chain: &[ModuleKey], metrics: &GraphMetrics, labels: &LabelContext) -> String {
    chain_text_with_names(chain, metrics, labels, &BTreeMap::new())
}

fn chain_text_with_names(
    chain: &[ModuleKey],
    metrics: &GraphMetrics,
    labels: &LabelContext,
    names: &BTreeMap<&ModuleKey, String>,
) -> String {
    let cycles: BTreeMap<_, _> = metrics
        .cycles
        .iter()
        .flat_map(|cycle| cycle.modules.iter().map(move |key| (key, &cycle.modules)))
        .collect();
    let vertex_name = |key: &ModuleKey| {
        names
            .get(key)
            .cloned()
            .unwrap_or_else(|| inline_code(&labels.module(key)))
    };
    chain
        .iter()
        .map(|key| {
            cycles.get(key).map_or_else(
                || vertex_name(key),
                |members| {
                    let mut members: Vec<_> = members.iter().collect();
                    members.sort_by_key(|key| name::fold(&labels.module(key)));
                    let names = members.iter().map(|key| vertex_name(key)).collect::<Vec<_>>();
                    format!("cycle: {}", bsla_core::boundaries::short_list(&names, 3))
                },
            )
        })
        .collect::<Vec<_>>()
        .join(" → ")
}

/// Full analyze ranking independent of the brief family summary.
pub fn render_chains(report: &Report) -> String {
    if report.mode != ReportMode::Project {
        return String::new();
    }
    let labels = LabelContext::new(&report.head, report.base.as_ref());
    let index = MetricsIndex::new(&report.head_metrics.modules);
    let deep = deepest(report);
    let names = report
        .head_metrics
        .modules
        .iter()
        .map(|m| (&m.module, inline_code(&labels.module(&m.module))))
        .collect::<BTreeMap<_, _>>();
    let mut rows = vec!["Call depth:".to_string()];
    rows.extend(deep.iter().take(10).map(|metric| {
        format!(
            "- {}: {}, chain {}.",
            inline_code(&labels.module(&metric.module)),
            metric.depth,
            chain_text_with_names(
                &chain(&index, &metric.module),
                &report.head_metrics,
                &labels,
                &names
            )
        )
    }));
    if deep.len() > 10 {
        rows.push(format!(
            "- and {} more{}",
            deep.len() - 10,
            bsla_core::boundaries::MAP_REFERENCE
        ));
    }
    rows.join("\n") + "\n"
}

#[cfg(test)]
mod ops;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summary_is_bounded_and_uses_labels() {
        let modules: Vec<_> = (0..11)
            .map(|i| Module {
                key: ModuleKey::new("П", &format!("CommonModule.М{i}"), None),
                name: format!("М{i}"),
                kind: ModuleKind::CommonModule,
                common: Some(CommonModuleProps {
                    server_call: true,
                    ..Default::default()
                }),
                lines: i + 1,
                ..Default::default()
            })
            .collect();
        let report = Report {
            head_metrics: GraphMetrics {
                modules: modules
                    .iter()
                    .map(|m| ModuleMetrics {
                        module: m.key.clone(),
                        depth: 3,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
            head: Snapshot {
                modules,
                ..Default::default()
            },
            ..Default::default()
        };
        let rows = summary(&report);
        assert_eq!(rows.len(), 15);
        assert_eq!(
            rows[0],
            "Reference metrics: feature envy candidates 0, depth (hops) median 3, p90 3, maximum 3, client methods with server calls 0, own modules with the Server call flag 11."
        );
        assert_eq!(
            rows[9],
            "- `М10`: lines 11, server entry points forwarding calls 0/0."
        );
        assert_eq!(rows[14], "- and 6 more - see the full architecture map");
    }
}

#[cfg(test)]
mod summary_render_tests {
    use super::*;

    #[test]
    fn cycle_elements_sort_members_truncate_after_three_and_use_labels() {
        let mut report = report(6);
        let keys: Vec<_> = report.head.modules.iter().map(|m| m.key.clone()).collect();
        report.head_metrics.cycles = vec![Cycle {
            modules: vec![keys[4].clone(), keys[1].clone(), keys[3].clone(), keys[2].clone()],
            edges: vec![],
        }];
        report.head_metrics.modules[0].depth = 2;
        report.head_metrics.modules[0].depth_next = Some(keys[1].clone());
        for metric in &mut report.head_metrics.modules[1..5] {
            metric.depth = 1;
            metric.depth_next = Some(keys[5].clone());
        }
        let expected = "- `М00000`: 2, chain `М00000` → cycle of 4 modules (`М00001` and 3 more) → `М00005`.";
        assert_eq!(summary(&report)[2], expected);
        assert_eq!(
            render_chains(&report).lines().nth(1),
            Some(
                "- `М00000`: 2, chain `М00000` → cycle: `М00001`, `М00002`, `М00003` and 1 more → `М00005`."
            )
        );
        // Start inside a cycle at its collapsed vertex.
        let labels = LabelContext::new(&report.head, None);
        assert_eq!(
            chain_text(&[keys[4].clone(), keys[5].clone()], &report.head_metrics, &labels),
            "cycle: `М00001`, `М00002`, `М00003` and 1 more → `М00005`"
        );
    }

    fn report(count: u32) -> Report {
        let modules: Vec<_> = (0..count)
            .map(|i| Module {
                key: ModuleKey::new("П", &format!("CommonModule.М{i:05}"), None),
                name: format!("М{i:05}"),
                kind: ModuleKind::CommonModule,
                ..Default::default()
            })
            .collect();
        let metrics = modules
            .iter()
            .enumerate()
            .map(|(i, m)| ModuleMetrics {
                module: m.key.clone(),
                depth: count - u32::try_from(i).unwrap() - 1,
                depth_next: modules.get(i + 1).map(|m| m.key.clone()),
                ..Default::default()
            })
            .collect();
        Report {
            head: Snapshot {
                modules,
                ..Default::default()
            },
            head_metrics: GraphMetrics {
                modules: metrics,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn depth_median_averages_two_central_values_and_handles_large_integers() {
        assert!(summary(&report(2))[0].contains("median 0.5, p90 1, maximum 1"));
        assert_eq!(median(&[0, 2, 4]), "2");
        assert_eq!(median(&[u32::MAX, u32::MAX]), u32::MAX.to_string());
    }

    #[test]
    fn analyze_lists_ten_component_representatives_but_keeps_short_family_summary() {
        let mut report = report(13);
        // Collapsing the first two vertices leaves 11 hops.
        for index in 0..2 {
            report.head_metrics.modules[index].depth = 11;
            report.head_metrics.modules[index].depth_next = Some(report.head.modules[2].key.clone());
        }
        report.head_metrics.cycles = vec![Cycle {
            modules: report.head.modules[..2].iter().map(|m| m.key.clone()).collect(),
            edges: vec![],
        }];
        let rows = render_chains(&report);
        assert_eq!(rows.lines().count(), 12);
        assert!(
            rows.lines()
                .nth(1)
                .unwrap()
                .starts_with("- `М00000`: 11, chain cycle: `М00000`, `М00001` → `М00002`")
        );
        assert!(!rows.contains("- `М00001`:"));
        assert!(rows.contains("- `М00005`: 7,"));
        assert!(rows.contains("- `М00010`: 2,"));
        assert!(!rows.contains("- `М00011`:"));
        assert!(summary(&report).len() <= 10);
        report.mode = ReportMode::Diff;
        assert_eq!(render_chains(&report), "");
    }

    #[test]
    fn summary_and_full_ranking_restore_ten_thousand_module_chain_with_one_index() {
        const MODULES: usize = 10_000;
        let report = report(u32::try_from(MODULES).unwrap());
        taken_counts();
        let rows = summary(&report);
        assert!(rows[2].starts_with("- `М00000`: 9999, chain `М00000` → `М00001`"));
        assert!(rows[2].ends_with("`М09999`."));
        // The summary shares one index across its five deepest chains.
        // A depth of MODULES - 1 - i gives MODULES - i vertices.
        // Reconstruct and look up each vertex once.
        let summary_vertices: usize = (0..5).map(|i| MODULES - i).sum();
        assert_index_work(taken_counts(), summary_vertices, MODULES);
        let full = render_chains(&report);
        assert_eq!(full.lines().count(), 12);
        assert!(full.lines().nth(5).unwrap().starts_with("- `М00004`: 9995,"));
        // The full ranking uses one index for ten chains of MODULES - i vertices.
        let full_vertices: usize = (0..10).map(|i| MODULES - i).sum();
        assert_index_work(taken_counts(), full_vertices, MODULES);
    }

    /// Read the chain reconstruction and index counters together.
    fn taken_counts() -> BTreeMap<&'static str, usize> {
        let mut counts = ops::take();
        counts.extend(index::counts::take());
        counts
    }

    /// Build the index once and reconstruct and look up each vertex once.
    /// Binary search reads at most the bit length of the index size per lookup.
    /// The counts detect linear scans and repeated builds.
    fn assert_index_work(mut counts: BTreeMap<&'static str, usize>, vertices: usize, rows: usize) {
        let probes = counts.remove("index-probe").unwrap_or_default();
        assert_eq!(
            counts,
            BTreeMap::from([
                ("chain-vertex", vertices),
                ("index-build", 1),
                ("index-lookup", vertices)
            ])
        );
        let per_lookup = (usize::BITS - rows.leading_zeros()) as usize;
        assert!(
            probes >= vertices && probes <= vertices * per_lookup,
            "{probes} index row reads for {vertices} lookups in {rows} rows"
        );
    }
}

#[cfg(test)]
mod text_contract_tests {
    use super::*;

    #[test]
    fn summary_chain_keeps_six_vertices_and_shortens_seven() {
        let keys = (0..7)
            .map(|i| ModuleKey::new("П", &format!("CommonModule.М{i}"), None))
            .collect::<Vec<_>>();
        let snapshot = Snapshot {
            modules: keys
                .iter()
                .enumerate()
                .map(|(i, key)| Module {
                    key: key.clone(),
                    name: format!("М{i}"),
                    kind: ModuleKind::CommonModule,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let labels = LabelContext::new(&snapshot, None);
        let graph = GraphMetrics::default();
        assert_eq!(
            summary_chain(&keys[..6], &graph, &labels),
            "`М0` → `М1` → `М2` → `М3` → `М4` → `М5`"
        );
        assert_eq!(
            summary_chain(&keys, &graph, &labels),
            "`М0` → `М1` → `М2` → ... 2 more → `М5` → `М6`"
        );
    }
    #[test]
    fn long_chain_keeps_both_ends_on_lines_of_at_most_300_characters() {
        let modules = (0..7)
            .map(|i| {
                let name = format!("М{i}{}", "Я".repeat(50));
                Module {
                    key: ModuleKey::new("П", &format!("CommonModule.{name}"), None),
                    name,
                    kind: ModuleKind::CommonModule,
                    ..Default::default()
                }
            })
            .collect::<Vec<_>>();
        let report = Report {
            mode: ReportMode::Project,
            summary: Summary {
                modules: 7,
                ..Default::default()
            },
            head: Snapshot {
                modules: modules.clone(),
                ..Default::default()
            },
            head_metrics: GraphMetrics {
                modules: modules
                    .iter()
                    .enumerate()
                    .map(|(i, m)| ModuleMetrics {
                        module: m.key.clone(),
                        depth: u32::try_from(6 - i).unwrap(),
                        depth_next: modules.get(i + 1).map(|m| m.key.clone()),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
            ..Default::default()
        };
        let text = super::super::families(&report);
        let chain = text
            .lines()
            .find(|line| line.starts_with("- `М0") && line.contains(", chain "))
            .unwrap();
        for i in [0, 1, 6] {
            assert!(chain.contains(&format!("М{i}{}", "Я".repeat(50))), "{chain}");
        }
        assert!(chain.contains("... 4 more"), "{chain}");
        assert_eq!(chain.matches(" → ").count(), 3);
        assert!(!chain.contains("Full details in JSON"), "{chain}");
        assert!(text.lines().all(|line| line.chars().count() <= 300));
    }
}
