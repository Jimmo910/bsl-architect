use bsla_core::Report;
pub(super) fn summary(report: &Report) -> Vec<String> {
    vec![format!(
        "Exported methods: {}, without external production calls: {}.",
        report
            .head_metrics
            .modules
            .iter()
            .map(|m| u64::from(m.exports))
            .sum::<u64>(),
        report
            .head_metrics
            .modules
            .iter()
            .map(|m| m.unused_exports.len())
            .sum::<usize>()
    )]
}
