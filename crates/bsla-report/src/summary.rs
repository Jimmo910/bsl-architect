//! Register each summary family in the list below.
use bsla_core::{Report, ReportMode, RunMode};
pub use components::coverage_summary;
pub use reference::chain_text as reference_chain_text;
pub use reference::render_chains as render_reference_chains;

/// Return a short summary ending with the exit code and reason.
pub fn render_summary(report: &Report) -> String {
    let mode = match report.mode {
        ReportMode::Project => "entire project",
        ReportMode::Diff => "MR diff",
        ReportMode::Query => "query",
    };
    let run_mode = match report.run_mode {
        RunMode::Warn => "warn",
        RunMode::Block => "block",
    };
    let s = &report.summary;
    let components = components::stderr_summary(report);
    format!(
        "{components}Mode: {mode} ({run_mode})\nModules: {}, methods: {}, edges: {}, cycles: {}\nFindings: info {}, warn {}, block {}\nUnresolved by static analysis: {}, unparsed files: {}, unexplained discrepancies: {}\nExit code: {} - {}\n",
        s.modules,
        s.methods,
        s.edges,
        s.cycles,
        s.findings_info,
        s.findings_warn,
        s.findings_block,
        s.unresolved,
        s.unparsed,
        s.discrepancies_unexplained,
        s.exit_code,
        s.exit_reason.replace(['\r', '\n'], " "),
    )
}

// Add a module under summary and register it in the family list.
macro_rules! register_families {
    ($($family:ident),* $(,)?) => {
        $(mod $family;)*
        const FAMILIES: &[(&str, fn(&Report) -> Vec<String>)] = &[$((stringify!($family), $family::summary)),*];
    };
}
register_families![
    coupling,   // Top ten modules by Outgoing coupling.
    cycles,     // Cycles.
    exports,    // Exports.
    topics,     // Topics.
    parsing,    // Analysis coverage.
    boundaries, // Interface boundaries.
    compat,     // Interceptors.
    signals,    // Combined module metrics.
    reference,  // Reference metrics.
    history,    // Change history.
    components, // Component graph and contracts.
    subsystems, // Subsystem quality.
];

pub(crate) use history::status as history_status;

/// Use consistent bullets, five entries and one remainder line per list.
pub(super) fn listing(title: &str, rows: Vec<String>) -> Vec<String> {
    ranked_listing(title, rows.len(), rows)
}

fn bounded_lines(text: &str) -> String {
    bsla_core::boundaries::bounded_prose(&text.replace(['\r', '\n'], " "), 300)
}

pub(super) fn ranked_listing(title: &str, total: usize, rows: Vec<String>) -> Vec<String> {
    if total == 0 {
        return vec![];
    }
    let mut result = vec![title.to_string()];
    result.extend(
        rows.into_iter()
            .take(5)
            .map(|s| bounded_lines(&format!("- {}", s.strip_prefix("- ").unwrap_or(&s)))),
    );
    if total > 5 {
        result.push(format!(
            "- and {} more{}",
            total - 5,
            bsla_core::boundaries::MAP_REFERENCE
        ));
    }
    result
}

pub(crate) fn families(report: &Report) -> String {
    let mut result = format!(
        "Modules: {}, methods: {}, edges: {}.\n\n",
        report.summary.modules, report.summary.methods, report.summary.edges
    );
    for (_, family) in FAMILIES {
        let rows = family_rows(family(report), 10);
        for row in &rows {
            result.push_str(&bounded_lines(row));
            result.push('\n');
        }
        if !rows.is_empty() {
            result.push('\n');
        }
    }
    result
}

