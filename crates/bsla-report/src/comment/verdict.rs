//! Verdict and shared lines for full and compact comments.
use super::markdown::bounded_text;
use super::options::COMMENT_MARKER;
use bsla_core::{Finding, Report, ReportMode, RunMode};

/// Warning list heading.
pub(super) const WARNINGS_HEADING: &str = "🟡 **Worth checking (non-blocking)**\n\n";

/// Marker and verdict on the first line of every comment.
pub(super) fn opening(report: &Report, blocks: &[&Finding], warnings: usize) -> String {
    format!("{COMMENT_MARKER}\n{}\n\n", outcome(report, blocks, warnings))
}

fn outcome(report: &Report, blocks: &[&Finding], warnings: usize) -> String {
    let Some(first) = blocks.first() else {
        return if warnings > 0 {
            format!("🟡 **Safe to merge. Findings to check: {warnings}**")
        } else {
            "🟢 **No findings**".into()
        };
    };
    let title = bounded_text(&first.title, 180);
    let more = if blocks.len() > 1 {
        format!(" and {} more", blocks.len() - 1)
    } else {
        String::new()
    };
    if report.run_mode == RunMode::Block {
        format!("🔴 **Merge blocked: {title}{more}**")
    } else {
        format!("🔴 **Fix required: {title}{more}**\n\nWarning mode allows merging.")
    }
}

pub(super) fn query_summary(report: &Report) -> String {
    if report.mode != ReportMode::Query {
        return String::new();
    }
    report.query.as_ref().map_or_else(String::new, |query| {
        format!(
            "Roots: {}, nodes: {}, sites: {}, depth: {}.\n\n",
            query.roots.len(),
            query.nodes.len(),
            query.sites.len(),
            query.depth
        )
    })
}
