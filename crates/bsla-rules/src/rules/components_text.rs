//! Descriptions of the four architecture contract kinds.
use crate::RuleInput;
use bsla_core::{
    ContractViolation,
    label::{LabelContext, inline_code},
};

/// Explain existing sites that became violations separately from new sites.
pub(super) const BECAME_ONE: &str = "An existing call became a violation in this MR because a caller or callee moved or subsystem membership changed.";
pub(super) const BECAME_MANY: &str = "Existing calls became violations in this MR because a caller or callee moved or subsystem membership changed.";

pub(super) fn contract_text(
    input: &RuleInput<'_>,
    v: &ContractViolation,
    labels: &LabelContext,
) -> (String, String) {
    let architecture = &input.settings.architecture;
    let from = inline_code(&labels.module(&v.from));
    let to = inline_code(&labels.module(&v.to));
    let from_group = inline_code(v.from_group.as_deref().unwrap_or_default());
    let to_group = inline_code(v.to_group.as_deref().unwrap_or_default());
    let call = format!("call from {from} to {to}");
    if architecture.layers.iter().any(|c| c.name == v.contract) {
        (
            format!("layers: {from_group} must not call {to_group} ({call})"),
            format!(
                "remove the upward call from {from_group} to {to_group} or move shared logic to a lower layer."
            ),
        )
    } else if architecture.independent.iter().any(|c| c.name == v.contract) {
        (
            format!("independent groups: {from_group} must not call {to_group} ({call})"),
            "remove the dependency between independent groups or extract shared logic into a separate group."
                .into(),
        )
    } else if let Some(contract) = architecture.only_through.iter().find(|c| c.name == v.contract) {
        if contract.modules.is_empty() {
            (
                format!("interface only: {from} calls {to}, but the group has no configured entry point"),
                "remove the external call or specify a group interface module in the contract settings."
                    .into(),
            )
        } else {
            let mut entries: Vec<_> = v
                .entry_modules
                .iter()
                .map(|key| inline_code(&labels.module(key)))
                .collect();
            entries.sort();
            entries.dedup();
            let group = &to_group;
            (
                format!(
                    "interface only: {from} calls {to} directly, bypassing the entry point of group {group}. Allowed entry modules: {}",
                    bsla_core::boundaries::short_list(&entries, 3)
                ),
                "route the call through an allowed group interface module.".into(),
            )
        }
    } else {
        (
            format!("forbidden direction: {from_group} must not call {to_group} ({call})"),
            "remove the forbidden call or reverse the dependency.".into(),
        )
    }
}
