#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../examples/sample_report.rs"]
#[allow(dead_code)]
mod samples;

mod html_support;

use bsla_core::label::LabelContext;
use bsla_core::{
    Module, ModuleKey, ModuleKind, ModuleMetrics, ProjectRole, Report, ReportMode, Target, UnusedState,
};
use bsla_report::render_html;
use html_support::{embedded, index, page, string_rows};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn page_contains_only_display_data_in_all_modes_without_template_markers() {
    for report in [
        samples::diff_report(),
        samples::project_report(),
        samples::query_report(),
    ] {
        let html = render_html(&report);
        let decoded = page(&html);
        assert_eq!(decoded["mode"], json!(report.mode));
        assert_eq!(decoded["summary"], json!(report.summary));
        assert_eq!(decoded["settings"], json!(report.settings));
        assert_eq!(html.matches("id=\"report\"").count(), 1);
        for marker in [
            "{{STYLE}}",
            "{{SCRIPT}}",
            "{{DATA_SCRIPT}}",
            "{{REPORT}}",
            "{{FOLD}}",
        ] {
            assert!(!html.contains(marker), "Unresolved marker {marker}");
        }
        assert!(html.starts_with("<!doctype html>\n<html lang=\"en\">"));
        assert!(html.ends_with("</body>\n</html>\n"));
    }
}

#[test]
fn object_labels_only_cover_displayed_edges_and_diagnostics() {
    use bsla_core::*;
    let mut r = samples::diff_report();
    let selected = r
        .diff
        .as_ref()
        .unwrap()
        .metric_deltas
        .iter()
        .find_map(|d| d.head_module.clone())
        .unwrap();
    let outside = ModuleKey::new("ERP", "CommonModule.ВнеКарты", None);
    let template = r.head.edges[0].clone();
    let make = |object: &str, to: Target| Edge {
        from_module: None,
        from_method: None,
        from_object: Some(object.into()),
        file: format!("ERP/{object}.mdo"),
        to,
        kind: EdgeKind::Metadata,
        ..template.clone()
    };
    r.head.edges = vec![
        make(
            "Document.Показана",
            Target::Internal {
                module: selected,
                method: "Пуск".into(),
            },
        ),
        make(
            "Document.Скрыта",
            Target::Internal {
                module: outside,
                method: "Пуск".into(),
            },
        ),
        make(
            "Catalog.Диагностика",
            Target::External {
                module: "База".into(),
                method: "Пуск".into(),
            },
        ),
    ];
    r.base.as_mut().unwrap().edges.clear();
    let model = page(&render_html(&r));
    assert_eq!(
        model["labels"]["objects"],
        json!({
            "ERP/Document.Показана.mdo#Document.Показана":"Document.Показана",
            "ERP/Catalog.Диагностика.mdo#Catalog.Диагностика":"Catalog.Диагностика"
        })
    );
}

