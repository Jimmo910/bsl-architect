use bsla_core::*;

#[test]
fn caller_groups_normalize_in_all_report_metric_locations() {
    let key = |name: &str| ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None);
    let group = |methods, callers| {
        let mut group = CallerGroup {
            methods,
            ..Default::default()
        };
        group.callers = callers;
        group
    };
    let groups = vec![
        group(vec!["Я".into()], vec![key("Я")]),
        group(vec!["Б".into(), "А".into()], vec![key("Б"), key("А")]),
        group(vec!["В".into()], vec![key("В")]),
    ];
    let metric = ModuleMetrics {
        module: key("Сервис"),
        caller_groups: groups,
        god: true,
        ..Default::default()
    };
    let graph = GraphMetrics {
        modules: vec![metric.clone()],
        ..Default::default()
    };
    let mut report = Report {
        head_metrics: graph.clone(),
        base_metrics: Some(graph),
        diff: Some(DiffResult {
            metric_deltas: vec![MetricDelta {
                relation: DeltaRelation::Changed,
                base_module: Some(metric.module.clone()),
                head_module: Some(metric.module.clone()),
                base: Some(metric.clone()),
                head: Some(metric),
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    report.normalize();
    let expected = vec![
        group(vec!["А".into(), "Б".into()], vec![key("А"), key("Б")]),
        group(vec!["В".into()], vec![key("В")]),
        group(vec!["Я".into()], vec![key("Я")]),
    ];
    let base = report.base_metrics.as_ref().into_iter().flat_map(|m| &m.modules);
    let deltas = report.diff.as_ref().into_iter().flat_map(|d| &d.metric_deltas);
    for metric in report
        .head_metrics
        .modules
        .iter()
        .chain(base)
        .chain(deltas.flat_map(|d| d.base.iter().chain(&d.head)))
    {
        assert_eq!(metric.caller_groups, expected);
        assert!(metric.god);
    }
}
