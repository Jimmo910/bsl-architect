use crate::*;

fn sort_modules(modules: &mut [Module]) {
    for module in modules.iter_mut() {
        module.data_objects.sort();
        let mut seen = std::collections::BTreeSet::new();
        module
            .data_objects
            .retain(|object| seen.insert(crate::name::fold(object)));
        for method in &mut module.methods {
            method.module_vars_used.sort();
            method.loops.sort();
            method.body_sketch.sort();
            method.annotations.sort();
        }
        module.methods.sort_by(|left, right| {
            (left.line_start, left.name_line, left.name_col)
                .cmp(&(right.line_start, right.name_line, right.name_col))
                .then(left.cmp(right))
        });
        module
            .module_vars
            .sort_by(|left, right| left.line.cmp(&right.line).then(left.cmp(right)));
    }
    modules.sort_by(|left, right| left.key.cmp(&right.key).then(left.cmp(right)));
}

fn sort_edges(edges: &mut [Edge]) {
    edges.sort_by(|left, right| {
        (&left.file, left.method_line, left.method_col, &left.to)
            .cmp(&(&right.file, right.method_line, right.method_col, &right.to))
            .then(left.cmp(right))
    });
}

impl Snapshot {
    /// Stabilize collection order while preserving method and parameter declaration order.
    pub fn normalize(&mut self) {
        self.object_belongings = std::mem::take(&mut self.object_belongings)
            .into_iter()
            .map(|(object, belonging)| (name::nfc(&object), belonging))
            .collect();
        for subsystem in &mut self.subsystems {
            subsystem.uuid = name::nfc(&subsystem.uuid);
            subsystem.project = name::nfc(&subsystem.project);
            subsystem.path = name::nfc(&subsystem.path);
            subsystem.name = name::nfc(&subsystem.name);
            subsystem.parent = subsystem.parent.as_deref().map(name::nfc);
            for object in &mut subsystem.content {
                *object = name::nfc(object);
            }
            subsystem.content.sort();
            subsystem.content.dedup();
        }
        self.subsystems.sort_by(|left, right| {
            (&left.project, &left.path)
                .cmp(&(&right.project, &right.path))
                .then(left.cmp(right))
        });
        self.projects
            .sort_by(|left, right| left.name.cmp(&right.name).then(left.cmp(right)));
        sort_modules(&mut self.modules);
        sort_edges(&mut self.edges);
        sort_unresolved(&mut self.unresolved);
        self.unparsed.sort();
        self.discrepancies.sort_by(|left, right| {
            (&left.file, left.line, left.col)
                .cmp(&(&right.file, right.line, right.col))
                .then(left.cmp(right))
        });
    }
}

impl OwnExtraction {
    /// Sort source results including literal ranges and unbound references.
    pub fn normalize(&mut self) {
        sort_modules(&mut self.modules);
        sort_edges(&mut self.edges);
        sort_unresolved(&mut self.unresolved);
        self.unparsed.sort();
        self.rejected.sort();
        self.unbound_calls.sort_by(|left, right| {
            (&left.file, left.line, left.col)
                .cmp(&(&right.file, right.line, right.col))
                .then(left.cmp(right))
        });
        self.unqualified_calls.sort_by(|left, right| {
            (&left.file, left.line, left.col)
                .cmp(&(&right.file, right.line, right.col))
                .then(left.cmp(right))
        });
        self.literal_sites.sort();
    }
}

fn sort_unresolved(calls: &mut [UnresolvedCall]) {
    calls.sort_by(|left, right| {
        (&left.file, left.line, &left.module)
            .cmp(&(&right.file, right.line, &right.module))
            .then(left.cmp(right))
    });
}