#[test]
fn component_labels_follow_shared_prefix_rules() {
    use bsla_core::*;
    let key = ComponentKey::new("ERP", "Продажи/Заказы");
    for (projects, collision, expected) in [
        (1, false, "Продажи/Заказы"),
        (2, false, "ERP: Продажи/Заказы"),
        (1, true, "ERP: Продажи/Заказы"),
    ] {
        let mut report = samples::project_report();
        report.head.projects = (0..projects)
            .map(|i| Project {
                name: if i == 0 { "ERP" } else { "Other" }.into(),
                ..Default::default()
            })
            .collect();
        report.head.subsystems = vec![Subsystem {
            project: "ERP".into(),
            path: "Продажи/Заказы".into(),
            ..Default::default()
        }];
        report.base = collision.then(|| Snapshot {
            subsystems: vec![Subsystem {
                project: "Тесты".into(),
                path: "продажи/заказы".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        report.head_metrics.components.components = vec![ComponentMetrics {
            key: key.clone(),
            ..Default::default()
        }];
        let decoded = page(&render_html(&report));
        assert_eq!(decoded["labels"]["components"][&key.0], expected);
        assert_eq!(
            decoded["labels"]["components"][&key.0],
            label::LabelContext::new(&report.head, report.base.as_ref()).component(&key)
        );
    }
}

#[test]
fn removed_call_html_label_uses_explicit_base_target() {
    use bsla_core::*;
    let target = ModuleKey::new("ERP", "CommonModule.Обмен", None);
    let mut report = samples::diff_report();
    report
        .base
        .as_mut()
        .unwrap()
        .modules
        .extend(["ERP", "Тесты"].map(|project| Module {
            key: ModuleKey::new(project, "CommonModule.Обмен", None),
            project: project.into(),
            name: "Обмен".into(),
            owner: "CommonModule.Обмен".into(),
            kind: ModuleKind::CommonModule,
            ..Default::default()
        }));
    report.diff.as_mut().unwrap().removed_calls = vec![RemovedCall {
        kind: RemovedKind::ExportRemoved,
        module: "Обмен".into(),
        target: Some(target.clone()),
        method: "Получить".into(),
        ..Default::default()
    }];
    let decoded = page(&render_html(&report));
    assert_eq!(
        decoded["diff"]["removed_calls"][0]["label"],
        "ERP: Обмен.Получить"
    );
    assert_eq!(decoded["diff"]["removed_calls"][0]["target"], json!(target));
}

#[test]
fn hostile_text_cannot_close_data_script_or_open_html() {
    let mut report = samples::diff_report();
    let attack = "</script><script>alert(1)</script><!--<SCRIPT>\u{2028}\u{2029}&\" {{STYLE}}";
    report.head.modules[0].name = attack.into();
    report.summary.exit_reason = attack.into();
    report.findings.push(bsla_core::Finding {
        rule: "test".into(),
        level: bsla_core::Level::Warn,
        message: attack.into(),
        ..Default::default()
    });
    let html = render_html(&report);
    let data = embedded(&html);
    for bad in ["</script", "<!--", "<SCRIPT>", "\u{2028}", "\u{2029}"] {
        assert!(!data.contains(bad), "Unsafe sequence {bad}");
    }
    assert!(data.contains("\\u003c/script>"));
    assert!(data.contains("\\u2028\\u2029"));
    let decoded = page(&html);
    assert_eq!(decoded["head"]["modules"][0]["name"], attack);
    assert_eq!(decoded["summary"]["exit_reason"], attack);
    assert_eq!(html.matches("<script>").count(), 1);
    assert_eq!(html.matches("</script>").count(), 3);
    assert!(
        data.contains("{{STYLE}}"),
        "Data must not be interpreted as a template"
    );
}

#[test]
fn standalone_page_has_no_remote_resources_or_network_operations() {
    let html = render_html(&samples::diff_report());
    assert_eq!(remote_resources(&html), Vec::<String>::new());
    for attribute in ["@import", "url(", "fetch(", "XMLHttpRequest", "WebSocket"] {
        assert!(!html.contains(attribute), "External resource: {attribute}");
    }
    assert!(html.contains("connect-src 'none'"));
    assert!(html.contains("<style>:root"));
    assert!(html.contains(include_str!("../assets/data.js")));
    assert!(html.contains(include_str!("../assets/map.js")));
}

// Parse tag attributes regardless of spacing around the equals sign.
fn remote_resources(html: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut remaining = html;
    while let Some((_, tail)) = remaining.split_once('<') {
        let mut quote = None;
        let end = tail.char_indices().find_map(|(i, ch)| {
            if quote == Some(ch) {
                quote = None;
            } else if quote.is_none() && matches!(ch, '\'' | '"') {
                quote = Some(ch);
            } else if quote.is_none() && ch == '>' {
                return Some(i);
            }
            None
        });
        let Some(end) = end else { break };
        let tag = &tail[..end];
        remaining = &tail[end + 1..];
        let mut rest = tag.trim_start();
        let name_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let tag_name = &rest[..name_end];
        rest = &rest[name_end..];
        while !rest.trim_start().is_empty() {
            rest = rest.trim_start();
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '=')
                .unwrap_or(rest.len());
            let attribute = &rest[..end];
            rest = rest[end..].trim_start();
            if !rest.starts_with('=') {
                continue;
            }
            rest = rest[1..].trim_start();
            let value;
            if rest.starts_with(['\'', '"']) {
                let delimiter = rest.as_bytes()[0] as char;
                rest = &rest[1..];
                let end = rest.find(delimiter).unwrap_or(rest.len());
                value = &rest[..end];
                rest = rest.get(end + 1..).unwrap_or("");
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                value = &rest[..end];
                rest = &rest[end..];
            }
            if (attribute.eq_ignore_ascii_case("src") || attribute.eq_ignore_ascii_case("href"))
                && (value.starts_with("//")
                    || value.to_ascii_lowercase().starts_with("http:")
                    || value.to_ascii_lowercase().starts_with("https:"))
            {
                found.push(value.into());
            }
        }
        if tag_name.eq_ignore_ascii_case("script") || tag_name.eq_ignore_ascii_case("style") {
            let closing = format!("</{tag_name}");
            if let Some((_, tail)) = remaining.split_once(&closing) {
                remaining = tail;
            }
        }
    }
    found
}

#[test]
fn remote_resource_detection_accepts_html_attribute_case_and_spacing() {
    for attribute in ["SRC =", "src=", "HrEf \n =\t"] {
        for url in [
            "//example.org/map.png",
            "https://example.org/map.png",
            "HTTP://example.org/map.png",
        ] {
            for quote in ["\"", "'", ""] {
                let html = format!("<img {attribute}{quote}{url}{quote}>");
                assert_eq!(remote_resources(&html), vec![url]);
            }
        }
    }
    assert_eq!(
        remote_resources("<img alt='src = https://example.org' src='local.png'><a href='#app'>"),
        Vec::<String>::new()
    );
}

#[test]
fn output_is_byte_deterministic_for_each_mode() {
    for report in [
        samples::diff_report(),
        samples::project_report(),
        samples::query_report(),
    ] {
        assert_eq!(render_html(&report).as_bytes(), render_html(&report).as_bytes());
    }
}

type Modules<'a> = BTreeMap<&'a ModuleKey, &'a Module>;
type Stats<'a> = BTreeMap<&'a ModuleKey, &'a ModuleMetrics>;

#[test]
fn large_example_has_varied_graph_and_metrics_from_definitions() {
    let r = samples::project_report();
    assert_eq!(r.mode, ReportMode::Project);
    assert_eq!(r.head.modules.len(), 1500);
    assert_eq!(r.head.edges.len(), 15000);
    assert_eq!(
        r.head
            .modules
            .iter()
            .filter(|m| m.role == ProjectRole::Test)
            .count(),
        30
    );
    let modules: Modules = r.head.modules.iter().map(|m| (&m.key, m)).collect();
    let stats: Stats = r.head_metrics.modules.iter().map(|s| (&s.module, s)).collect();
    assert_example_is_varied(&r, &stats);
    for m in &r.head.modules {
        assert_module_metrics_follow_definitions(&r, &modules, stats[&m.key], m);
    }
    assert_cycle_sites_follow_edges(&r);
    for e in &r.head.edges {
        let from = modules[e.from_module.as_ref().unwrap()];
        let method = from
            .methods
            .iter()
            .find(|m| Some(&m.name) == e.from_method.as_ref())
            .unwrap();
        assert!((method.line_start..=method.line_end).contains(&e.line));
    }
}

/// Cover a range of Ce values, module kinds, origins, sizes, LCOM4 values and topics.
fn assert_example_is_varied(r: &Report, stats: &Stats) {
    let ce_values: BTreeSet<_> = stats.values().map(|s| s.ce).collect();
    assert_eq!((ce_values.first(), ce_values.last()), (Some(&0), Some(&49)));
    assert_eq!(
        r.head
            .modules
            .iter()
            .map(|m| &m.kind)
            .collect::<BTreeSet<_>>()
            .len(),
        5
    );
    assert_eq!(
        r.head
            .modules
            .iter()
            .map(|m| &m.belonging)
            .collect::<BTreeSet<_>>()
            .len(),
        2
    );
    assert!(r.head.modules.iter().map(|m| m.lines).min().unwrap() < 100);
    assert!(r.head.modules.iter().map(|m| m.lines).max().unwrap() > 2900);
    assert_eq!(
        stats.values().map(|s| s.lcom4).collect::<BTreeSet<_>>(),
        BTreeSet::from([2, 4])
    );
    assert_eq!(
        stats.values().map(|s| s.topic_count).collect::<BTreeSet<_>>(),
        BTreeSet::from([1, 2, 3])
    );
}

/// Recompute Ce, Ca, line counts and unused exports from the sample.
fn assert_module_metrics_follow_definitions(r: &Report, modules: &Modules, s: &ModuleMetrics, m: &Module) {
    let outgoing: Vec<_> = r
        .head
        .edges
        .iter()
        .filter(|e| {
            e.from_module.as_ref() == Some(&m.key)
                && matches!(&e.to,Target::Internal{module,..} if module!=&m.key)
        })
        .collect();
    let targets: BTreeSet<_> = outgoing
        .iter()
        .map(|e| match &e.to {
            Target::Internal { module, .. } => module,
            Target::External { .. } => unreachable!(),
        })
        .collect();
    assert_eq!(
        (s.ce, s.ce_sites),
        (
            u32::try_from(targets.len()).unwrap(),
            u32::try_from(outgoing.len()).unwrap()
        )
    );
    let incoming: Vec<_> = r
        .head
        .edges
        .iter()
        .filter(|e| {
            e.from_module.as_ref() != Some(&m.key)
                && matches!(&e.to,Target::Internal{module,..} if module==&m.key)
        })
        .collect();
    for (test, files, sites) in [
        (false, s.ca_files, s.ca_sites),
        (true, s.ca_test_files, s.ca_test_sites),
    ] {
        let filtered: Vec<_> = incoming
            .iter()
            .filter(|e| (modules[e.from_module.as_ref().unwrap()].role == ProjectRole::Test) == test)
            .collect();
        assert_eq!(sites, u32::try_from(filtered.len()).unwrap());
        assert_eq!(
            files,
            u32::try_from(
                filtered
                    .iter()
                    .map(|e| &e.from_module)
                    .collect::<BTreeSet<_>>()
                    .len()
            )
            .unwrap()
        );
    }
    assert_eq!(s.lines, m.lines);
    let unused: BTreeMap<_, _> = s
        .unused_exports
        .iter()
        .map(|u| (u.method.as_str(), &u.state))
        .collect();
    if m.role == ProjectRole::Production
        && matches!(m.kind, ModuleKind::CommonModule | ModuleKind::ManagerModule)
    {
        assert_eq!(unused.get("НетВызовов"), Some(&&UnusedState::NoCalls));
        assert_eq!(unused.get("ТолькоТесты"), Some(&&UnusedState::TestsOnly));
        assert_eq!(unused.get("ТолькоВнутри"), Some(&&UnusedState::InternalOnly));
    } else {
        assert_eq!(unused.len(), 0);
    }
}

/// Three cycles of three modules. Count the sample edges at each step of each cycle.
fn assert_cycle_sites_follow_edges(r: &Report) {
    assert_eq!(r.head_metrics.cycles.len(), 3);
    for cycle in &r.head_metrics.cycles {
        assert_eq!(cycle.modules.len(), 3);
        assert_eq!(cycle.edges.len(), 3);
        for pair in &cycle.edges {
            assert_eq!(
                pair.sites,
                u32::try_from(
                    r.head
                        .edges
                        .iter()
                        .filter(|e| e.from_module.as_ref() == Some(&pair.from)
                            && matches!(&e.to,Target::Internal{module,..} if module==&pair.to))
                        .count()
                )
                .unwrap()
            );
        }
    }
}

#[test]
fn split_example_has_one_topic_per_destination_including_service_methods() {
    use bsla_core::TopicSource;
    let r = samples::diff_report();
    let split = &r.diff.as_ref().unwrap().modules_split[0];
    let donor = r
        .base_metrics
        .as_ref()
        .unwrap()
        .modules
        .iter()
        .find(|s| s.module == split.from)
        .unwrap();
    assert_eq!(donor.topic_count, 2);
    assert_eq!(donor.topics.len(), 2);
    for destination in &split.into {
        let module = r.head.modules.iter().find(|m| &m.key == destination).unwrap();
        let s = r
            .head_metrics
            .modules
            .iter()
            .find(|s| &s.module == destination)
            .unwrap();
        assert_eq!(s.topic_count, 1);
        assert_eq!(s.topics.len(), 1);
        assert_eq!(s.topics[0].source, TopicSource::Settings);
        assert_eq!(
            s.topics[0].methods,
            module.methods.iter().map(|m| m.name.clone()).collect::<Vec<_>>()
        );
        assert_eq!(
            donor
                .topics
                .iter()
                .find(|t| t.name == destination.0)
                .unwrap()
                .methods,
            s.topics[0].methods
        );
    }
}

#[test]
fn examples_contain_findings_and_consistent_summary() {
    let diff = samples::diff_report();
    let ce = diff.findings.iter().find(|f| f.rule == "ce").unwrap();
    assert_eq!(diff.summary.findings_info, 2);
    assert_eq!(
        diff.findings
            .iter()
            .filter(|f| f.rule == "export-changed")
            .count(),
        2
    );
    assert_eq!(ce.level, bsla_core::Level::Warn);
    assert_eq!((ce.base_value, ce.value), (Some(1), Some(2)));
    assert_eq!(ce.module.as_ref().unwrap().0, "ERP:CommonModule.ПадьЛуг_Заказы");
    let project = samples::project_report();
    assert_eq!(project.findings.len(), 1);
    assert_eq!(project.findings[0].rule, "new-cycle");
    assert_eq!(project.findings[0].level, bsla_core::Level::Warn);
    assert_eq!(project.findings[0].value, Some(3));
    for r in [diff, project] {
        assert_eq!(r.summary.findings_warn, 1);
        assert_eq!(
            r.summary.findings_info as usize,
            r.findings
                .iter()
                .filter(|f| f.level == bsla_core::Level::Info)
                .count()
        );
        assert_eq!(r.summary.findings_block, 0);
        assert_eq!(r.summary.exit_code, 74);
        assert_eq!(r.summary.exit_reason, "Warnings: 1, blocking findings: 0");
    }
}

#[test]
fn split_example_records_export_moves_with_callers_in_both_revisions() {
    let report = samples::diff_report();
    let changes = &report.diff.as_ref().unwrap().exports_changed;
    assert_eq!(changes.len(), 2);
    for (change, method, line) in [
        (&changes[0], "ПолучитьПакет", 514),
        (&changes[1], "ДобавитьОтбор", 520),
    ] {
        assert_eq!(change.module.0, "ERP:CommonModule.ПадьЛуг_Заплаты");
        assert_eq!(change.method, method);
        assert_eq!(change.change, bsla_core::ExportChangeKind::Moved);
        let mut expected = vec![bsla_core::SiteRef {
            file: "ERP/src/CommonModules/ПадьЛуг_Заказы/Module.bsl".into(),
            line,
        }];
        if method == "ПолучитьПакет" {
            expected.push(bsla_core::SiteRef {
                file: "yaxunit/src/CommonModules/ОМ_Заплаты/Module.bsl".into(),
                line: 8,
            });
        }
        assert_eq!(change.callers_base, expected);
        assert_eq!(change.callers_head, expected);
    }
}

#[test]
fn empty_report_renders_without_requiring_modules_or_optional_sections() {
    let mut report = samples::query_report();
    report.head.modules.clear();
    report.head.edges.clear();
    report.head.projects.clear();
    report.head_metrics.modules.clear();
    report.query = None;
    report.mode = ReportMode::Project;
    let html = render_html(&report);
    assert_eq!(page(&html)["head"]["modules"], json!([]));
    assert_eq!(html.matches("{{REPORT}}").count(), 0);
}

#[test]
#[allow(clippy::needless_update)]
fn body_change_counts_include_service_methods_but_exclude_new_and_removed_methods() {
    let mut report = samples::diff_report();
    let key = report
        .head
        .modules
        .iter()
        .find(|m| m.name == "ПадьЛуг_Заказы")
        .unwrap()
        .key
        .clone();
    let before = report
        .base
        .as_mut()
        .unwrap()
        .modules
        .iter_mut()
        .find(|m| m.key == key)
        .unwrap();
    let after = report.head.modules.iter_mut().find(|m| m.key == key).unwrap();
    // The exported and internal methods share a name but have different normalized bodies.
    before.methods[0].export = true;
    after.methods[0].export = true;
    for method in &mut after.methods {
        method.body_hash = "f".repeat(64);
    }
    after.methods[0].name = bsla_core::name::fold(&after.methods[0].name);
    let mut removed = before.methods[0].clone();
    removed.name = "Удалённый".into();
    before.methods.push(removed);
    let mut added = after.methods[0].clone();
    added.name = "Добавленный".into();
    after.methods.push(added);
    report.diff.as_mut().unwrap().methods_changed = after
        .methods
        .iter()
        .take(2)
        .zip(before.methods.iter())
        .map(|(head, base)| bsla_core::MethodChange {
            module: key.clone(),
            method: head.name.clone(),
            base_module: key.clone(),
            base_method: base.name.clone(),
            line: head.name_line,
            base_line: base.name_line,
            ..Default::default()
        })
        .collect();
    assert_eq!(page(&render_html(&report))["diff"]["body_changes"][&key.0], 2);

    after_reset(&mut report, &key);
    assert_eq!(page(&render_html(&report))["diff"]["body_changes"], json!({}));
}

fn after_reset(report: &mut bsla_core::Report, key: &bsla_core::ModuleKey) {
    let before = report
        .base
        .as_ref()
        .unwrap()
        .modules
        .iter()
        .find(|m| &m.key == key)
        .unwrap();
    report
        .head
        .modules
        .iter_mut()
        .find(|m| &m.key == key)
        .unwrap()
        .methods
        .clone_from(&before.methods);
}

#[test]
fn browser_name_folding_is_supplied_by_core_and_keeps_yo_distinct() {
    let mut report = samples::query_report();
    report.head.modules[0].name = "ЁжЕ".into();
    let html = render_html(&report);
    let text = html
        .split_once("<script type=\"application/json\" id=\"name-fold\">")
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    let mapping: std::collections::BTreeMap<String, String> = serde_json::from_str(text).unwrap();
    assert_eq!(mapping["Ё"], "ё");
    assert_eq!(mapping["Е"], "е");
    assert_eq!(mapping["Ж"], "ж");
    assert_eq!(mapping["Ё"], bsla_core::name::fold("Ё"));
    assert_eq!(mapping["ǅ"], bsla_core::name::fold("ǅ"));
    assert_eq!(mapping["İ"], "i\u{307}");
    assert_eq!(mapping.get("꟝"), None);
    // Check the entire Unicode 17.0.0 JSON table, including order and the U+0130 expansion.
    assert_eq!(
        bsla_core::hash::sha256_hex(&[text]),
        "dc0959ee2eb3d4e87bb1dd6233961285c5f04d3b7f5f6456249b5902d1fa4ff5"
    );
}

#[test]
fn project_tables_preserve_display_values_and_fit_four_megabytes() {
    let report = samples::project_report();
    let html = render_html(&report);
    assert!(html.len() <= 4_000_000, "{} bytes", html.len());
    let model = page(&html);
    assert_eq!(model["head"]["modules"].as_array().unwrap().len(), 1500);
    assert_eq!(model["head"]["edges"].as_array().unwrap().len(), 15000);
    assert_eq!(model["head"]["totals"]["modules"], 1500);
    assert_eq!(model["head"]["totals"]["edges"], 15000);
    let labels = LabelContext::new(&report.head, report.base.as_ref());
    assert_module_rows_keep_display_values(&model, &report, &labels);
    let packed: Value = serde_json::from_str(embedded(&html)).unwrap();
    assert_edge_records_are_numeric(&packed);
    assert_metric_rows_keep_display_values(&model, &report, &labels);
    assert_string_table_has_no_duplicates(&packed);
    assert_hidden_fields_are_not_embedded(&packed);
}

/// Compare module fields, keys, names, labels and methods with the report.
fn assert_module_rows_keep_display_values(model: &Value, report: &Report, labels: &LabelContext) {
    for (row, module) in model["head"]["modules"]
        .as_array()
        .unwrap()
        .iter()
        .zip(&report.head.modules)
    {
        assert_eq!(
            row.as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [
                "belonging",
                "common",
                "data_objects",
                "has_state",
                "key",
                "kind",
                "label",
                "methods",
                "name",
                "path",
                "project",
                "role"
            ]
        );
        assert_eq!(row["key"], json!(module.key));
        assert_eq!(row["name"], module.name);
        assert_eq!(row["label"], labels.module(&module.key));
        assert_eq!(row["methods"].as_array().unwrap().len(), module.methods.len());
        for (row, method) in row["methods"].as_array().unwrap().iter().zip(&module.methods) {
            assert_eq!(
                *row,
                json!({"name":method.name,"label":labels.method(&module.key,&method.name),"export":method.export,"line_start":method.line_start,"line_end":method.line_end,"name_line":method.name_line,"regions":method.regions,"visibility":method.visibility,"context":method.context,"parameters":method.parameters,"complexity":method.complexity,"hook":bsla_core::HookState::of(method)})
            );
        }
    }
}

/// Each edge record has eleven numeric fields including its tag.
fn assert_edge_records_are_numeric(packed: &Value) {
    let field = |record: &Value, name: &str| {
        packed["layouts"][index(&record[0])]
            .as_array()
            .unwrap()
            .iter()
            .position(|key| key == name)
            .unwrap()
            + 1
    };
    let head = &packed["data"][field(&packed["data"], "head")];
    for row in head[field(head, "edges")].as_array().unwrap().iter().skip(1) {
        let row = if row[0] == -3 {
            &packed["records"][index(&row[1])]
        } else {
            row
        };
        assert_eq!(row.as_array().unwrap().len(), 11);
        assert!(row.as_array().unwrap().iter().all(Value::is_number));
    }
}

/// Page metrics match the report with internal fields removed and method labels added.
fn assert_metric_rows_keep_display_values(model: &Value, report: &Report, labels: &LabelContext) {
    for (row, stats) in model["head_metrics"]["modules"]
        .as_array()
        .unwrap()
        .iter()
        .zip(&report.head_metrics.modules)
    {
        let mut expected = json!(stats);
        for field in ["ce_sites", "ce_external", "ce_by_name"] {
            expected.as_object_mut().unwrap().remove(field);
        }
        for (row, caller) in expected["callers"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .zip(&stats.callers)
        {
            row["methods_used"] = json!(
                caller
                    .methods_used
                    .iter()
                    .map(|method| labels.method(&stats.module, method))
                    .collect::<Vec<_>>()
            );
        }
        assert_eq!(*row, expected);
    }
}

/// The string table has no duplicates.
fn assert_string_table_has_no_duplicates(packed: &Value) {
    let strings: Vec<_> = string_rows(packed).into_iter().map(|(_, text)| text).collect();
    assert_eq!(
        strings.len(),
        strings
            .iter()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
}

/// Exclude internal report fields from the page field lists.
fn assert_hidden_fields_are_not_embedded(packed: &Value) {
    for field in [
        "body_hash",
        "signature_hash",
        "body_sketch",
        "uuid",
        "params",
        "annotations",
        "module_vars",
        "method_col",
        "method_end_col",
    ] {
        assert!(
            !packed["layouts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row.as_array().unwrap().contains(&json!(field))),
            "Unexpected field {field}"
        );
    }
}
