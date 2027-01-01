//! History rankings with up to ten entries across the family.
use bsla_core::boundaries::{counted_word, decimal, ratio_percent};
use bsla_core::{
    label::{LabelContext, inline_code},
    *,
};
use std::collections::BTreeMap;

/// History window and coverage for the summary and details section.
pub(crate) fn status(report: &Report) -> String {
    bsla_core::boundaries::history_status(report.history.as_ref(), report.history_note.as_deref())
}

pub(super) fn summary(report: &Report) -> Vec<String> {
    let Some(h) = &report.history else {
        return vec![status(report)];
    };
    let labels = LabelContext::new(&report.head, report.base.as_ref());
    let snapshot = report.base.as_ref().unwrap_or(&report.head);
    let lines: BTreeMap<_, _> = snapshot.modules.iter().map(|m| (&m.key, m.lines)).collect();
    let callers: BTreeMap<_, _> = report
        .base_metrics
        .as_ref()
        .unwrap_or(&report.head_metrics)
        .modules
        .iter()
        .map(|m| (&m.module, m.ca_files))
        .collect();
    let mut hot: Vec<_> = h.modules.iter().filter(|m| m.hotspot).collect();
    hot.sort_by(|a, b| {
        (u64::from(b.commits) * u64::from(*lines.get(&b.module).unwrap_or(&0)))
            .cmp(&(u64::from(a.commits) * u64::from(*lines.get(&a.module).unwrap_or(&0))))
            .then(a.module.cmp(&b.module))
    });
    let mut pain: Vec<_> = h.modules.iter().filter(|m| m.pain).collect();
    pain.sort_by(|a, b| {
        (u64::from(b.commits) * u64::from(*callers.get(&b.module).unwrap_or(&0)))
            .cmp(&(u64::from(a.commits) * u64::from(*callers.get(&a.module).unwrap_or(&0))))
            .then(a.module.cmp(&b.module))
    });
    let mut tasks: Vec<_> = h.modules.iter().filter(|m| m.tasks > 0).collect();
    tasks.sort_by(|a, b| b.tasks.cmp(&a.tasks).then(a.module.cmp(&b.module)));
    let list = |title: &str, rows: Vec<String>| {
        let title = format!("{title} ({}):", rows.len());
        super::listing(
            &title,
            if rows.is_empty() {
                vec!["none".into()]
            } else {
                rows
            },
        )
    };
    let module_row = |m: &&ModuleHistory| {
        format!(
            "- {}: {} {}, {} {}, {} {}, Incoming coupling {}.",
            inline_code(&labels.module(&m.module)),
            m.commits,
            counted_word(m.commits as usize, ["change", "changes"]),
            m.tasks,
            counted_word(m.tasks as usize, ["task", "tasks"]),
            lines.get(&m.module).unwrap_or(&0),
            counted_word(*lines.get(&m.module).unwrap_or(&0) as usize, ["line", "lines"]),
            callers.get(&m.module).unwrap_or(&0)
        )
    };
    let hidden: Vec<_> = h
        .pairs
        .iter()
        .filter(|p| !p.same_family && !p.static_link)
        .map(|p| {
            format!(
                "- {} ↔ {}: {} {}, strength {}.",
                inline_code(&labels.module(&p.a)),
                inline_code(&labels.module(&p.b)),
                p.shared,
                counted_word(p.shared as usize, ["shared change", "shared changes"]),
                decimal(p.degree, 2)
            )
        })
        .collect();
    let without = h.commits_used.saturating_sub(h.commits_with_task);
    let mut rows = vec![
        status(report),
        format!(
            "Without a task number: {without}/{} ({}).",
            h.commits_used,
            ratio_percent(u64::from(without), u64::from(h.commits_used))
        ),
    ];
    rows.extend(list("Hotspots", hot.iter().map(module_row).collect()));
    rows.extend(list("Pain zone", pain.iter().map(module_row).collect()));
    rows.extend(list("Strong pairs across families without a static link", hidden));
    if tasks.is_empty() {
        rows.push("None of the commits used for metrics have task numbers.".into());
    } else {
        rows.extend(list(
            "Most distinct tasks",
            tasks.iter().map(module_row).collect(),
        ));
    }
    rows.into_iter()
        .map(|row| row.replace(['\r', '\n'], " "))
        .collect()
}

#[cfg(test)]
mod tests;
