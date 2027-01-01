//! Collect interface boundary facts. Only ComponentIndex reads subsystem membership.
use crate::components::ComponentIndex;
use bsla_core::{family, mask::Mask, name, *};
use std::collections::{BTreeMap, BTreeSet};

fn own_working(module: &Module) -> bool {
    module.belonging == Belonging::Own && module.role == ProjectRole::Production
}

fn overridable(module: &Module) -> bool {
    own_working(module)
        && module.kind == ModuleKind::CommonModule
        && ["Переопределяемый", "Overridable"]
            .iter()
            .any(|suffix| name::fold(&module.name).ends_with(&name::fold(suffix)))
}

/// Collect all site types and signature violations without penalizing existing code.
pub fn report(snapshot: &Snapshot, settings: &Settings) -> BoundaryReport {
    report_with_index(snapshot, settings, &ComponentIndex::new(snapshot))
}

/// Snapshot lookup tables for resolving call sites.
struct Lookup<'a> {
    modules: BTreeMap<&'a ModuleKey, &'a Module>,
    families: BTreeMap<&'a ModuleKey, String>,
    overridables: BTreeSet<&'a ModuleKey>,
    prefixes: BTreeMap<&'a str, &'a str>,
    private_methods: BTreeMap<(&'a ModuleKey, String), &'a Method>,
    components: &'a ComponentIndex,
}

impl<'a> Lookup<'a> {
    fn new(snapshot: &'a Snapshot, components: &'a ComponentIndex) -> Self {
        let modules: BTreeMap<_, _> = snapshot.modules.iter().map(|m| (&m.key, m)).collect();
        let families: BTreeMap<_, _> = snapshot
            .modules
            .iter()
            .map(|m| (&m.key, name::fold(family::of(m))))
            .collect();
        let overridables: BTreeSet<_> = snapshot
            .modules
            .iter()
            .filter(|m| overridable(m))
            .map(|m| &m.key)
            .collect();
        let prefixes = snapshot
            .projects
            .iter()
            .filter_map(|p| Some((p.name.as_str(), p.name_prefix.as_deref()?)))
            .collect();
        let mut private_methods = BTreeMap::new();
        for module in snapshot.modules.iter().filter(|m| own_working(m)) {
            for method in module
                .methods
                .iter()
                .filter(|m| m.export && m.visibility == Visibility::Private)
            {
                private_methods
                    .entry((&module.key, name::fold(&method.name)))
                    .or_insert(method);
            }
        }
        Self {
            modules,
            families,
            overridables,
            prefixes,
            private_methods,
            components,
        }
    }

    /// Check whether `member` belongs to the library of overridable module `owner`.
    fn own_library(&self, member: &Module, owner: &Module) -> bool {
        let prefix = |module: &Module| self.prefixes.get(module.project.as_str()).copied();
        family::library_member(member, owner, prefix(member), prefix(owner))
    }

    /// Track calls between project modules to private exported methods and dependencies of overridable modules.
    fn internal_call(
        &self,
        edge: &Edge,
        from: &Module,
        to_key: &ModuleKey,
        method: &str,
        result: &mut BoundaryReport,
    ) {
        if edge.kind != EdgeKind::Call {
            return;
        }
        let Some(to) = self.modules.get(to_key) else {
            return;
        };
        if from.key == to.key || to.role != ProjectRole::Production {
            return;
        }
        let test = from.role == ProjectRole::Test;
        let private = self.private_methods.get(&(&to.key, name::fold(method)));
        let same_family = self.families.get(&from.key) == self.families.get(&to.key);
        let outgoing = !test && self.overridables.contains(&from.key) && !self.own_library(to, from);
        let incoming = self.overridables.contains(&to.key) && !self.own_library(from, to);
        if private.is_none() && !outgoing && !incoming {
            return;
        }
        let exempt = if same_family {
            Some("family".into())
        } else if private.is_some()
            && self.components.share_component(
                &format!("{}:{}", from.project, from.owner),
                &format!("{}:{}", to.project, to.owner),
            )
        {
            Some("component".into())
        } else {
            None
        };
        let call = BoundaryCall {
            from: from.key.clone(),
            to: to.key.clone(),
            method: to
                .methods
                .iter()
                .find(|m| name::eq(&m.name, method))
                .map_or_else(|| method.to_owned(), |m| m.name.clone()),
            file: edge.file.clone(),
            line: edge.line,
            test,
            exempt,
        };
        if private.is_some() {
            result.private_calls.push(call.clone());
        }
        if outgoing || incoming {
            let mut call = call;
            call.exempt = None;
            // Record both directions. Finding priority depends on whether the dependency is new.
            if outgoing {
                result.overridable_dependencies.push(call.clone());
            }
            if incoming {
                result.overridable_calls.push(call);
            }
        }
    }
}

