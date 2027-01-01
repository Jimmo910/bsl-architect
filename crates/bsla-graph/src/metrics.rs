use bsla_core::{mask::Mask, name, *};
use std::collections::{BTreeMap, BTreeSet};

/// Map "<ModuleKey>#<method>" to the method topic before the module split.
pub type TopicHints = BTreeMap<String, String>;

type ModuleHints<'a> = BTreeMap<String, &'a String>;

type Links<'a> = BTreeMap<&'a ModuleKey, Vec<&'a Edge>>;

/// Find strongly connected components using iterative Tarjan traversal.
pub(crate) fn components(graph: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut number = vec![None; graph.len()];
    let mut low = vec![0; graph.len()];
    let mut active = vec![false; graph.len()];
    let mut stack = Vec::new();
    let mut result = Vec::new();
    let mut next = 0;
    for root in 0..graph.len() {
        if number[root].is_some() {
            continue;
        }
        number[root] = Some(next);
        low[root] = next;
        next += 1;
        stack.push(root);
        active[root] = true;
        let mut frames = vec![(root, 0)];
        while let Some((vertex, cursor)) = frames.last_mut() {
            let vertex = *vertex;
            if let Some(&child) = graph[vertex].get(*cursor) {
                *cursor += 1;
                if let Some(index) = number[child] {
                    if active[child] {
                        low[vertex] = low[vertex].min(index);
                    }
                } else {
                    number[child] = Some(next);
                    low[child] = next;
                    next += 1;
                    active[child] = true;
                    stack.push(child);
                    frames.push((child, 0));
                }
                continue;
            }
            frames.pop();
            if number[vertex] == Some(low[vertex]) {
                let mut group = Vec::new();
                while let Some(child) = stack.pop() {
                    active[child] = false;
                    group.push(child);
                    if child == vertex {
                        break;
                    }
                }
                group.sort();
                result.push(group);
            }
            if let Some(&(parent, _)) = frames.last() {
                low[parent] = low[parent].min(low[vertex]);
            }
        }
    }
    result.sort();
    result
}

fn lcom4(module: &Module, edges: &[&Edge]) -> Vec<Vec<String>> {
    let indices: BTreeMap<_, _> = module
        .methods
        .iter()
        .enumerate()
        .map(|(index, method)| (name::fold(&method.name), index))
        .collect();
    let mut graph = vec![BTreeSet::new(); module.methods.len()];
    for edge in edges {
        if !matches!(edge.kind, EdgeKind::Call | EdgeKind::ByName) {
            continue;
        }
        if let (
            Some(from),
            Target::Internal {
                module: target,
                method,
            },
        ) = (&edge.from_method, &edge.to)
        {
            if target == &module.key {
                if let (Some(&from), Some(&to)) =
                    (indices.get(&name::fold(from)), indices.get(&name::fold(method)))
                {
                    graph[from].insert(to);
                    graph[to].insert(from);
                }
            }
        }
    }
    let mut variables: BTreeMap<String, usize> = BTreeMap::new();
    for (index, method) in module.methods.iter().enumerate() {
        for variable in &method.module_vars_used {
            if let Some(&previous) = variables.get(&name::fold(variable)) {
                graph[previous].insert(index);
                graph[index].insert(previous);
            } else {
                variables.insert(name::fold(variable), index);
            }
        }
    }
    let graph: Vec<_> = graph
        .into_iter()
        .map(|neighbors| neighbors.into_iter().collect())
        .collect();
    let mut groups: Vec<Vec<_>> = components(&graph)
        .into_iter()
        .map(|group| {
            let mut names: Vec<_> = group
                .into_iter()
                .map(|index| module.methods[index].name.clone())
                .collect();
            names.sort();
            names
        })
        .collect();
    groups.sort();
    groups
}

