//! Compact fallback for the shortest comment limits.
use super::footer::footer;
use super::markdown::{
    advice_paragraph, bounded_text, omitted_item, omitted_paragraph, paragraph, warning_item,
};
use super::options::CommentOptions;
use super::verdict::{WARNINGS_HEADING, opening, query_summary};
use bsla_core::{Finding, Report, ReportMode};

// Even very long names and messages must fit the minimum limit.
pub(super) fn compact_comment(
    report: &Report,
    options: &CommentOptions,
    blocks: &[&Finding],
    warnings: &[&Finding],
) -> String {
    let prefix = opening(report, blocks, warnings.len());
    let mut service = footer(report, options, true);
    let mut links_hidden = false;
    let mut text_limit = 240;
    loop {
        let mut result = prefix.clone();
        result.push_str(&query_summary(report));
        if report.mode == ReportMode::Project {
            result.push_str(&family_lines(report, text_limit));
        }
        result.push_str(&block_section(blocks, text_limit));
        result.push_str(&warning_section(warnings, text_limit));
        result.push_str(&service);
        if result.chars().count() > options.max_chars
            && text_limit <= 8
            && !links_hidden
            && options.artifacts_url.is_some()
        {
            service = footer_without_links(report, options);
            links_hidden = true;
            text_limit = 240;
            continue;
        }
        if result.chars().count() <= options.max_chars || text_limit <= 8 {
            return result.trim_end().to_string() + "\n";
        }
        text_limit = (text_limit / 2).max(8);
    }
}

fn family_lines(report: &Report, text_limit: usize) -> String {
    let mut result = String::new();
    for line in crate::summary::families(report).lines() {
        result.push_str(&bounded_text(line, text_limit.min(80)));
        result.push('\n');
    }
    result.push('\n');
    result
}

fn block_section(blocks: &[&Finding], text_limit: usize) -> String {
    let mut result = String::new();
    for f in blocks.iter().take(5) {
        let advice_limit = (text_limit / 3).max(8);
        // Without advice, omit the action line and give its space to the message.
        match f.advice.as_deref() {
            Some(advice) => {
                result.push_str(&paragraph(&bounded_text(&f.message, text_limit)));
                result.push_str(&advice_paragraph(&bounded_text(advice, advice_limit)));
            }
            None => result.push_str(&paragraph(&bounded_text(&f.message, text_limit + advice_limit))),
        }
    }
    if blocks.len() > 5 {
        result.push_str(&omitted_paragraph(blocks.len() - 5));
    }
    result
}

fn warning_section(warnings: &[&Finding], text_limit: usize) -> String {
    if warnings.is_empty() {
        return String::new();
    }
    let mut result = String::from(WARNINGS_HEADING);
    for f in warnings.iter().take(5) {
        result.push_str(&warning_item(&bounded_text(&f.message, text_limit.min(100))));
    }
    if warnings.len() > 5 {
        result.push_str(&omitted_item(warnings.len() - 5));
    }
    result.push('\n');
    result
}

// Replace artifact links with one note to shorten the details section.
fn footer_without_links(report: &Report, options: &CommentOptions) -> String {
    footer(
        report,
        &CommentOptions {
            artifacts_url: None,
            max_chars: options.max_chars,
        },
        true,
    )
    .replace(
        "\n</details>",
        "See the full report for artifact links.\n\n</details>",
    )
}
