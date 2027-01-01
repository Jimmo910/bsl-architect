//! Rendered reports and expected results for the map scenarios.
use super::report::{component, sample};
use super::summary::summary_sample;
use bsla_core::*;
use bsla_report::{CommentOptions, render_comment, render_html};

/// Collect the samples, HTML pages and expectations for Node.js.
pub fn scenario_pages() -> serde_json::Value {
    let full = sample();
    let labels = label::LabelContext::new(&full.head, None);
    let containers = containers_report(&full);
    let mut multi = full.clone();
    multi.head.projects.push(Project {
        name: "Other".into(),
        ..Default::default()
    });
    let (empty, empty_history) = empty_reports(&full);
    let diff = diff_report(&full);
    let paged = paged_report(&full);
    let scope = scope_report(&diff);
    let cycle_html = scope_cycles_html(&scope);
    let summary_report = summary_sample();
    let (counts, summary_links) = counts_report_and_summary_links(&summary_report);
    let (placement, placement_words) = placement_page();
    let (halves, halves_expected) = halves_page();
    let mut no_subsystem = full.clone();
    no_subsystem.findings = vec![no_subsystem_finding(&full)];
    let mut no_subsystem_diff = diff.clone();
    no_subsystem_diff.findings.clone_from(&no_subsystem.findings);
    let mut reference_words = full.clone();
    reference_words.findings = reference_findings(&full);
    let mut reference_words_diff = diff.clone();
    reference_words_diff
        .findings
        .clone_from(&reference_words.findings);
    serde_json::json!({"reference_words":render_html(&reference_words),"reference_words_diff":render_html(&reference_words_diff),
        "placement":render_html(&placement),"placement_words":placement_words,
        "halves":render_html(&halves),"halves_expected":halves_expected,"rounding_cases":rounding_cases(),
        "no_subsystem":render_html(&no_subsystem),"no_subsystem_diff":render_html(&no_subsystem_diff),
        "no_subsystem_message":no_subsystem.findings[0].message,
        "empty_history":render_html(&empty_history),"containers":render_html(&containers),"counts":render_html(&counts),"scope_cycles":cycle_html,"multi":render_html(&multi),"scope":render_html(&scope),"summary":render_html(&summary_report),"summary_links":summary_links,"full":render_html(&full),"empty":render_html(&empty),"diff":render_html(&diff),"paged":render_html(&paged),"labels":{
        "object":labels.object("ERP:Document.Заказ"),"component":labels.component(&ComponentKey::new("ERP","Продажи")),"method":labels.method(&full.head.modules[0].key,"Рассчитать"),
        "module":labels.module(&full.head.modules[0].key)}})
}

/// Sample with two containers.
fn containers_report(full: &Report) -> Report {
    let mut containers = full.clone();
    let mut second = containers.head_metrics.components.containers[0].clone();
    second.key = ComponentKey::new("ERP", "Второе");
    containers.head_metrics.components.containers.push(second);
    containers
}

/// Reports with no modules and either missing or empty history.
fn empty_reports(full: &Report) -> (Report, Report) {
    let mut empty = Report {
        mode: ReportMode::Project,
        history_note: Some("History disabled in settings.".into()),
        ..Default::default()
    };
    empty.head.projects.clone_from(&full.head.projects);
    let mut empty_history = empty.clone();
    empty_history.history = Some(HistoryInfo::default());
    empty_history.history_note = None;
    (empty, empty_history)
}

/// Compare the sample with itself after moving and editing the second method of the first module.
fn diff_report(full: &Report) -> Report {
    let mut diff = full.clone();
    diff.mode = ReportMode::Diff;
    diff.base = Some(full.head.clone());
    diff.base_metrics = Some(full.head_metrics.clone());
    diff.base.as_mut().unwrap().modules[0].methods[1].name_line = 18;
    diff.base.as_mut().unwrap().modules[0].methods[1].complexity = 21;
    diff.base.as_mut().unwrap().modules[0].methods[1].body_hash = "base".into();
    diff.diff = Some(DiffResult {
        modules_changed: vec![full.head.modules[0].key.clone()],
        methods_changed: vec![MethodChange {
            module: full.head.modules[0].key.clone(),
            base_module: full.head.modules[0].key.clone(),
            method: "Рассчитать".into(),
            base_method: "Рассчитать".into(),
            line: 20,
            base_line: 18,
            ..Default::default()
        }],
        metric_deltas: full
            .head
            .modules
            .iter()
            .map(|m| MetricDelta {
                relation: DeltaRelation::Changed,
                base_module: Some(m.key.clone()),
                head_module: Some(m.key.clone()),
                base: None,
                head: None,
            })
            .collect(),
        ..Default::default()
    });
    diff
}

