//! Group findings and suppress those covered by other findings.
use super::group_causes::group_causes;
use super::group_exports::group_exports;
use super::group_unplaced::group_unplaced;
use bsla_core::label::{LabelContext, prose_parts, removed_call_target};
use bsla_core::{
    Compatibility, DiffResult, ExportChange, ExportChangeKind, Finding, RemovedCall, RemovedKind, Report,
    name,
};
use std::collections::BTreeSet;

// Grouping affects presentation only. JSON retains the original findings.
pub(super) fn presentation(report: &Report) -> Vec<Finding> {
    let labels = LabelContext::new(&report.head, report.base.as_ref());
    let result = hide_merged_exports(report, &labels);
    let result = group_exports(report, &labels, result);
    let result = group_causes(report, &labels, result);
    let mut result = group_unplaced(report, &labels, result);
    for finding in &mut result {
        finding.message =
            bsla_core::boundaries::bounded_prose(&finding.message, bsla_core::boundaries::FINDING_TEXT_LIMIT);
    }
    result
}

// If removed-call or api-break already describes an export change,
// hide the duplicate and keep the higher severity.
fn hide_merged_exports(report: &Report, labels: &LabelContext) -> Vec<Finding> {
    let mut result = report.findings.clone();
    let mut hidden = BTreeSet::new();
    for (index, finding) in report.findings.iter().enumerate() {
        if finding.rule != "export-changed" {
            continue;
        }
        let Some(diff) = &report.diff else {
            continue;
        };
        let Some(change) = export_change_of(diff, finding) else {
            continue;
        };
        let target = report.findings.iter().position(|other| {
            other.module == finding.module
                && (absorbs_by_removed_call(report, labels, diff, change, other)
                    || absorbs_by_api_break(change, finding, other))
        });
        if let Some(target) = target {
            result[target].level = result[target].level.clone().max(finding.level.clone());
            hidden.insert(index);
        }
    }
    result
        .into_iter()
        .enumerate()
        .filter_map(|(i, f)| (!hidden.contains(&i)).then_some(f))
        .collect()
}

// First code span in the finding message.
fn first_code(message: &str) -> Option<&str> {
    prose_parts(message)
        .iter()
        .find_map(|(code, part)| code.then_some(*part))
}

// Finding lacks a method field. Match its code span to ExportChange,
// then use diff data and sites to check the removed-call relationship.
fn export_change_of<'a>(diff: &'a DiffResult, finding: &Finding) -> Option<&'a ExportChange> {
    diff.exports_changed.iter().find(|change| {
        finding.module.as_ref() == Some(&change.module)
            && first_code(&finding.message).is_some_and(|full| {
                full.rsplit_once('.')
                    .is_some_and(|(_, method)| name::eq(method, &change.method))
            })
    })
}

fn absorbs_by_removed_call(
    report: &Report,
    labels: &LabelContext,
    diff: &DiffResult,
    change: &ExportChange,
    other: &Finding,
) -> bool {
    other.rule == "removed-call"
        && diff
            .removed_calls
            .iter()
            .any(|call| removed_call_matches(report, labels, change, other, call))
}

fn removed_call_matches(
    report: &Report,
    labels: &LabelContext,
    change: &ExportChange,
    other: &Finding,
    call: &RemovedCall,
) -> bool {
    report
        .base
        .as_ref()
        .and_then(|base| removed_call_target(base, call))
        .as_ref()
        == Some(&change.module)
        && name::eq(&call.method, &change.method)
        && first_code(&other.message).is_some_and(|target| {
            let expected = if call.kind == RemovedKind::Module {
                labels.module(&change.module)
            } else {
                labels.method(&change.module, &change.method)
            };
            name::eq(target, &expected)
        })
        && other
            .sites
            .iter()
            .any(|s| s.file == call.file && s.line == call.line)
}

fn absorbs_by_api_break(change: &ExportChange, finding: &Finding, other: &Finding) -> bool {
    other.rule == "api-break"
        && (breaks_api(change)
            || first_code(&finding.message).is_some_and(|method| {
                prose_parts(&other.message)
                    .iter()
                    .any(|(code, part)| *code && name::eq(part, method))
            }))
}

// Export change that independently breaks external calls.
fn breaks_api(change: &ExportChange) -> bool {
    match change.change {
        ExportChangeKind::Removed | ExportChangeKind::ExportRemoved => {
            change.public && change.callers_head.is_empty()
        }
        ExportChangeKind::Moved => change.public,
        ExportChangeKind::SignatureChanged => {
            change.compatibility == Compatibility::Incompatible
                && (change.public || !change.callers_head.is_empty())
        }
        _ => false,
    }
}
