use bsla_core::Report;
pub(super) fn summary(report: &Report) -> Vec<String> {
    vec![format!(
        "Unparsed files: {}, dynamic calls unresolved by static analysis: {}.",
        report.head.unparsed.len(),
        report.head.unresolved.len()
    )]
}