/// Force pagination with 205 unplaced objects, group members and methods.
fn paged_report(full: &Report) -> Report {
    let mut paged = full.clone();
    paged.head_metrics.components.unplaced = (0..205)
        .map(|i| UnplacedObject {
            object: format!("ERP:Catalog.Объект{i:03}"),
            placement: Placement::None,
            ..Default::default()
        })
        .collect();
    paged.head_metrics.components.components[0].groups =
        vec![(0..205).map(|i| format!("ERP:Catalog.Часть{i:03}")).collect()];
    paged.head.modules[0].methods = (0..205)
        .map(|i| Method {
            name: format!("Метод{i:03}"),
            name_line: i + 1,
            line_start: i + 1,
            line_end: i + 1,
            ..Default::default()
        })
        .collect();
    paged
}

/// Change one metric and put a depth chain outside the comparison scope.
fn scope_report(diff: &Report) -> Report {
    let mut scope = diff.clone();
    scope.diff.as_mut().unwrap().metric_deltas.truncate(1);
    scope.head.modules[2].role = ProjectRole::Production;
    scope.head_metrics.modules[0].depth = 2;
    scope.head_metrics.modules[0].depth_next = Some(scope.head.modules[1].key.clone());
    scope.head_metrics.modules[1].depth = 1;
    scope.head_metrics.modules[1].depth_next = Some(scope.head.modules[2].key.clone());
    scope
}

/// Out-of-scope cycle site counts are invisible. Changing them must leave the page intact.
fn scope_cycles_html(scope: &Report) -> String {
    let mut scope_cycles = scope.clone();
    let cycle = Cycle {
        modules: scope.head.modules[1..].iter().map(|m| m.key.clone()).collect(),
        edges: vec![CycleEdge {
            from: scope.head.modules[1].key.clone(),
            to: scope.head.modules[2].key.clone(),
            sites: 6,
        }],
    };
    scope_cycles.head_metrics.cycles = vec![cycle.clone()];
    scope_cycles.base_metrics.as_mut().unwrap().cycles = vec![cycle];
    scope_cycles.head_metrics.modules[0].depth = 1;
    scope_cycles.head_metrics.modules[1].depth_next = None;
    scope_cycles.base_metrics.as_mut().unwrap().modules[0].depth = 1;
    scope_cycles.base_metrics.as_mut().unwrap().modules[0].depth_next =
        Some(scope.head.modules[1].key.clone());
    let cycle_html = render_html(&scope_cycles);
    scope_cycles.head_metrics.cycles[0].edges[0].sites = 99;
    scope_cycles.base_metrics.as_mut().unwrap().cycles[0].edges[0].sites = 101;
    assert_eq!(cycle_html, render_html(&scope_cycles));
    cycle_html
}

/// Exercise singular and plural counts and collect summaries that link to the map.
fn counts_report_and_summary_links(summary_report: &Report) -> (Report, Vec<String>) {
    let mut counts = summary_report.clone();
    counts.history.as_mut().unwrap().modules.truncate(4);
    for (m, n) in counts
        .history
        .as_mut()
        .unwrap()
        .modules
        .iter_mut()
        .zip([1, 2, 5, 11])
    {
        m.commits = n;
        m.tasks = n;
    }
    let comment = render_comment(
        summary_report,
        &CommentOptions {
            artifacts_url: None,
            max_chars: 1_000_000,
        },
    );
    let summary_links = comment
        .split("\n\n")
        .filter(|block| block.contains("architecture map"))
        .map(str::to_owned)
        .collect();
    (counts, summary_links)
}

/// Cover all three hint bases and part users absent from components, containers, suggestions and history pairs.
fn placement_page() -> (Report, serde_json::Value) {
    let mut r = sample();
    let c = &mut r.head_metrics.components;
    c.components[0].group_users = vec![
        vec![
            GroupUser {
                component: component("Учёт"),
                sites: 9,
            },
            GroupUser {
                component: component("Склад"),
                sites: 4,
            },
        ],
        vec![GroupUser {
            component: component("Закупки"),
            sites: 2,
        }],
    ];
    // Two large parts with disjoint user sets.
    c.components[2].groups = vec![
        vec!["ERP:Catalog.А".into(), "ERP:Catalog.Б".into()],
        vec!["ERP:Catalog.В".into(), "ERP:Catalog.Г".into()],
    ];
    c.components[2].group_users = vec![
        vec![GroupUser {
            component: component("Учёт"),
            sites: 3,
        }],
        vec![GroupUser {
            component: component("Закупки"),
            sites: 5,
        }],
    ];
    c.unplaced.push(UnplacedObject {
        object: "ERP:Catalog.Касса".into(),
        placement: Placement::None,
        hint: Some(PlacementHint {
            target: "ERP:Склад".into(),
            kind: PlacementHintKind::Existing,
            sites: 6,
            basis: HintBasis::Mutual,
        }),
    });
    // Read the reason from the text used by no-subsystem findings.
    let labels = label::LabelContext::new(&r.head, None);
    let mut words = serde_json::Map::new();
    for object in &r.head_metrics.components.unplaced {
        if let Some(hint) = &object.hint {
            let text = hint.text("ERP", &labels);
            let basis = serde_json::to_value(hint.basis).unwrap();
            let word = text.rsplit_once(" (").unwrap().1.trim_end_matches(')').to_owned();
            words.insert(basis.as_str().unwrap().into(), serde_json::json!(word));
        }
    }
    // Check all three labels independently.
    assert_eq!(
        serde_json::Value::Object(words.clone()),
        serde_json::json!({"name":"by name","mutual":"by mutual calls","group":"belongs to the suggested group"})
    );
    (r, serde_json::Value::Object(words))
}