fn topics(
    module: &Module,
    groups: &[Vec<String>],
    settings: &Settings,
    hints: &ModuleHints<'_>,
) -> (Vec<Topic>, Vec<(String, TopicSource)>) {
    let mut defaults = BTreeMap::new();
    for group in groups {
        let exported = group
            .iter()
            .filter(|method| {
                module
                    .methods
                    .iter()
                    .any(|item| item.name == **method && item.export)
            })
            .min_by_key(|method| (name::fold(method), *method));
        if let Some(topic) =
            exported.or_else(|| group.iter().min_by_key(|method| (name::fold(method), *method)))
        {
            for method in group {
                defaults.insert(method.as_str(), topic.as_str());
            }
        }
    }
    let mut result: BTreeMap<(String, TopicSource), Vec<String>> = BTreeMap::new();
    let mut exported = Vec::new();
    let mut region_names: BTreeMap<String, String> = BTreeMap::new();
    for region in module.methods.iter().filter_map(crate::signals::region_topic) {
        region_names
            .entry(name::fold(&region))
            .and_modify(|old| {
                if region < *old {
                    *old = region.clone();
                }
            })
            .or_insert(region);
    }
    for method in &module.methods {
        let rule = settings.topics.iter().find(|rule| {
            rule.modules
                .iter()
                .any(|mask| Mask::new(mask).matches(&module.name))
                && rule
                    .methods
                    .iter()
                    .any(|mask| Mask::new(mask).matches(&method.name))
        });
        let (topic, source) = if let Some(rule) = rule {
            (rule.name.clone(), TopicSource::Settings)
        } else if let Some(topic) = hints.get(&name::fold(&method.name)) {
            ((*topic).clone(), TopicSource::Split)
        } else if let Some(topic) = crate::signals::region_topic(method) {
            (region_names[&name::fold(&topic)].clone(), TopicSource::Regions)
        } else {
            (
                defaults
                    .get(method.name.as_str())
                    .copied()
                    .unwrap_or(&method.name)
                    .into(),
                TopicSource::Lcom4,
            )
        };
        if method.export {
            exported.push((topic.clone(), source.clone()));
        }
        result
            .entry((topic, source))
            .or_default()
            .push(method.name.clone());
    }
    let topics = result
        .into_iter()
        .map(|((name, source), methods)| Topic {
            name,
            source,
            methods,
        })
        .collect();
    (topics, exported)
}

fn unused(
    module: &Module,
    incoming: &[&Edge],
    modules: &BTreeMap<&ModuleKey, &Module>,
    settings: &Settings,
) -> Vec<UnusedExport> {
    if module.role != ProjectRole::Production
        || !matches!(module.kind, ModuleKind::CommonModule | ModuleKind::ManagerModule)
    {
        return vec![];
    }
    let mut result = Vec::new();
    for method in module
        .methods
        .iter()
        .filter(|method| method.export && !method.extension_hook)
    {
        if settings
            .public_api
            .iter()
            .any(|mask| Mask::new(mask).matches(&format!("{}.{}", module.name, method.name)))
        {
            continue;
        }
        let sites: Vec<_> = incoming.iter().copied().filter(|edge| {
            matches!(&edge.to, Target::Internal { method: target, .. } if name::eq(target, &method.name))
        }).collect();
        if sites
            .iter()
            .any(|edge| matches!(edge.kind, EdgeKind::Metadata | EdgeKind::ByName))
        {
            continue;
        }
        let (mut internal, mut test, mut production) = (false, false, false);
        for edge in sites {
            if edge.kind != EdgeKind::Call {
                continue;
            }
            if edge.from_module.as_ref() == Some(&module.key) {
                if !edge
                    .from_method
                    .as_ref()
                    .is_some_and(|from| name::eq(from, &method.name))
                {
                    internal = true;
                }
            } else if let Some(caller) = edge.from_module.as_ref().and_then(|key| modules.get(key)) {
                if caller.role == ProjectRole::Test {
                    test = true;
                } else {
                    production = true;
                }
            }
        }
        if !production {
            result.push(UnusedExport {
                method: method.name.clone(),
                state: if internal {
                    UnusedState::InternalOnly
                } else if test {
                    UnusedState::TestsOnly
                } else {
                    UnusedState::NoCalls
                },
            });
        }
    }
    result
}

