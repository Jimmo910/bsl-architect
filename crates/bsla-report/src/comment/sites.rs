//! Site lines for findings and inline locations for warnings.
use super::comment_names::Names;
use super::markdown::{bounded_markdown, code, conjunction, omitted_item};
use bsla_core::boundaries::sentence_start;
use bsla_core::{Finding, Report, SiteRef, name};
use std::collections::BTreeMap;

pub(super) fn warning(report: &Report, names: &Names<'_>, finding: &Finding) -> String {
    let mut message = bounded_markdown(&finding.message, 591);
    if !finding.sites.is_empty()
        && !["ce", "unused-export", "dynamic-call", "unparsed-file"].contains(&finding.rule.as_str())
    {
        let places = sites(report, names, &finding.sites);
        let sentence = message.ends_with('.'); // Capitalize the site list after a period.
        message.push(' ');
        let places = places
            .lines()
            .filter_map(|line| line.strip_prefix("- 🔴 ").or_else(|| line.strip_prefix("- ")))
            .collect::<Vec<_>>()
            .join("; ");
        message.push_str(&if sentence { sentence_start(&places) } else { places });
    }
    message
}

/// Sort test sites last and order each group by label.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Place<'a> {
    is_test: bool,
    folded: String,
    line: u32,
    label: String,
    file: &'a String,
    key: Option<&'a bsla_core::ModuleKey>,
}

fn resolve_places<'a>(report: &'a Report, names: &Names<'_>, sites: &'a [SiteRef]) -> Vec<Place<'a>> {
    let mut places: Vec<_> = sites
        .iter()
        .map(|site| {
            let key = std::iter::once(&report.head)
                .chain(report.base.iter())
                .flat_map(|s| &s.modules)
                .find(|m| m.path == site.file)
                .map(|m| &m.key);
            let label = key.map_or_else(|| site.file.clone(), |k| names.label(k));
            Place {
                is_test: key.is_some_and(|k| names.is_test(k)),
                folded: name::fold(&label),
                line: site.line,
                label,
                file: &site.file,
                key,
            }
        })
        .collect();
    places.sort();
    places
}

pub(super) fn sites(report: &Report, names: &Names<'_>, sites: &[SiteRef]) -> String {
    let places = resolve_places(report, names, sites);
    let mut rows = String::new();
    let mut tests: BTreeMap<_, Vec<u32>> = BTreeMap::new();
    for place in places.iter().take(10) {
        if place.is_test {
            tests
                .entry((place.folded.clone(), place.label.clone(), place.key, place.file))
                .or_default()
                .push(place.line);
        } else {
            rows.push_str(&plain_row(&place.label, place.line));
        }
    }
    for ((_, label, _, _), lines) in tests {
        rows.push_str(&test_row(&label, &lines));
    }
    if places.len() > 10 {
        rows.push_str(&omitted_item(places.len() - 10));
    }
    if !rows.is_empty() {
        rows.push('\n');
    }
    rows
}

fn plain_row(label: &str, line: u32) -> String {
    format!("- 🔴 {}, line {line}\n", code(label))
}

fn test_row(label: &str, lines: &[u32]) -> String {
    let line = if lines.len() == 1 {
        format!("line {}", lines[0])
    } else {
        format!(
            "lines {}",
            conjunction(&lines.iter().map(ToString::to_string).collect::<Vec<_>>())
        )
    };
    format!("- 🔴 tests {}, {line}\n", code(label))
}
