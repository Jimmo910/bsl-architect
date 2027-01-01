//! Findings for new sites, dependencies and methods from DiffResult.
use super::violations::{BaseSide, became};
use super::*;

fn item(
    rule: &str,
    module: &ModuleKey,
    title: &str,
    message: String,
    advice: &str,
    sites: Vec<SiteRef>,
) -> Finding {
    Finding {
        rule: rule.into(),
        module: Some(module.clone()),
        title: title.into(),
        message,
        advice: Some(advice.into()),
        sites,
        ..Default::default()
    }
}

// Boundary data omits columns. Multiplicity distinguishes identical projections.
type CallKey = (ModuleKey, Target, String, u32);

fn call_key(from: &ModuleKey, to: &Target, file: &str, line: u32) -> CallKey {
    let target = match to {
        Target::Internal { module, method } => Target::Internal {
            module: module.clone(),
            method: name::fold(method),
        },
        Target::External { module, method } => Target::External {
            module: name::fold(module),
            method: name::fold(method),
        },
    };
    (from.clone(), target, file.into(), line)
}

fn new_calls<'a, T>(diff: &DiffResult, calls: &'a [T], key: impl Fn(&T) -> CallKey) -> Vec<&'a T> {
    let mut remaining = BTreeMap::<CallKey, usize>::new();
    for edge in diff.sites_added.iter().filter(|e| {
        e.kind == EdgeKind::Call || (e.kind == EdgeKind::ByName && matches!(e.to, Target::External { .. }))
    }) {
        if let Some(from) = &edge.from_module {
            *remaining
                .entry(call_key(from, &edge.to, &edge.file, edge.line))
                .or_default() += 1;
        }
    }
    calls
        .iter()
        .filter(|call| {
            let Some(count) = remaining.get_mut(&key(call)) else {
                return false;
            };
            if *count == 0 {
                return false;
            }
            *count -= 1;
            true
        })
        .collect()
}

fn internal_key(call: &BoundaryCall) -> CallKey {
    call_key(
        &call.from,
        &Target::Internal {
            module: call.to.clone(),
            method: call.method.clone(),
        },
        &call.file,
        call.line,
    )
}

fn push(out: &mut Findings<'_>, item: Finding) {
    // Keep individual sites here because the shared collector merges lines.
    let mut sites = item.sites.clone();
    sites.sort();
    let index = out.items.len();
    out.push(item);
    if let Some(added) = out.items.get_mut(index) {
        added.sites = sites;
    }
}

fn sites(calls: &[&BoundaryCall]) -> Vec<SiteRef> {
    calls
        .iter()
        .map(|c| SiteRef {
            file: c.file.clone(),
            line: c.line,
        })
        .collect()
}

fn method<'a>(
    snapshot: &'a Snapshot,
    module: &ModuleKey,
    method: &str,
    line: Option<u32>,
) -> Option<&'a Method> {
    snapshot
        .modules
        .iter()
        .find(|m| &m.key == module)?
        .methods
        .iter()
        .find(|m| name::eq(&m.name, method) && line.is_none_or(|line| m.name_line == line))
}

fn added(diff: &DiffResult, entry: &BoundaryMethod) -> bool {
    diff.methods_added
        .iter()
        .any(|m| m.module == entry.module && m.line == entry.line && name::eq(&m.method, &entry.method))
}