fn module_metrics(
    module: &Module,
    outgoing: &[&Edge],
    incoming: &[&Edge],
    modules: &BTreeMap<&ModuleKey, &Module>,
    settings: &Settings,
    hints: &ModuleHints<'_>,
) -> ModuleMetrics {
    let groups = lcom4(module, outgoing);
    let (topics, declared_topics) = topics(module, &groups, settings, hints);
    let exports: BTreeMap<_, _> = module
        .methods
        .iter()
        .filter(|method| method.export)
        .map(|method| (name::fold(&method.name), &method.name))
        .collect();
    let mut export_topics = BTreeMap::new();
    for topic in &topics {
        for method in &topic.methods {
            if exports.contains_key(&name::fold(method)) {
                export_topics.insert(name::fold(method), topic);
            }
        }
    }
    let topic_source = declared_topics
        .iter()
        .map(|(_, source)| source)
        .min()
        .cloned()
        .unwrap_or(TopicSource::Lcom4);
    let topic_count = declared_topics
        .iter()
        .filter(|(_, source)| topic_source != TopicSource::Regions || *source == TopicSource::Regions)
        .map(|(topic, _)| {
            if topic_source == TopicSource::Regions {
                name::fold(topic)
            } else {
                topic.clone()
            }
        })
        .collect::<BTreeSet<_>>()
        .len() as u32;
    let mut callees = BTreeMap::new();
    let mut externals: BTreeMap<String, (String, u32)> = BTreeMap::new();
    let mut by_name = BTreeSet::new();
    for edge in outgoing {
        if edge.kind == EdgeKind::ByName {
            match &edge.to {
                Target::Internal { module: target, .. } => {
                    if target != &module.key {
                        by_name.insert((true, target.0.clone()));
                    }
                }
                Target::External { module, .. } => {
                    by_name.insert((false, name::fold(module)));
                }
            }
        }
        if edge.kind != EdgeKind::Call {
            continue;
        }
        match &edge.to {
            Target::Internal { module: target, .. } if target != &module.key => {
                if modules.get(target).is_some_and(|target| {
                    module.role == ProjectRole::Test || target.role == ProjectRole::Production
                }) {
                    *callees.entry(target.clone()).or_insert(0) += 1;
                }
            }
            Target::External { module, .. } => {
                let entry = externals.entry(name::fold(module)).or_insert((module.clone(), 0));
                if module < &entry.0 {
                    entry.0 = module.clone();
                }
                entry.1 += 1;
            }
            _ => {}
        }
    }
    let mut callers: BTreeMap<ModuleKey, CallerUsage> = BTreeMap::new();
    for edge in incoming {
        if edge.kind != EdgeKind::Call {
            continue;
        }
        let Some(caller) = edge
            .from_module
            .as_ref()
            .filter(|key| *key != &module.key)
            .and_then(|key| modules.get(key))
        else {
            continue;
        };
        let usage = callers.entry(caller.key.clone()).or_insert_with(|| CallerUsage {
            module: caller.key.clone(),
            test: caller.role == ProjectRole::Test,
            sites: 0,
            methods_used: vec![],
            topics_used: vec![],
            exports_total: exports.len() as u32,
        });
        usage.sites += 1;
        if let Target::Internal { method, .. } = &edge.to {
            if let Some(name) = exports.get(&name::fold(method)) {
                usage.methods_used.push((*name).clone());
                if let Some(topic) = export_topics.get(&name::fold(name)) {
                    usage.topics_used.push(topic.name.clone());
                }
            }
        }
    }
    for caller in callers.values_mut() {
        caller.methods_used.sort();
        caller.methods_used.dedup();
        caller.topics_used.sort();
        caller.topics_used.dedup();
    }
    let ce = callees.len() as u32;
    let ca_files = callers.values().filter(|caller| !caller.test).count() as u32;
    ModuleMetrics {
        caller_groups: vec![],
        god: false,
        module: module.key.clone(),
        ce,
        ce_sites: callees.values().sum(),
        ce_external: externals.len() as u32,
        ce_by_name: by_name.len() as u32,
        ca_files,
        ca_sites: callers
            .values()
            .filter(|caller| !caller.test)
            .map(|caller| caller.sites)
            .sum(),
        ca_test_files: callers.values().filter(|caller| caller.test).count() as u32,
        ca_test_sites: callers
            .values()
            .filter(|caller| caller.test)
            .map(|caller| caller.sites)
            .sum(),
        instability: (ce + ca_files != 0)
            .then(|| (f64::from(ce) / f64::from(ce + ca_files) * 10000.0).round() / 10000.0),
        lcom4: groups.len() as u32,
        lcom4_groups: groups,
        topic_source,
        topics,
        topic_count,
        region_topics: module
            .methods
            .iter()
            .filter_map(crate::signals::region_topic)
            .map(|topic| name::fold(&topic))
            .collect::<BTreeSet<_>>()
            .len() as u32,
        lines: module.lines,
        methods: module.methods.len() as u32,
        exports: exports.len() as u32,
        callers: callers.into_values().collect(),
        callees: callees
            .into_iter()
            .map(|(module, sites)| CalleeUsage { module, sites })
            .collect(),
        externals: externals
            .into_values()
            .map(|(module, sites)| ExternalUsage { module, sites })
            .collect(),
        unused_exports: unused(module, incoming, modules, settings),
        ..Default::default()
    }
}

