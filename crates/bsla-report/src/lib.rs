#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! JSON report, HTML map and MR comment.

mod comment;
mod html;
mod json;
mod page;
mod required;
mod summary;

pub use comment::{COMMENT_MARKER, CommentOptions, render_comment};
pub use json::{parse_report, render_json, render_json_pretty, schema, validate_report_version, write_json};
pub use required::missing_field as missing_required_report_field;
pub use summary::reference_chain_text;
pub use summary::render_reference_chains;
pub use summary::{coverage_summary as subsystem_coverage_summary, render_summary};

/// Return a standalone HTML map with embedded report data, styles and scripts.
pub fn render_html(report: &bsla_core::Report) -> String {
    html::render(report)
}