/// The map and MR comment must round exact halves identically.
fn halves_page() -> (Report, serde_json::Value) {
    use bsla_core::boundaries::{decimal, percent, ratio_percent};
    let mut r = sample();
    let c = &mut r.head_metrics.components;
    c.coverage.objects = 80;
    c.coverage.objects_in_own = 23;
    c.components[0].share = 0.1225;
    let h = r.history.as_mut().unwrap();
    h.commits_total = 400;
    h.commits_used = 400;
    h.commits_with_task = 351;
    h.component_pairs[0].degree = 0.625;
    let expected = serde_json::json!({
        "coverage": ratio_percent(23, 80),
        "without_task": ratio_percent(49, 400),
        "degree": decimal(0.625, 2),
        "share": percent(0.1225),
    });
    // Round exact halves up.
    assert_eq!(
        expected,
        serde_json::json!({"coverage":"28.8%","without_task":"12.3%","degree":"0.63","share":"12.3%"})
    );
    let comment = render_comment(
        &r,
        &CommentOptions {
            artifacts_url: None,
            max_chars: 1_000_000,
        },
    );
    for (needle, value) in [
        ("in own subsystems 23/80 (", &expected["coverage"]),
        ("Without a task number: 49/400 (", &expected["without_task"]),
        ("strength ", &expected["degree"]),
        ("`Продажи`: ", &expected["share"]),
    ] {
        let text = format!("{needle}{}", value.as_str().unwrap());
        assert!(comment.contains(&text), "{text}\n{comment}");
    }
    (r, expected)
}

/// Compare map formatting with bsla-core over a range of values.
fn rounding_cases() -> serde_json::Value {
    use bsla_core::boundaries::{decimal, percent, ratio_percent};
    let mut cases = vec![];
    for value in [0.625, 1.115, 1.005, 0.285, 0.145, -0.625, -0.004, 0.0, 1.0] {
        cases.push(serde_json::json!(["d", value, 2, decimal(value, 2)]));
        cases.push(serde_json::json!(["d", value, 1, decimal(value, 1)]));
    }
    for k in 0..=4000 {
        let value = f64::from(k) / 4000.0;
        cases.push(serde_json::json!(["d", value, 2, decimal(value, 2)]));
        cases.push(serde_json::json!(["s", value, 0, percent(value)]));
    }
    for k in 0..=1000 {
        let value = f64::from(k) / 10000.0;
        cases.push(serde_json::json!(["s", value, 0, percent(value)]));
    }
    for total in 1..=120_u64 {
        for part in 0..=total {
            cases.push(serde_json::json!(["r", part, total, ratio_percent(part, total)]));
        }
    }
    // A zero denominator yields an em dash without a percent sign in both implementations.
    for part in [0_u64, 5] {
        assert_eq!(ratio_percent(part, 0), "\u{2014}");
        cases.push(serde_json::json!(["r", part, 0, "\u{2014}"]));
    }
    serde_json::json!(cases)
}

/// A no-subsystem finding with an object module and truncated text.
fn no_subsystem_finding(report: &Report) -> Finding {
    let long = format!(
        "New object `Document.Заказ` is outside all subsystems. {}Hint: no clear candidate. Choose a subsystem based on the purpose of the object.",
        "The object calls common modules and receives calls from them. ".repeat(14)
    );
    Finding {
        rule: "no-subsystem".into(),
        level: Level::Warn,
        module: Some(report.head.modules[0].key.clone()),
        title: "Object without a subsystem".into(),
        message: bsla_core::boundaries::bounded_prose(&long, 600),
        ..Default::default()
    }
}

/// Use literal map references in the title, message and advice. Include fallback truncation and intact prose.
pub fn reference_findings(report: &Report) -> Vec<Finding> {
    let module = Some(report.head.modules[0].key.clone());
    vec![
        Finding {
            rule: "unused-export".into(),
            level: Level::Warn,
            module: module.clone(),
            title: "Rules: `А` and 2 more - see the full architecture map".into(),
            message: "New calls: `А`, `Б`, `В` and 7 more - see the full architecture map".into(),
            advice: Some("Check call sites: `А` and 3 more - see the full architecture map".into()),
            ..Default::default()
        },
        Finding {
            rule: "ce".into(),
            level: Level::Warn,
            module,
            title: "Coupling increased".into(),
            message: "New calls: `А`, `Б`; and another word.".into(),
            advice: Some("Check: `А`.".into()),
            ..Default::default()
        },
        no_subsystem_finding(report),
    ]
}
