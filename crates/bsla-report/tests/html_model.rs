#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Page data for comparison scope, origin, queries, labels, history and placement.

#[path = "../examples/sample_report.rs"]
#[allow(dead_code)]
mod samples;

mod html_support;

use bsla_report::render_html;
use html_support::page;
use serde_json::json;

#[test]
fn diff_scope_keeps_both_revisions_and_incident_edges_with_global_totals() {
    use bsla_core::*;
    let mut report = samples::diff_report();
    let selected = report
        .diff
        .as_ref()
        .unwrap()
        .metric_deltas
        .iter()
        .flat_map(|d| [d.base_module.as_ref(), d.head_module.as_ref()])
        .flatten()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let mut outsider = report.head.modules[0].clone();
    outsider.key = ModuleKey("ERP:CommonModule.Посторонний".into());
    outsider.name = "Посторонний".into();
    let mut unrelated = report.head.edges[0].clone();
    unrelated.from_module = Some(outsider.key.clone());
    unrelated.to = Target::Internal {
        module: outsider.key.clone(),
        method: "Пуск".into(),
    };
    let mut incident = unrelated.clone();
    incident.kind = EdgeKind::ByName;
    incident.to = Target::Internal {
        module: selected.first().unwrap().clone(),
        method: "Обработать".into(),
    };
    report.head.modules.push(outsider.clone());
    report.head.edges.extend([unrelated, incident.clone()]);
    let model = page(&render_html(&report));
    for (side, snapshot) in [("head", &report.head), ("base", report.base.as_ref().unwrap())] {
        assert_eq!(
            model[side]["modules"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| m["key"].as_str().unwrap().to_string())
                .collect::<Vec<_>>(),
            snapshot
                .modules
                .iter()
                .filter(|m| selected.contains(&m.key))
                .map(|m| m.key.0.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!(model[side]["totals"]["edges"], snapshot.edges.len());
        assert_eq!(
            model[side]["edges"].as_array().unwrap().len(),
            snapshot
                .edges
                .iter()
                .filter(|e| e.from_module.as_ref().is_some_and(|m| selected.contains(m))
                    || matches!(&e.to,Target::Internal{module,..} if selected.contains(module)))
                .count()
        );
    }
    let rows = model["head"]["edges"].as_array().unwrap();
    let row = rows.last().unwrap().as_array().unwrap();
    assert_eq!(row[0], json!(outsider.key));
    assert_eq!(row[7], incident.line);
    assert_eq!(row[8], "by_name");
    assert_eq!(row[9], json!(incident.source));
    assert_eq!(row.len(), 10);
    assert_eq!(
        model["diff"]["metric_deltas"][0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["base_module", "head_module", "relation"]
    );
}

#[test]
fn provenance_bounds_each_list_but_counts_all_sources_and_discrepancies() {
    use bsla_core::*;
    let mut report = samples::diff_report();
    report.head.edges.clear();
    report.head.unresolved.clear();
    report.head.discrepancies.clear();
    report.head.unparsed.clear();
    for i in 0..305 {
        let mut e = report.base.as_ref().unwrap().edges[0].clone();
        e.source = [EdgeSource::Lsp, EdgeSource::Own, EdgeSource::Both][i % 3].clone();
        e.to = Target::External {
            module: "База".into(),
            method: "Пуск".into(),
        };
        e.line = u32::try_from(i).unwrap() + 1;
        report.head.edges.push(e);
        report.head.unparsed.push(UnparsedFile {
            file: format!("src/{i}.bsl"),
            line: None,
            reason: "Error".into(),
        });
        report.head.unresolved.push(UnresolvedCall {
            kind: UnresolvedKind::Execute,
            module: report.head.modules[0].key.clone(),
            method: None,
            file: format!("src/{i}.bsl"),
            line: 1,
            accessor: None,
            literal_module: None,
        });
        report.head.discrepancies.push(Discrepancy {
            kind: DiscrepancyKind::LspOnly,
            file: format!("src/{i}.bsl"),
            line: 1,
            col: 0,
            target_module: None,
            target_method: None,
            explained: None,
            detail: "Unrecognized".into(),
        });
    }
    let mut explained = report.head.discrepancies[0].clone();
    explained.kind = DiscrepancyKind::SymbolOwnOnly;
    explained.explained = Some("test-collision".into());
    report.head.discrepancies.extend([explained.clone(), explained]);
    let model = page(&render_html(&report));
    let p = &model["head"]["provenance"];
    assert_eq!(p["sources"], json!({"lsp":102,"own":102,"both":101}));
    assert_eq!(p["kinds"], json!({"lsp_only":305,"symbol_own_only":2}));
    assert_eq!(p["explained"], json!({"test-collision":2}));
    for (list, total) in [
        ("discrepancies", "discrepancies_total"),
        ("unresolved", "unresolved_total"),
        ("unparsed", "unparsed_total"),
        ("external", "external_total"),
    ] {
        assert_eq!(p[list].as_array().unwrap().len(), 300);
        assert_eq!(p[total], 305);
    }
    assert_eq!(p["unparsed"][0]["file"], "src/0.bsl");
    assert_eq!(p["unparsed"][299]["file"], "src/299.bsl");
}

#[test]
fn query_embeds_only_traversal_modules_and_sites_and_handles_empty_scope() {
    let mut report = samples::query_report();
    let expected = report.query.as_ref().unwrap();
    let model = page(&render_html(&report));
    assert_eq!(model["query"]["nodes"], json!(expected.nodes));
    assert_eq!(model["query"]["roots"], json!(expected.roots));
    assert_eq!(
        model["query"]["sites"].as_array().unwrap().len(),
        expected.sites.len()
    );
    assert_eq!(model["head"]["edges"], json!([]));
    assert_eq!(model["head_metrics"]["modules"], json!([]));
    assert_eq!(model["head"]["modules"][0].get("methods"), None);
    report.query.as_mut().unwrap().nodes.clear();
    report.query.as_mut().unwrap().roots.clear();
    report.query.as_mut().unwrap().sites.clear();
    let model = page(&render_html(&report));
    assert_eq!(model["head"]["modules"], json!([]));
    assert_eq!(model["head"]["edges"], json!([]));
}

#[test]
fn diagnostic_limit_preserves_zero_and_boundary_counts() {
    use bsla_core::UnparsedFile;
    for count in [0, 299, 300, 301] {
        let mut report = samples::query_report();
        report.head.unparsed = (0..count)
            .map(|i| UnparsedFile {
                file: format!("src/{i}.bsl"),
                line: None,
                reason: "Error".into(),
            })
            .collect();
        let model = page(&render_html(&report));
        assert_eq!(model["head"]["provenance"]["unparsed_total"], count);
        assert_eq!(
            model["head"]["provenance"]["unparsed"].as_array().unwrap().len(),
            count.min(300)
        );
    }
}

#[test]
fn lcom_groups_and_semantic_topics_are_preserved_independently() {
    let report = samples::diff_report();
    let model = page(&render_html(&report));
    let donor = model["base_metrics"]["modules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["module"] == "ERP:CommonModule.ПадьЛуг_Заплаты")
        .unwrap();
    // The sample has three independent methods and two split topics. These measure different things.
    assert_eq!(donor["lcom4"], 3);
    assert_eq!(donor["topic_count"], 2);
    assert_eq!(
        donor["lcom4_groups"],
        json!([["ПолучитьПакет"], ["ДобавитьОтбор"], ["Служебная"]])
    );
    assert_eq!(
        donor["topics"][0]["methods"],
        json!(["ПолучитьПакет", "Служебная"])
    );
    assert_eq!(donor["topics"][1]["methods"], json!(["ДобавитьОтбор"]));
}

#[test]
fn page_labels_use_shared_context_in_all_modes_and_for_endpoints() {
    use bsla_core::*;
    let manager = ModuleKey::new("Рабочий", "Document.Заказ", Some("ManagerModule"));
    let common = ModuleKey::new("Рабочий", "CommonModule.Заплаты", None);
    let modules = [manager.clone(), common.clone()]
        .map(|key| Module {
            name: key.0.clone(),
            key,
            ..Default::default()
        })
        .to_vec();
    let mut base = Snapshot {
        modules: vec![Module {
            key: ModuleKey::new("Тесты", "Document.Заказ", Some("ManagerModule")),
            ..Default::default()
        }],
        ..Default::default()
    };
    base.modules.extend(modules.clone());
    for mode in [ReportMode::Project, ReportMode::Diff, ReportMode::Query] {
        let mut report = samples::diff_report();
        report.mode = mode.clone();
        report.head.modules = modules.clone();
        report.head.edges.clear();
        report.base = Some(base.clone());
        report.head_metrics = GraphMetrics {
            modules: vec![ModuleMetrics {
                module: manager.clone(),
                callees: vec![CalleeUsage {
                    module: common.clone(),
                    sites: 1,
                }],
                callers: vec![CallerUsage {
                    module: common.clone(),
                    methods_used: vec!["Получить".into()],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        report.base_metrics = Some(report.head_metrics.clone());
        report.diff = Some(DiffResult {
            metric_deltas: vec![MetricDelta {
                relation: DeltaRelation::Changed,
                head_module: Some(manager.clone()),
                base_module: Some(manager.clone()),
                head: None,
                base: None,
            }],
            ..Default::default()
        });
        let mut edge = samples::diff_report().head.edges[0].clone();
        edge.from_module = Some(manager.clone());
        edge.to = Target::Internal {
            module: common.clone(),
            method: "Получить".into(),
        };
        report.query = Some(QueryResult {
            reference: vec![],
            masks: vec!["*Заказ*".into()],
            direction: Direction::Both,
            depth: 1,
            roots: vec![QueryNode {
                module: manager.clone(),
                method: None,
                depth: 0,
            }],
            nodes: vec![],
            sites: vec![edge],
        });
        let decoded = page(&render_html(&report));
        let rows: Vec<_> = decoded["head"]["modules"]
            .as_array()
            .unwrap()
            .iter()
            .chain(decoded["head"]["endpoints"].as_array().unwrap())
            .collect();
        let labels: std::collections::BTreeMap<_, _> = rows
            .iter()
            .map(|row| (row["key"].as_str().unwrap(), row["label"].as_str().unwrap()))
            .collect();
        assert_eq!(labels[manager.0.as_str()], "Рабочий: Document.Заказ/Manager");
        assert_eq!(labels[common.0.as_str()], "Заплаты");
        if mode != ReportMode::Query {
            assert_eq!(
                decoded["head_metrics"]["modules"][0]["callers"][0]["methods_used"],
                json!(["Рабочий: Document.Заказ/Manager.Получить"])
            );
        }
        assert_eq!(
            rows.iter().find(|row| row["key"] == manager.0).unwrap()["name"],
            manager.0
        );
        if mode != ReportMode::Project {
            assert_eq!(decoded["head"]["endpoints"][0]["key"], common.0);
        }
    }
}

#[test]
fn prefix_dictionary_preserves_astral_unicode_and_negative_numbers() {
    let mut report = samples::diff_report();
    report.head.modules[0].methods[0].name = "😀ЁжА".into();
    report.head.modules[0].methods[1].name = "😀ЁжБ".into();
    report.summary.exit_code = -17;
    let decoded = page(&render_html(&report));
    assert_eq!(decoded["head"]["modules"][0]["methods"][0]["name"], "😀ЁжА");
    assert_eq!(decoded["head"]["modules"][0]["methods"][1]["name"], "😀ЁжБ");
    assert_eq!(decoded["summary"]["exit_code"], -17);
}

#[test]
fn history_placement_normalizes_object_identity_like_the_summary() {
    use bsla_core::*;
    // Compare projects after NFC normalization and owners after NFC normalization and case folding.
    for (object, project, owner, placed) in [
        (
            "ЙERP:CommonModule.Йод",
            "И\u{306}ERP",
            "CommonModule.и\u{306}ОД",
            true,
        ),
        (
            "И\u{306}ERP:CommonModule.И\u{306}од",
            "ЙERP",
            "CommonModule.Йод",
            true,
        ),
        ("ЙERP:CommonModule.Йод", "йERP", "CommonModule.Йод", false),
        ("ЙERP:CommonModule.Ёлка", "ЙERP", "CommonModule.Елка", false),
    ] {
        let a = ModuleKey::new(project, owner, Some("ManagerModule"));
        let b = ModuleKey::new("ERP", "CommonModule.Вторая", None);
        let mut report = Report {
            mode: ReportMode::Project,
            history: Some(HistoryInfo {
                pairs: vec![ChangePair {
                    a,
                    b,
                    shared: 5,
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        report.head_metrics.components.placements = [object, "ERP:CommonModule.Вторая"]
            .into_iter()
            .map(|object| ObjectPlacement {
                object: object.into(),
                components: vec![ComponentKey::new("ERP", "Компонент")],
                placement: Placement::Placed,
                ..Default::default()
            })
            .collect();
        let data = page(&render_html(&report));
        assert_eq!(
            data["history"]["pairs"][0]["both_placed"],
            json!(placed),
            "{object}"
        );
        let comment = bsla_report::render_comment(
            &report,
            &bsla_report::CommentOptions {
                artifacts_url: None,
                max_chars: 20000,
            },
        );
        assert_eq!(
            comment.contains("Strong module pairs across components:"),
            placed,
            "{comment}"
        );
        assert_eq!(
            comment.contains("Strong module pairs with at least one unplaced object:"),
            !placed,
            "{comment}"
        );
    }
}

#[test]
fn placement_basis_and_part_users_pass_from_typed_report_to_page() {
    use bsla_core::*;
    // Check basis and group_users in rendered HTML, including LabelContext::component labels.
    let mut report = samples::project_report();
    report.head.projects = vec![Project {
        name: "ERP".into(),
        ..Default::default()
    }];
    report.head.subsystems = ["Продажи", "Только/Пользователь", "Второй"]
        .into_iter()
        .map(|path| Subsystem {
            project: "ERP".into(),
            path: path.into(),
            ..Default::default()
        })
        .collect();
    let key = |path: &str| ComponentKey::new("ERP", path);
    let c = &mut report.head_metrics.components;
    c.components = vec![ComponentMetrics {
        key: key("Продажи"),
        groups: vec![
            vec!["ERP:Catalog.А".into(), "ERP:Catalog.Б".into()],
            vec!["ERP:Catalog.В".into(), "ERP:Catalog.Г".into()],
        ],
        group_users: vec![
            vec![GroupUser {
                component: key("только/пользователь"),
                sites: 7,
            }],
            vec![GroupUser {
                component: key("Второй"),
                sites: 2,
            }],
        ],
        ..Default::default()
    }];
    c.unplaced = [
        (HintBasis::Group, PlacementHintKind::Suggested, "Заплаты"),
        (HintBasis::Name, PlacementHintKind::Existing, "ERP:Продажи"),
        (HintBasis::Mutual, PlacementHintKind::Existing, "ERP:Продажи"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (basis, kind, target))| UnplacedObject {
        object: format!("ERP:Catalog.Объект{i}"),
        placement: Placement::None,
        hint: Some(PlacementHint {
            target: target.into(),
            kind,
            sites: 3,
            basis,
        }),
    })
    .collect();
    let decoded = page(&render_html(&report));
    let rows = decoded["components"]["unplaced"].as_array().unwrap();
    // Use serialized snake_case values here.
    assert_eq!(
        rows.iter()
            .map(|r| r["hint"]["basis"].clone())
            .collect::<Vec<_>>(),
        [json!("group"), json!("name"), json!("mutual")]
    );
    let component = &decoded["components"]["components"][0];
    assert_eq!(
        component["group_users"],
        json!([[{"component":"ERP:только/пользователь","sites":7}],[{"component":"ERP:Второй","sites":2}]])
    );
    // Two large parts with different users indicate a split.
    assert_eq!(component["separate_users"], json!(true));
    let labels = label::LabelContext::new(&report.head, None);
    for (path, expected) in [
        ("только/пользователь", "Только/Пользователь"),
        ("Второй", "Второй"),
    ] {
        assert_eq!(decoded["labels"]["components"][&key(path).0], expected);
        assert_eq!(labels.component(&key(path)), expected);
    }
    // A shared label and a user of only one part do not indicate a split.
    report.head_metrics.components.components[0].group_users[1] =
        report.head_metrics.components.components[0].group_users[0].clone();
    let decoded = page(&render_html(&report));
    assert_eq!(
        decoded["components"]["components"][0]["separate_users"],
        json!(false)
    );
}
