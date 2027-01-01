use bsla_core::{Report, TopicSource};
pub(super) fn summary(report: &Report) -> Vec<String> {
    vec![format!(
        "Modules with assigned topics: {}.",
        report
            .head_metrics
            .modules
            .iter()
            .filter(|m| m.topic_source != TopicSource::Lcom4)
            .count()
    )]
}