/// Count external references to internal modules listed in `internal_modules`.
fn external_call(
    settings: &Settings,
    edge: &Edge,
    from: &Module,
    (module, method): (&str, &str),
    result: &mut BoundaryReport,
) {
    if !settings
        .boundaries
        .internal_modules
        .iter()
        .any(|p| Mask::new(p).matches(module))
    {
        return;
    }
    let allowed = settings
        .boundaries
        .allowed
        .iter()
        .filter(|p| match p.rsplit_once('.') {
            Some((module_mask, method_mask)) => {
                Mask::new(module_mask).matches(module) && Mask::new(method_mask).matches(method)
            }
            None => Mask::new(p).matches(module),
        })
        .min();
    result.external_internal.push(ExternalBoundaryCall {
        from: from.key.clone(),
        module: module.to_owned(),
        method: method.to_owned(),
        file: edge.file.clone(),
        line: edge.line,
        test: from.role == ProjectRole::Test,
        exempt: allowed.map(|p| format!("boundaries.allowed: {p}")),
    });
}

/// Collect module facts about overridable modules, method signatures and exports outside the interface.
fn module_facts(snapshot: &Snapshot, metadata: &BTreeSet<(ModuleKey, String)>, result: &mut BoundaryReport) {
    for module in &snapshot.modules {
        if !own_working(module) {
            continue;
        }
        let is_overridable = overridable(module);
        if is_overridable {
            result.overridable_modules.push(module.key.clone());
        }
        let marked = module.methods.iter().any(|m| {
            matches!(
                m.visibility,
                Visibility::Public | Visibility::Internal | Visibility::Private
            )
        });
        for method in &module.methods {
            let entry = BoundaryMethod {
                module: module.key.clone(),
                method: method.name.clone(),
                file: module.path.clone(),
                line: method.name_line,
            };
            if is_overridable && (!method.export || method.kind == MethodKind::Function) {
                result.overridable_shape.push(entry.clone());
            }
            if marked
                && matches!(module.kind, ModuleKind::CommonModule | ModuleKind::ManagerModule)
                && method.export
                && !method.extension_hook
                && matches!(
                    method.visibility,
                    Visibility::Private | Visibility::Other | Visibility::None
                )
                && !metadata.contains(&(module.key.clone(), name::fold(&method.name)))
            {
                result.exports_outside_api.push(entry);
            }
        }
    }
}

/// Use the prepared membership index. The base index uses head names.
pub fn report_with_index(
    snapshot: &Snapshot,
    settings: &Settings,
    components: &ComponentIndex,
) -> BoundaryReport {
    let lookup = Lookup::new(snapshot, components);
    let mut result = BoundaryReport::default();
    let mut metadata = BTreeSet::new();
    // Sort before BoundaryCall drops column information so distinct targets on one line retain source order after
    // serialization.
    let mut edges: Vec<_> = snapshot.edges.iter().collect();
    edges.sort_by(|a, b| (&a.file, a.line, a.col, a).cmp(&(&b.file, b.line, b.col, b)));
    for edge in edges {
        if edge.kind == EdgeKind::Metadata {
            if let Target::Internal { module, method } = &edge.to {
                metadata.insert((module.clone(), name::fold(method)));
            }
        }
        if !matches!(edge.kind, EdgeKind::Call | EdgeKind::ByName) {
            continue;
        }
        let Some(from) = edge.from_module.as_ref().and_then(|key| lookup.modules.get(key)) else {
            continue;
        };
        match &edge.to {
            Target::Internal { module, method } => {
                lookup.internal_call(edge, from, module, method, &mut result);
            }
            Target::External { module, method } => {
                external_call(settings, edge, from, (module, method), &mut result);
            }
        }
    }
    module_facts(snapshot, &metadata, &mut result);
    result.normalize();
    result
}

#[cfg(test)]
#[path = "boundaries_tests.rs"]
mod tests;