fn normalize_module(metrics: &mut ModuleMetrics) {
    metrics.envy.sort();
    metrics.server_calls.sort();
    for group in &mut metrics.caller_groups {
        group.methods.sort();
        group.callers.sort();
    }
    metrics
        .caller_groups
        .sort_by(|a, b| b.methods.len().cmp(&a.methods.len()).then(a.cmp(b)));
    for group in &mut metrics.lcom4_groups {
        group.sort();
    }
    metrics.lcom4_groups.sort();
    for topic in &mut metrics.topics {
        topic.methods.sort();
    }
    metrics.topics.sort();
    for caller in &mut metrics.callers {
        caller.methods_used.sort();
        caller.topics_used.sort();
    }
    metrics.callers.sort();
    metrics.callees.sort();
    metrics.externals.sort();
    metrics.unused_exports.sort();
}

fn normalize_cycles(cycles: &mut [Cycle]) {
    for cycle in cycles.iter_mut() {
        cycle.modules.sort();
        cycle.edges.sort();
    }
    cycles.sort();
}

impl GraphMetrics {
    /// Sort modules by key, cycles, violations and nested metric collections.
    pub fn normalize(&mut self) {
        self.boundaries.normalize();
        self.hooks.around_without_proceed.sort();
        self.components.normalize();
        for placement in &mut self.components.placements {
            placement.components.sort();
            placement.components.dedup();
            placement.containers.sort();
            placement.containers.dedup();
            placement.adopted.sort();
            placement.adopted.dedup();
        }
        self.components
            .placements
            .sort_by(|left, right| left.object.cmp(&right.object).then(left.cmp(right)));
        for metrics in &mut self.modules {
            normalize_module(metrics);
        }
        self.modules.sort_by(compare_metrics);
        normalize_cycles(&mut self.cycles);
        self.sdp_violations.sort_by(|left, right| {
            (&left.from, &left.to)
                .cmp(&(&right.from, &right.to))
                .then_with(|| left.from_instability.total_cmp(&right.from_instability))
                .then_with(|| left.to_instability.total_cmp(&right.to_instability))
        });
    }
}

impl DiffResult {
    /// Sort changes and nested collections deterministically.
    pub fn normalize(&mut self) {
        self.subsystems_renamed.sort();
        self.modules_added.sort();
        self.modules_removed.sort();
        self.modules_renamed.sort();
        for split in &mut self.modules_split {
            split.into.sort();
        }
        self.modules_split.sort();
        self.modules_changed.sort();
        self.methods_moved.sort();
        self.methods_added.sort();
        self.methods_changed.sort();
        self.methods_renamed.sort();
        self.hooks_changed.sort();
        self.edges_added.sort();
        self.edges_removed.sort();
        sort_edges(&mut self.sites_added);
        sort_edges(&mut self.sites_removed);
        normalize_cycles(&mut self.cycles_added);
        normalize_cycles(&mut self.cycles_removed);
        for delta in &mut self.metric_deltas {
            if let Some(base) = &mut delta.base {
                normalize_module(base);
            }
            if let Some(head) = &mut delta.head {
                normalize_module(head);
            }
        }
        self.metric_deltas.sort_by(|left, right| {
            (&left.base_module, &left.head_module, &left.relation)
                .cmp(&(&right.base_module, &right.head_module, &right.relation))
                .then_with(|| compare_optional_metrics(&left.base, &right.base))
                .then_with(|| compare_optional_metrics(&left.head, &right.head))
        });
        self.removed_calls.sort_by(|left, right| {
            (&left.file, left.line)
                .cmp(&(&right.file, right.line))
                .then(left.cmp(right))
        });
        for change in &mut self.exports_changed {
            change.callers_base.sort();
            change.callers_head.sort();
        }
        self.exports_changed.sort();
        sort_unresolved(&mut self.unresolved_added);
    }
}

