use bsla_core::Report;
pub(super) fn summary(report: &Report) -> Vec<String> {
    vec![format!(
        "Dependency cycles: {}.",
        report.head_metrics.cycles.len()
    )]
}
