use super::*;

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let base_metrics: BTreeMap<_, _> = input
        .base
        .map(|(_, metrics)| metrics.modules.iter().map(|m| (&m.module, m)).collect())
        .unwrap_or_default();
    for metric in &input.head_metrics.modules {
        let Some(module) = input.head.modules.iter().find(|m| m.key == metric.module) else {
            continue;
        };
        let base_module = previous_module(input, &module.key);
        let previous = base_module.and_then(|module| base_metrics.get(&module.key).copied());
        let mut thresholds = input.settings.thresholds.clone();
        if module.role == ProjectRole::Test {
            let overrides = &input.settings.thresholds_test;
            thresholds.ce = overrides.ce.unwrap_or(thresholds.ce);
            thresholds.module_lines = overrides.module_lines.unwrap_or(thresholds.module_lines);
            thresholds.topics = overrides.topics.unwrap_or(thresholds.topics);
        }
        if metric.topic_source == TopicSource::Regions {
            if input.diff.is_some()
                && base_module.is_some()
                && metric.topic_count > thresholds.topics
                && thresholds.topics != 0
            {
                let count = previous.map_or(0, |m| m.region_topics);
                if metric.topic_count > count {
                    out.metric(
                        "topics",
                        &module.key,
                        "interface area topic count",
                        metric.topic_count,
                        Some(count),
                        thresholds.topics,
                    );
                }
            }
        } else if metric.topic_source != TopicSource::Lcom4
            && previous.is_none_or(|metric| metric.topic_source != TopicSource::Lcom4)
        {
            out.metric(
                "topics",
                &module.key,
                "topic count",
                metric.topic_count,
                previous.map(|m| m.topic_count),
                thresholds.topics,
            );
        }
    }
}