// Only entries consume the shared budget. Exclude headings and remainders.
fn family_rows(rows: Vec<String>, budget: usize) -> Vec<String> {
    let mut order = Vec::new();
    let mut active: Option<usize> = None;
    let mut lists: Vec<(String, Vec<String>, usize)> = Vec::new();
    for row in rows {
        if row.starts_with("- ") {
            if let Some((_, entries, total)) = active.and_then(|i| lists.get_mut(i)) {
                if let Some(tail) = row.strip_prefix("- and ") {
                    *total += tail
                        .split_whitespace()
                        .next()
                        .and_then(|n| n.parse::<usize>().ok())
                        .unwrap_or(0);
                } else if row != "- none" {
                    *total += 1;
                    entries.push(row);
                }
            } else {
                order.push((None, row));
            }
        } else if row.ends_with(':') {
            active = Some(lists.len());
            order.push((active, String::new()));
            lists.push((row, Vec::new(), 0));
        } else {
            active = None;
            order.push((None, row));
        }
    }
    let mut available = budget.max(lists.iter().filter(|(_, entries, _)| !entries.is_empty()).count());
    let mut shown = vec![0; lists.len()];
    // Allocate entries round-robin, keeping continuation lines together.
    loop {
        let mut changed = false;
        for (i, (_, entries, _)) in lists.iter().enumerate() {
            if shown[i] >= entries.len().min(5) {
                continue;
            }
            let cost = 1;
            if cost <= available {
                shown[i] += 1;
                available -= cost;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut result = Vec::new();
    for (index, row) in order {
        let Some(index) = index else {
            result.push(row);
            continue;
        };
        let (title, entries, total) = &lists[index];
        let shown = shown[index];
        if shown == 0 {
            result.push(format!("{title} none"));
        } else {
            result.push(title.clone());
            result.extend(entries.iter().take(shown).cloned());
            if *total > shown {
                result.push(format!(
                    "- and {} more{}",
                    total - shown,
                    bsla_core::boundaries::MAP_REFERENCE
                ));
            }
        }
    }
    result
}

/// Module object placement shared by summary and map.
pub(crate) use subsystems::PlacedObjects;

#[cfg(test)]
mod text_render_tests {
    use super::*;

    #[test]
    fn family_budget_allocates_ten_records_round_robin_without_counting_headings_or_remainders() {
        let mut rows = vec!["Family status.".into()];
        for title in ["A", "B", "C", "D"] {
            rows.extend(listing(
                &format!("{title}:"),
                (0..8).map(|i| format!("{title}{i}")).collect(),
            ));
        }
        assert_eq!(
            family_rows(rows, 10),
            [
                "Family status.",
                "A:",
                "- A0",
                "- A1",
                "- A2",
                "- and 5 more - see the full architecture map",
                "B:",
                "- B0",
                "- B1",
                "- B2",
                "- and 5 more - see the full architecture map",
                "C:",
                "- C0",
                "- C1",
                "- and 6 more - see the full architecture map",
                "D:",
                "- D0",
                "- D1",
                "- and 6 more - see the full architecture map",
            ]
        );
    }

    #[test]
    fn listing_bounds_the_whole_record_including_continuation() {
        let rows = listing(
            "Description:",
            vec![format!("{}\n{}", "words ".repeat(30), "explanation ".repeat(30))],
        );
        assert_eq!(rows.len(), 2);
        assert!(!rows[1].contains('\n'));
        assert!(rows[1].chars().count() <= 300);
        assert!(rows[1].ends_with("... - see the full architecture map"));
    }
}

#[cfg(test)]
mod list_budget_tests {
    use super::*;
    #[test]
    fn twelve_lists_each_keep_one_record_and_fixed_rows_keep_their_positions() {
        let mut rows = vec!["Before lists.".into()];
        let mut expected = rows.clone();
        for i in 0..12 {
            rows.extend(listing(
                &format!("List {i}:"),
                vec![format!("Entry {i}a"), format!("Entry {i}b")],
            ));
            rows.push(format!("After list {i}."));
            expected.extend([
                format!("List {i}:"),
                format!("- Entry {i}a"),
                "- and 1 more - see the full architecture map".into(),
                format!("After list {i}."),
            ]);
        }
        assert_eq!(family_rows(rows, 10), expected);
    }
}
