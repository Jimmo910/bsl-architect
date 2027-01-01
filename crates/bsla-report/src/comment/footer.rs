//! Comment details with module changes, discrepancies, settings, versions and artifacts.
use super::markdown::{artifact_url, bounded_text, clip, code, details, text};
use super::options::CommentOptions;
use bsla_core::boundaries::{MAP_REFERENCE, counted_word};
use bsla_core::{Deviation, Report, ReportMode, Snapshot};

pub(super) fn footer(report: &Report, options: &CommentOptions, compact: bool) -> String {
    let mut body = String::new();
    body.push_str(&composition_line(report));
    body.push_str(&discrepancies_line(report));
    body.push_str(&unresolved_line(report));
    body.push_str(&history_block(report, compact));
    body.push_str(&deviations_block(report, compact));
    body.push_str(&tool_line(report, compact));
    body.push_str(&links_line(options));
    details("Details", &body).trim_end().to_string() + "\n"
}

fn composition_line(report: &Report) -> String {
    let Some(diff) = &report.diff else {
        return String::new();
    };
    let counts = [
        ("added", diff.modules_added.len()),
        ("removed", diff.modules_removed.len()),
        ("renamed", diff.modules_renamed.len()),
        ("split", diff.modules_split.len()),
    ];
    let rows: Vec<_> = counts
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(label, n)| format!("{label} {n}"))
        .collect();
    if rows.is_empty() {
        return String::new();
    }
    format!("Module changes: {}.\n", rows.join(", "))
}

fn discrepancies_line(report: &Report) -> String {
    let total = report.head.discrepancies.len();
    let unexplained = report
        .head
        .discrepancies
        .iter()
        .filter(|d| d.explained.is_none())
        .count();
    if total == 0 {
        return String::new();
    }
    let state = if unexplained == 0 {
        "all explained".into()
    } else {
        format!("{unexplained} unexplained")
    };
    format!(
        "Call detection discrepancies between the built-in parser and BSL Language Server: {total}, {state}.\n"
    )
}

fn unresolved_line(report: &Report) -> String {
    let unresolved = report
        .diff
        .as_ref()
        .map_or(report.head.unresolved.len(), |d| d.unresolved_added.len());
    if unresolved == 0 || report.mode == ReportMode::Project {
        return String::new();
    }
    let new = if report.mode == ReportMode::Diff {
        " new"
    } else {
        ""
    };
    format!(
        "Unresolved by static analysis: {unresolved}{new} {}.\n",
        counted_word(unresolved, ["dynamic call", "dynamic calls"])
    )
}

fn history_block(report: &Report, compact: bool) -> String {
    if report.mode == ReportMode::Project || (report.history.is_none() && report.history_note.is_none()) {
        return String::new();
    }
    let history = crate::summary::history_status(report);
    let history = if compact {
        bounded_text(&history, 400)
    } else {
        text(&history)
    };
    format!("{history}\n\n")
}

fn deviations_block(report: &Report, compact: bool) -> String {
    if report.settings.deviations.is_empty() {
        return String::new();
    }
    let mut body = String::from("\nNon-default settings\n\n| Key | Default | Value |\n| --- | --- | --- |\n");
    let mut deviations: Vec<_> = report.settings.deviations.iter().collect();
    deviations.sort();
    let limit = if compact { 3 } else { deviations.len() };
    for d in deviations.iter().take(limit) {
        body.push_str(&deviation_row(d, compact));
    }
    if compact {
        body.push_str(&deviations_remainder(deviations.len()));
    }
    body.push('\n');
    body
}

fn deviation_row(deviation: &Deviation, compact: bool) -> String {
    let (key, default, value) = if compact {
        (
            code(&clip(&deviation.key, 60)),
            bounded_text(&deviation.default, 60),
            bounded_text(&deviation.value, 120),
        )
    } else {
        (
            code(&deviation.key),
            text(&deviation.default),
            text(&deviation.value),
        )
    };
    format!("| {key} | {default} | {value} |\n")
}

fn deviations_remainder(total: usize) -> String {
    format!("\nNon-default settings: {total}{MAP_REFERENCE}.\n")
}

fn tool_line(report: &Report, compact: bool) -> String {
    let sha = |s: &Snapshot| {
        s.revision.sha.as_deref().map_or_else(
            || "unavailable".into(),
            |s| text(&s.chars().take(8).collect::<String>()),
        )
    };
    let revision = report.base.as_ref().map_or_else(
        || format!("revision {}", sha(&report.head)),
        |base| format!("comparison {} → {}", sha(base), sha(&report.head)),
    );
    let version = |value: &str, limit: usize| {
        if compact {
            bounded_text(value, limit)
        } else {
            text(value)
        }
    };
    format!(
        "Analyzer {}, BSL Language Server {}, {revision}.\n",
        version(&report.tool.analyzer_version, 40),
        version(&report.tool.bsl_ls_version, 40)
    )
}

fn links_line(options: &CommentOptions) -> String {
    let Some(url) = &options.artifacts_url else {
        return String::new();
    };
    let html = artifact_url(url, "architecture.html");
    let json = artifact_url(url, "architecture.json");
    let guide = html.split('#').next().unwrap_or(&html).to_string() + "#guide";
    format!("[Architecture map (HTML)]({html}) · [Data (JSON)]({json}) · [Metrics guide]({guide})\n")
}