pub(crate) fn working_edges(snapshot: &Snapshot) -> BTreeMap<(ModuleKey, ModuleKey), u32> {
    let production: BTreeSet<_> = snapshot
        .modules
        .iter()
        .filter(|module| module.role == ProjectRole::Production)
        .map(|module| &module.key)
        .collect();
    let mut edges = BTreeMap::new();
    for edge in &snapshot.edges {
        if edge.kind != EdgeKind::Call {
            continue;
        }
        if let (Some(from), Target::Internal { module: to, .. }) = (&edge.from_module, &edge.to) {
            if from != to && production.contains(from) && production.contains(to) {
                *edges.entry((from.clone(), to.clone())).or_insert(0) += 1;
            }
        }
    }
    edges
}

/// Calculate metrics from the shared snapshot. The rules crate applies thresholds.
pub fn metrics(snapshot: &Snapshot, settings: &Settings, hints: &TopicHints) -> GraphMetrics {
    let modules: BTreeMap<_, _> = snapshot
        .modules
        .iter()
        .map(|module| (&module.key, module))
        .collect();
    let mut module_hints: BTreeMap<&str, ModuleHints<'_>> = BTreeMap::new();
    for (key, topic) in hints {
        if let Some((module, method)) = key.rsplit_once('#') {
            module_hints
                .entry(module)
                .or_default()
                .insert(name::fold(method), topic);
        }
    }
    let empty_hints = ModuleHints::new();
    let (mut outgoing, mut incoming): (Links<'_>, Links<'_>) = (BTreeMap::new(), BTreeMap::new());
    for edge in &snapshot.edges {
        if let Some(from) = &edge.from_module {
            outgoing.entry(from).or_default().push(edge);
        }
        if let Target::Internal { module, .. } = &edge.to {
            incoming.entry(module).or_default().push(edge);
        }
    }
    let mut result = GraphMetrics {
        boundaries: crate::boundaries::report(snapshot, settings),
        hooks: crate::hooks::stats(snapshot),
        components: crate::components_quality::report(snapshot, settings),
        modules: modules
            .values()
            .map(|module| {
                module_metrics(
                    module,
                    outgoing.get(&module.key).map_or(&[], Vec::as_slice),
                    incoming.get(&module.key).map_or(&[], Vec::as_slice),
                    &modules,
                    settings,
                    module_hints.get(module.key.0.as_str()).unwrap_or(&empty_hints),
                )
            })
            .collect(),
        cycles: vec![],
        sdp_violations: vec![],
    };
    crate::signals::enrich(&mut result, settings);
    let edges = working_edges(snapshot);
    let indices: BTreeMap<_, _> = modules
        .keys()
        .enumerate()
        .map(|(index, &key)| (key, index))
        .collect();
    let keys: Vec<_> = modules.keys().copied().collect();
    let mut graph = vec![Vec::new(); modules.len()];
    let metric_values: BTreeMap<_, _> = result
        .modules
        .iter()
        .map(|module| (&module.module, module))
        .collect();
    for (from, to) in edges.keys() {
        graph[indices[from]].push(indices[to]);
        let (from_metrics, to_metrics) = (metric_values[from], metric_values[to]);
        if let (Some(from_i), Some(to_i)) = (from_metrics.instability, to_metrics.instability) {
            // Cross-multiply the instability ratios and cancel Ce(A)*Ce(B) to compare products of two u32 values
            // in u64.
            if u64::from(from_metrics.ce) * u64::from(to_metrics.ca_files)
                < u64::from(to_metrics.ce) * u64::from(from_metrics.ca_files)
            {
                result.sdp_violations.push(SdpViolation {
                    from: from.clone(),
                    to: to.clone(),
                    from_instability: from_i,
                    to_instability: to_i,
                });
            }
        }
    }
    for group in components(&graph).into_iter().filter(|group| group.len() > 1) {
        let members: BTreeSet<_> = group.into_iter().map(|index| keys[index]).collect();
        result.cycles.push(Cycle {
            modules: members.iter().map(|&key| key.clone()).collect(),
            edges: edges
                .iter()
                .filter(|((from, to), _)| members.contains(from) && members.contains(to))
                .map(|((from, to), &sites)| CycleEdge {
                    from: from.clone(),
                    to: to.clone(),
                    sites,
                })
                .collect(),
        });
    }
    crate::reference::enrich(snapshot, &mut result);
    result.normalize();
    result
}
