//! Identify new violations at existing sites using base violations in head names.
//! Use site pairs from the shared DiffResult produced by bsla-diff.
use super::objects::renamed_objects;
use crate::input::RuleInput;
use bsla_core::*;
use bsla_graph::components::{ComponentIndex, base_side_subsystems, contract_violations_with_index};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Base data for boundary and contract rules, including site matches and violations.
pub(crate) struct BaseSide {
    /// For each head edge, the matching base edge index or `None` for a new site.
    pub(super) partners: Vec<Option<usize>>,
    /// Base boundaries under head settings and subsystem membership in head names.
    pub(super) boundaries: BoundaryReport,
    /// Base violations of head contracts. Empty without contracts or when disabled.
    pub(super) contracts: Vec<ContractViolation>,
}

/// Compute base data once via `Findings::base_side`. Return `None` without diff or base.
pub(super) fn compute(input: &RuleInput<'_>, architecture: bool) -> Option<Rc<BaseSide>> {
    let (base, _) = input.base?;
    let diff = input.diff?;
    let object_renames = renamed_objects(base, input.head, diff);
    let subsystems = base_side_subsystems(base, input.head, &object_renames);
    let index = ComponentIndex::with_subsystems(base, &subsystems);
    let module_renames: BTreeMap<_, _> = diff
        .modules_renamed
        .iter()
        .map(|r| (r.from.clone(), r.to.clone()))
        .collect();
    let contracts = if architecture && input.settings.architecture.has_contracts() {
        contract_violations_with_index(base, &index, &input.settings.architecture, &module_renames)
    } else {
        Vec::new()
    };
    Some(Rc::new(BaseSide {
        partners: bsla_diff::site_partners(base, input.head, diff),
        boundaries: bsla_graph::boundaries::report_with_index(base, input.settings, &index),
        contracts,
    }))
}

/// Return ordered indices of head violations whose matched base sites complied.
/// Exclude unmatched new sites.
pub(super) fn became(
    head: &Snapshot,
    base: &Snapshot,
    side: &BaseSide,
    head_violates: impl Fn(&Edge) -> bool,
    base_violates: impl Fn(&Edge) -> bool,
) -> Vec<usize> {
    head.edges
        .iter()
        .enumerate()
        .filter(|(_, edge)| head_violates(edge))
        .filter_map(|(h, _)| {
            let partner = side.partners.get(h).copied().flatten()?;
            let old = base.edges.get(partner)?;
            (!base_violates(old)).then_some(h)
        })
        .collect()
}
