use bsla_core::Report;
pub(super) fn summary(report: &Report) -> Vec<String> {
    let labels = bsla_core::label::LabelContext::new(&report.head, report.base.as_ref());
    let mut modules: Vec<_> = report.head_metrics.modules.iter().collect();
    modules.sort_by(|a, b| b.ce.cmp(&a.ce).then(a.module.cmp(&b.module)));
    let rows = modules
        .into_iter()
        .map(|m| {
            let label = labels.module(&m.module);
            format!(
                "- {}: Outgoing coupling {}, Incoming coupling {} / {}, Instability {}, Cohesion {}.",
                crate::comment::code(&label),
                m.ce,
                m.ca_files,
                m.ca_sites,
                m.instability
                    .map_or_else(|| "—".into(), |v| bsla_core::boundaries::decimal(v, 2)),
                if m.lcom4 == 0 {
                    "—".into()
                } else {
                    m.lcom4.to_string()
                }
            )
        })
        .collect();
    super::listing("Module metrics:", rows)
}