/// Internal method regions shared by new and existing site messages.
fn private_regions(head: &Snapshot, module: &ModuleKey, method: &str) -> String {
    head.modules
        .iter()
        .find(|m| &m.key == module)
        .and_then(|m| {
            m.methods.iter().find(|candidate| {
                name::eq(&candidate.name, method)
                    && candidate.export
                    && candidate.visibility == Visibility::Private
            })
        })
        .map(|m| {
            m.regions
                .iter()
                .map(|r| inline_code(r))
                .collect::<Vec<_>>()
                .join(" / ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Private".into())
}

/// Boundary and edge key of caller, target module and folded method name.
type EdgeKey = (ModuleKey, ModuleKey, String);

fn edge_key(edge: &Edge) -> Option<EdgeKey> {
    match (&edge.kind, &edge.from_module, &edge.to) {
        (EdgeKind::Call, Some(from), Target::Internal { module, method }) => {
            Some((from.clone(), module.clone(), name::fold(method)))
        }
        _ => None,
    }
}

fn call_edge_key(call: &BoundaryCall) -> EdgeKey {
    (call.from.clone(), call.to.clone(), name::fold(&call.method))
}

fn site_of(edge: &Edge) -> SiteRef {
    SiteRef {
        file: edge.file.clone(),
        line: edge.line,
    }
}

const PRIVATE_BECAME_ONE: &str = "An existing call from another module became a violation in this MR. A caller or callee moved, a module was renamed, or a method region or subsystem membership changed.";
const PRIVATE_BECAME_MANY: &str = "Existing calls from other modules became violations in this MR. A caller or callee moved, a module was renamed, or a method region or subsystem membership changed.";
const OVERRIDABLE_BECAME_ONE: &str = "an existing call to";
const OVERRIDABLE_BECAME_MANY: &str = "existing calls to";
const OVERRIDABLE_BECAME_TAIL_ONE: &str = "from another library became a violation";
const OVERRIDABLE_BECAME_TAIL_MANY: &str = "from other libraries became violations";
const OVERRIDABLE_BECAME_REASON: &str =
    "in this MR because a caller or callee moved or a module was renamed.";

/// Existing sites that became violations, paired with head records and edge locations.
/// Compare head violations with base violations expressed in head names.
fn became_sites<'a>(
    input: &'a RuleInput<'_>,
    side: &BaseSide,
    heads: &BTreeMap<EdgeKey, &'a BoundaryCall>,
    olds: &BTreeSet<EdgeKey>,
) -> Vec<(&'a BoundaryCall, SiteRef)> {
    let Some((base, _)) = input.base else {
        return Vec::new();
    };
    became(
        input.head,
        base,
        side,
        |edge| edge_key(edge).is_some_and(|key| heads.contains_key(&key)),
        |edge| edge_key(edge).is_some_and(|key| olds.contains(&key)),
    )
    .into_iter()
    .filter_map(|h| input.head.edges.get(h))
    .filter_map(|edge| {
        let call = edge_key(edge).and_then(|key| heads.get(&key).copied())?;
        Some((call, site_of(edge)))
    })
    .collect()
}

/// Report one finding per internal method whose existing calls became violations.
fn became_private(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let violates = |call: &&BoundaryCall| !call.test && call.exempt.is_none();
    let mut heads = BTreeMap::<EdgeKey, &BoundaryCall>::new();
    for call in input
        .head_metrics
        .boundaries
        .private_calls
        .iter()
        .filter(violates)
    {
        heads.entry(call_edge_key(call)).or_insert(call);
    }
    if heads.is_empty() || !out.enabled("api-visibility") {
        return;
    }
    let Some(side) = out.base_side(input) else {
        return;
    };
    let olds: BTreeSet<EdgeKey> = side
        .boundaries
        .private_calls
        .iter()
        .filter(violates)
        .map(call_edge_key)
        .collect();
    let mut groups = BTreeMap::<(&ModuleKey, String), (&BoundaryCall, Vec<SiteRef>)>::new();
    for (call, site) in became_sites(input, &side, &heads, &olds) {
        groups
            .entry((&call.to, name::fold(&call.method)))
            .or_insert_with(|| (call, Vec::new()))
            .1
            .push(site);
    }
    for ((module, _), (first, sites)) in groups {
        let tail = if sites.len() == 1 {
            PRIVATE_BECAME_ONE
        } else {
            PRIVATE_BECAME_MANY
        };
        let regions = private_regions(input.head, module, &first.method);
        push(
            out,
            item(
                "api-visibility",
                module,
                "call to an internal method of another module",
                format!(
                    "Internal method {} is in region {regions}. {tail}",
                    inline_code(&out.labels.method(module, &first.method)),
                ),
                "move the method to the public interface or remove these calls.",
                sites,
            ),
        );
    }
}

/// Existing calls from other libraries to overridable modules that became violations.
fn became_overridable(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let mut heads = BTreeMap::<EdgeKey, &BoundaryCall>::new();
    for call in &input.head_metrics.boundaries.overridable_calls {
        heads.entry(call_edge_key(call)).or_insert(call);
    }
    if heads.is_empty() || !out.enabled("overridable-call") {
        return;
    }
    let Some(side) = out.base_side(input) else {
        return;
    };
    let olds: BTreeSet<EdgeKey> = side
        .boundaries
        .overridable_calls
        .iter()
        .map(call_edge_key)
        .collect();
    let mut groups = BTreeMap::<&ModuleKey, Vec<(&BoundaryCall, SiteRef)>>::new();
    for (call, site) in became_sites(input, &side, &heads, &olds) {
        groups.entry(&call.to).or_default().push((call, site));
    }
    for (module, found) in groups {
        let methods = found
            .iter()
            .map(|(call, _)| inline_code(&out.labels.method(module, &call.method)))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let methods = bsla_core::boundaries::short_list(&methods, 3);
        let (noun, tail) = if found.len() == 1 {
            (OVERRIDABLE_BECAME_ONE, OVERRIDABLE_BECAME_TAIL_ONE)
        } else {
            (OVERRIDABLE_BECAME_MANY, OVERRIDABLE_BECAME_TAIL_MANY)
        };
        push(
            out,
            item(
                "overridable-call",
                module,
                "another library calls an overridable module",
                format!(
                    "Only its own library should call an overridable module. Here, {noun} {methods} {tail} {OVERRIDABLE_BECAME_REASON}"
                ),
                "call the public interface of the library and let it call the overridable module.",
                found.into_iter().map(|(_, site)| site).collect(),
            ),
        );
    }
}

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let (Some(diff), Some((base, base_metrics))) = (input.diff, input.base) else {
        return;
    };
    let b = &input.head_metrics.boundaries;
    let mut private: BTreeMap<(&ModuleKey, String), Vec<&BoundaryCall>> = BTreeMap::new();
    for call in new_calls(diff, &b.private_calls, internal_key) {
        if !call.test && call.exempt.is_none() {
            private
                .entry((&call.to, name::fold(&call.method)))
                .or_default()
                .push(call);
        }
    }
    for ((module, _), calls) in private {
        let first = calls[0];
        let regions = private_regions(input.head, module, &first.method);
        push(
            out,
            item(
                "api-visibility",
                module,
                "call to an internal method of another module",
                format!(
                    "Internal method {} is in region {regions}. New calls from other modules:",
                    inline_code(&out.labels.method(module, &first.method)),
                ),
                "move the method to the public interface or remove these calls.",
                sites(&calls),
            ),
        );
    }
    became_private(input, out);
    let dependency_calls = new_calls(diff, &b.overridable_dependencies, internal_key);
    let new_dependencies: BTreeSet<_> = dependency_calls
        .iter()
        .filter(|call| {
            diff.edges_added
                .iter()
                .any(|edge| edge.from == call.from && edge.to == call.to)
        })
        .map(|call| (&call.from, &call.to))
        .collect();
    let mut incoming: BTreeMap<&ModuleKey, Vec<&BoundaryCall>> = BTreeMap::new();
    for call in new_calls(diff, &b.overridable_calls, internal_key) {
        // Prioritize the outgoing rule only for genuinely new dependencies.
        if !out.enabled("overridable-dependency") || !new_dependencies.contains(&(&call.from, &call.to)) {
            incoming.entry(&call.to).or_default().push(call);
        }
    }
    for (module, calls) in incoming {
        let methods = calls
            .iter()
            .map(|c| inline_code(&out.labels.method(module, &c.method)))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let methods = bsla_core::boundaries::short_list(&methods, 3);
        push(
            out,
            item(
                "overridable-call",
                module,
                "another library calls an overridable module",
                format!(
                    "Only its own library should call an overridable module. New calls to {methods} from other libraries:"
                ),
                "call the public interface of the library and let it call the overridable module.",
                sites(&calls),
            ),
        );
    }
    became_overridable(input, out);
    let mut outgoing: BTreeMap<(&ModuleKey, &ModuleKey), Vec<&BoundaryCall>> = BTreeMap::new();
    for call in dependency_calls {
        if new_dependencies.contains(&(&call.from, &call.to)) {
            outgoing.entry((&call.from, &call.to)).or_default().push(call);
        }
    }
    for ((module, target), calls) in outgoing {
        push(
            out,
            item(
                "overridable-dependency",
                module,
                "overridable module gained an unrelated dependency",
                format!(
                    "Overridable module {} now calls {} (line {}).",
                    inline_code(&out.labels.module(module)),
                    inline_code(&out.labels.module(target)),
                    calls[0].line
                ),
                "move the call to the main library and pass the result to the exported procedure.",
                sites(&calls),
            ),
        );
    }
    for entry in &b.overridable_shape {
        let Some(head) = method(input.head, &entry.module, &entry.method, Some(entry.line)) else {
            continue;
        };
        let moved = diff
            .methods_moved
            .iter()
            .any(|m| m.to == entry.module && m.line == entry.line && name::eq(&m.to_method, &entry.method));
        let changed = diff
            .methods_changed
            .iter()
            .filter(|c| {
                c.module == entry.module && c.line == entry.line && name::eq(&c.method, &entry.method)
            })
            .any(|c| {
                method(base, &c.base_module, &c.base_method, Some(c.base_line))
                    .is_some_and(|old| old.export && old.kind == MethodKind::Procedure)
            });
        let base_module = diff
            .modules_renamed
            .iter()
            .find(|p| p.to == entry.module)
            .map_or(&entry.module, |p| &p.from);
        let became_overridable = b.overridable_modules.contains(&entry.module)
            && base.modules.iter().any(|m| &m.key == base_module)
            && !base_metrics.boundaries.overridable_modules.contains(base_module);
        // Check existing shape issues for moves. The base filter in `changed` covers unchanged and renamed declarations.
        let inherited_shape = diff.methods_moved.iter().any(|m| {
            m.to == entry.module
                && m.line == entry.line
                && name::eq(&m.to_method, &entry.method)
                && base_metrics.boundaries.overridable_modules.contains(&m.from)
                && method(base, &m.from, &m.method, Some(m.base_line))
                    .is_some_and(|old| !old.export || old.kind == MethodKind::Function)
        });
        if !inherited_shape && (added(diff, entry) || moved || changed || became_overridable) {
            let shape = if !head.export {
                "a new non-exported method"
            } else {
                "a new exported function"
            };
            push(
                out,
                item(
                    "overridable-shape",
                    &entry.module,
                    "invalid overridable module structure",
                    format!(
                        "The overridable module has {shape} {} (line {}). Only exported procedures are allowed here.",
                        inline_code(&out.labels.method(&entry.module, &entry.method)),
                        entry.line
                    ),
                    "keep the exported procedure and move calculations and internal methods to the main library.",
                    vec![SiteRef {
                        file: entry.file.clone(),
                        line: entry.line,
                    }],
                ),
            );
        }
    }
    // This rule depends only on the target and head masks. Matched calls retain
    // their target, so only new sites can introduce violations.
    let mut external: BTreeMap<String, Vec<&ExternalBoundaryCall>> = BTreeMap::new();
    for call in new_calls(diff, &b.external_internal, |c| {
        call_key(
            &c.from,
            &Target::External {
                module: c.module.clone(),
                method: c.method.clone(),
            },
            &c.file,
            c.line,
        )
    }) {
        if call.exempt.is_some() {
            continue;
        }
        external.entry(name::fold(&call.module)).or_default().push(call);
    }
    for calls in external.values() {
        let first = calls[0];
        push(
            out,
            item(
                "external-internal-api",
                &first.from,
                "call to an internal module of the base configuration",
                format!(
                    "A configuration update can change the interface of internal module {} without warning. New calls to this base configuration module:",
                    inline_code(&out.labels.external_module(&first.module))
                ),
                "use the public interface of the base configuration or agree on an exception in boundaries.allowed.",
                calls
                    .iter()
                    .map(|c| SiteRef {
                        file: c.file.clone(),
                        line: c.line,
                    })
                    .collect(),
            ),
        );
    }
    for entry in &b.exports_outside_api {
        let gained = diff
            .methods_changed
            .iter()
            .filter(|c| {
                c.module == entry.module && c.line == entry.line && name::eq(&c.method, &entry.method)
            })
            .any(|c| {
                method(base, &c.base_module, &c.base_method, Some(c.base_line)).is_some_and(|old| !old.export)
            });
        if added(diff, entry) || gained {
            push(
                out,
                item(
                    "export-outside-api",
                    &entry.module,
                    "new export outside interface regions",
                    format!(
                        "New exported method {} (line {}) falls outside the interface regions of a module with standard regions.",
                        inline_code(&out.labels.method(&entry.module, &entry.method)),
                        entry.line
                    ),
                    "move the method to a public or internal interface region or remove Export.",
                    vec![SiteRef {
                        file: entry.file.clone(),
                        line: entry.line,
                    }],
                ),
            );
        }
    }
    out.check(
        input,
        "api-visibility",
        "No new calls to internal methods of other modules.",
        &["api-visibility"],
        true,
    );
    out.check(
        input,
        "external-internal-api",
        "No new calls to internal modules of the base configuration.",
        &["external-internal-api"],
        !input.settings.boundaries.internal_modules.is_empty()
            && !new_calls(diff, &b.external_internal, |c| {
                call_key(
                    &c.from,
                    &Target::External {
                        module: c.module.clone(),
                        method: c.method.clone(),
                    },
                    &c.file,
                    c.line,
                )
            })
            .iter()
            .any(|c| c.exempt.is_some()),
    );
}

#[cfg(test)]
#[path = "boundaries_tests.rs"]
mod tests;
