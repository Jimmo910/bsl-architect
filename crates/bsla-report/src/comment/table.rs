//! Collapsible Coupling and Cohesion table for affected modules.
use super::build_count::record_build;
use super::comment_names::Names;
use super::markdown::{details, omitted};
use bsla_core::{DeltaRelation, MetricDelta, ModuleKey, ModuleMetrics, Report, Settings, name};

pub(super) fn table(report: &Report, names: &Names<'_>) -> String {
    record_build("table");
    let Some(diff) = &report.diff else {
        return String::new();
    };
    if diff.metric_deltas.is_empty() {
        return String::new();
    }
    let mut deltas: Vec<_> = diff.metric_deltas.iter().collect();
    deltas.sort_by_key(|d| {
        let rank = match d.relation {
            DeltaRelation::Added => 0,
            DeltaRelation::Renamed => 1,
            DeltaRelation::Changed => 2,
            DeltaRelation::Removed => 3,
            DeltaRelation::Neighbor => 4,
        };
        let key = d.head_module.as_ref().or(d.base_module.as_ref());
        (rank, key.map(|k| name::fold(&names.label(k))), key)
    });
    let mut body = String::from(
        "| Module | In MR | Lines | Outgoing coupling | Incoming coupling (modules / sites) | Instability | Cohesion (parts) |\n| --- | --- | ---: | ---: | ---: | ---: | ---: |\n",
    );
    for delta in deltas.iter().take(50) {
        body.push_str(&delta_row(report, delta, names));
    }
    if deltas.len() > 50 {
        body.push_str(&hidden_rows(deltas.len() - 50));
    }
    body.push_str(include_str!("../summary/legend.md"));
    details("Coupling and Cohesion of affected modules", &body)
}

fn hidden_rows(hidden: usize) -> String {
    format!("\n{}\n", omitted(hidden))
}

fn evaluated(value: u32, base: Option<u32>) -> String {
    match base {
        Some(old) if value > old => format!("{value} ↑ worse (was {old})"),
        Some(old) if value < old => format!("{value} ↓ better (was {old})"),
        Some(_) => format!("{value} ="),
        None => value.to_string(),
    }
}

fn delta_row(report: &Report, d: &MetricDelta, names: &Names<'_>) -> String {
    let Some(metric) = d.head.as_ref().or(d.base.as_ref()) else {
        return String::new();
    };
    let Some(key) = d.head_module.as_ref().or(d.base_module.as_ref()) else {
        return String::new();
    };
    let settings = &report.settings.effective;
    let test = names.is_test(key);
    let previous = if matches!(d.relation, DeltaRelation::Added | DeltaRelation::Removed) {
        None
    } else {
        d.base.as_ref()
    };
    let label = module_label(d, key, names);
    let relation = relation_text(&d.relation);
    let size = size_cell(d, metric, previous, size_threshold(settings, test));
    let ce = ce_cell(metric, previous, ce_threshold(settings, test));
    let incoming = incoming_cell(metric, previous);
    let instability = instability_cell(metric, previous);
    let cohesion = cohesion_cell(report, key, metric, previous);
    format!("| {label} | {relation} | {size} | {ce} | {incoming} | {instability} | {cohesion} |\n")
}

fn ce_threshold(settings: &Settings, test: bool) -> u32 {
    if test {
        settings.thresholds_test.ce.unwrap_or(settings.thresholds.ce)
    } else {
        settings.thresholds.ce
    }
}

fn size_threshold(settings: &Settings, test: bool) -> u32 {
    if test {
        settings
            .thresholds_test
            .module_lines
            .unwrap_or(settings.thresholds.module_lines)
    } else {
        settings.thresholds.module_lines
    }
}

fn relation_text(relation: &DeltaRelation) -> &'static str {
    match relation {
        DeltaRelation::Added => "added",
        DeltaRelation::Removed => "removed",
        DeltaRelation::Renamed => "renamed",
        DeltaRelation::Changed => "changed",
        DeltaRelation::Neighbor => "affected",
    }
}

fn module_label(d: &MetricDelta, key: &ModuleKey, names: &Names<'_>) -> String {
    if d.relation == DeltaRelation::Renamed {
        format!(
            "{} → {}",
            d.base_module
                .as_ref()
                .map_or_else(|| "—".into(), |k| names.code(k)),
            names.code(key)
        )
    } else {
        names.code(key)
    }
}

fn ce_cell(metric: &ModuleMetrics, previous: Option<&ModuleMetrics>, threshold: u32) -> String {
    let mark = if threshold == 0 {
        ""
    } else if metric.ce > threshold {
        "🔴 "
    } else if metric.ce > threshold / 2 {
        "🟡 "
    } else {
        "🟢 "
    };
    format!("{mark}{}", evaluated(metric.ce, previous.map(|m| m.ce)))
}

fn cohesion_cell(
    report: &Report,
    key: &ModuleKey,
    metric: &ModuleMetrics,
    previous: Option<&ModuleMetrics>,
) -> String {
    if metric.lcom4 == 0 {
        return "—".into();
    }
    let thresholds = &report.settings.effective.thresholds;
    let module = std::iter::once(&report.head)
        .chain(report.base.iter())
        .flat_map(|s| &s.modules)
        .find(|m| &m.key == key);
    let mark = if module.is_none_or(|m| m.module_vars.is_empty())
        || (thresholds.cohesion_yellow == 0 && thresholds.cohesion_red == 0)
    {
        ""
    } else if thresholds.cohesion_red > 0 && metric.lcom4 >= thresholds.cohesion_red {
        "🔴 "
    } else if thresholds.cohesion_yellow > 0 && metric.lcom4 >= thresholds.cohesion_yellow {
        "🟡 "
    } else {
        "🟢 "
    };
    format!("{mark}{}", evaluated(metric.lcom4, previous.map(|m| m.lcom4)))
}

fn size_cell(
    d: &MetricDelta,
    metric: &ModuleMetrics,
    previous: Option<&ModuleMetrics>,
    threshold: u32,
) -> String {
    if threshold > 0 && (metric.lines > threshold || previous.is_some_and(|m| m.lines > threshold)) {
        format!(
            "{}{}",
            if d.head.is_some() && metric.lines > threshold {
                "🔴 "
            } else {
                ""
            },
            evaluated(metric.lines, previous.map(|m| m.lines))
        )
    } else if let Some(old) = previous.filter(|m| m.lines != metric.lines) {
        format!(
            "{} ({:+})",
            metric.lines,
            i64::from(metric.lines) - i64::from(old.lines)
        )
    } else {
        metric.lines.to_string()
    }
}

fn incoming_cell(metric: &ModuleMetrics, previous: Option<&ModuleMetrics>) -> String {
    format!(
        "{} / {}{}",
        metric.ca_files,
        metric.ca_sites,
        previous
            .filter(|m| (m.ca_files, m.ca_sites) != (metric.ca_files, metric.ca_sites))
            .map_or_else(String::new, |m| format!(" (was {} / {})", m.ca_files, m.ca_sites))
    )
}

fn instability_cell(metric: &ModuleMetrics, previous: Option<&ModuleMetrics>) -> String {
    format!(
        "{}{}",
        decimal(metric.instability),
        previous
            .filter(|m| m.instability != metric.instability)
            .map_or_else(String::new, |m| format!(" (was {})", decimal(m.instability)))
    )
}

fn decimal(value: Option<f64>) -> String {
    value.map_or_else(|| "—".into(), |v| bsla_core::boundaries::decimal(v, 2))
}