fn compare_metrics(left: &ModuleMetrics, right: &ModuleMetrics) -> std::cmp::Ordering {
    left.module
        .cmp(&right.module)
        .then_with(|| {
            (
                left.ce,
                left.ce_sites,
                left.ce_external,
                left.ce_by_name,
                left.ca_files,
                left.ca_sites,
                left.ca_test_files,
                left.ca_test_sites,
            )
                .cmp(&(
                    right.ce,
                    right.ce_sites,
                    right.ce_external,
                    right.ce_by_name,
                    right.ca_files,
                    right.ca_sites,
                    right.ca_test_files,
                    right.ca_test_sites,
                ))
        })
        .then_with(|| match (left.instability, right.instability) {
            (Some(left), Some(right)) => left.total_cmp(&right),
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
        })
        .then_with(|| {
            (
                (
                    left.lcom4,
                    &left.lcom4_groups,
                    &left.topic_source,
                    &left.topics,
                    left.topic_count,
                ),
                (
                    left.lines,
                    left.methods,
                    left.exports,
                    &left.callers,
                    &left.callees,
                    &left.externals,
                    &left.unused_exports,
                ),
            )
                .cmp(&(
                    (
                        right.lcom4,
                        &right.lcom4_groups,
                        &right.topic_source,
                        &right.topics,
                        right.topic_count,
                    ),
                    (
                        right.lines,
                        right.methods,
                        right.exports,
                        &right.callers,
                        &right.callees,
                        &right.externals,
                        &right.unused_exports,
                    ),
                ))
        })
        .then_with(|| {
            (
                &left.envy,
                left.depth,
                &left.depth_next,
                &left.server_calls,
                left.pass_through,
            )
                .cmp(&(
                    &right.envy,
                    right.depth,
                    &right.depth_next,
                    &right.server_calls,
                    right.pass_through,
                ))
        })
}

fn compare_optional_metrics(
    left: &Option<ModuleMetrics>,
    right: &Option<ModuleMetrics>,
) -> std::cmp::Ordering {
    match (left, right) {
        (Some(left), Some(right)) => compare_metrics(left, right),
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
    }
}

impl QueryResult {
    /// Sort masks, nodes and reference sites without deduplicating sites.
    pub fn normalize(&mut self) {
        for reference in &mut self.reference {
            reference.envy.sort();
        }
        self.reference
            .sort_by(|a, b| (&a.module, &a.method).cmp(&(&b.module, &b.method)));
        self.masks.sort();
        self.roots.sort();
        self.nodes.sort();
        sort_edges(&mut self.sites);
    }
}

impl Report {
    /// Normalize nested data while preserving method parameter and JVM argument order.
    /// Sort findings by severity (block, warn, info), rule, module and remaining fields.
    pub fn normalize(&mut self) {
        if let Some(history) = &mut self.history {
            history.modules.sort_by(|a, b| a.module.cmp(&b.module));
            history.sort_pairs();
        }
        self.head.normalize();
        self.head_metrics.normalize();
        if let Some(base) = &mut self.base {
            base.normalize();
        }
        if let Some(metrics) = &mut self.base_metrics {
            metrics.normalize();
        }
        if let Some(diff) = &mut self.diff {
            diff.normalize();
        }
        if let Some(query) = &mut self.query {
            query.normalize();
        }
        let settings = &mut self.settings.effective;
        settings.components.normalize();
        settings.projects.test_masks.sort();
        settings.projects.exclude.sort();
        settings.public_api.sort();
        for topic in &mut settings.topics {
            topic.modules.sort();
            topic.methods.sort();
        }
        settings.topics.sort();
        settings.dynamic.module_accessors.sort();
        settings.by_name.functions.sort();
        settings.by_name.properties.sort();
        settings.external.modules.sort();
        settings.boundaries.internal_modules.sort();
        settings.boundaries.allowed.sort();
        self.settings.deviations.sort();
        for finding in &mut self.findings {
            if let Some(FindingCause::ModuleSplit { donor, .. }) = &mut finding.cause {
                use unicode_normalization::UnicodeNormalization;
                donor.0 = donor.0.nfc().collect();
            }
            finding.sites.sort();
        }
        self.findings.sort_by(|left, right| {
            right
                .level
                .cmp(&left.level)
                .then(left.rule.cmp(&right.rule))
                .then(left.module.cmp(&right.module))
                .then(left.cmp(right))
        });
    }
}
