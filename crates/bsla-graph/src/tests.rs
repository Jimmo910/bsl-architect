use crate::*;
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet};

fn method(name: &str, export: bool, line: u32) -> Method {
    Method {
        name: name.into(),
        kind: MethodKind::Procedure,
        export,
        line_start: line,
        line_end: line + 8,
        name_line: line,
        name_col: 10,
        ..Default::default()
    }
}
fn module(name: &str) -> Module {
    Module {
        key: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
        project: "Рабочий".into(),
        role: ProjectRole::Production,
        kind: ModuleKind::CommonModule,
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        path: format!("Рабочий/{name}.bsl"),
        belonging: Belonging::Own,
        lines: 30,
        methods: vec![method("Первый", true, 1), method("Второй", true, 11)],
        ..Default::default()
    }
}
fn test_module(name: &str) -> Module {
    let mut module = module(name);
    module.project = "Тесты".into();
    module.key = ModuleKey::new("Тесты", &module.owner, None);
    module.path = format!("Тесты/{name}.bsl");
    module.role = ProjectRole::Test;
    module
}
pub(crate) fn edge(from: &Module, to: &Module, line: u32) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Own,
        from_module: Some(from.key.clone()),
        from_method: Some("Первый".into()),
        from_object: None,
        to: Target::Internal {
            module: to.key.clone(),
            method: "Первый".into(),
        },
        file: from.path.clone(),
        line,
        col: 0,
        method_line: line,
        method_col: 10,
        method_end_col: 16,
    }
}
fn revision() -> Revision {
    Revision {
        sha: None,
        dirty: false,
        label: "test".into(),
    }
}
fn own(modules: Vec<Module>, edges: Vec<Edge>) -> OwnExtraction {
    OwnExtraction {
        modules,
        edges,
        unresolved: vec![],
        unparsed: vec![],
        rejected: vec![],
        unbound_calls: vec![],
        literal_sites: vec![],
        unclassified_receivers: 0,
        ..Default::default()
    }
}
fn snapshot(modules: Vec<Module>, edges: Vec<Edge>) -> Snapshot {
    Snapshot {
        object_belongings: Default::default(),
        subsystems: vec![],
        revision: revision(),
        projects: vec![],
        modules,
        edges,
        unresolved: vec![],
        unparsed: vec![],
        discrepancies: vec![],
        unclassified_receivers: 0,
    }
}
fn index(to: &Module, sites: Vec<Location>) -> LspIndex {
    LspIndex {
        server_version: "1.1.0-rc.10".into(),
        references: [(format!("{}#пЕРВЫЙ", to.key.0), sites)].into(),
        symbols: BTreeMap::new(),
    }
}
fn location(from: &Module, line: u32, col: u32) -> Location {
    Location {
        file: from.path.clone(),
        line,
        col,
        end_col: col + 6,
    }
}
fn merged(own: OwnExtraction, lsp: &LspIndex) -> Snapshot {
    merge(own, lsp, vec![], revision(), &BTreeSet::new())
}
fn measured(snapshot: &Snapshot) -> GraphMetrics {
    metrics(snapshot, &Settings::default(), &TopicHints::new())
}
fn mm<'a>(metrics: &'a GraphMetrics, module: &Module) -> &'a ModuleMetrics {
    metrics
        .modules
        .iter()
        .find(|item| item.module == module.key)
        .unwrap()
}

#[test]
fn query_callers_reached_body_does_not_match_other_methods() {
    let (a, b, c) = (module("А"), module("Б"), module("В"));
    let mut body = edge(&a, &b, 25);
    body.from_method = None;
    let mut other = edge(&c, &a, 5);
    other.to = Target::Internal {
        module: a.key.clone(),
        method: "Второй".into(),
    };
    let s = snapshot(vec![a.clone(), b.clone(), c], vec![body.clone(), other.clone()]);
    let result = query(&s, &["Б.Первый".into()], Direction::Callers, 2);
    assert_eq!(result.sites, vec![body]);
    assert_eq!(
        result.nodes,
        vec![
            QueryNode {
                module: a.key.clone(),
                method: None,
                depth: 1
            },
            QueryNode {
                module: b.key,
                method: Some("Первый".into()),
                depth: 0
            },
        ]
    );
    // A whole-module root still includes incoming references to all its methods.
    assert_eq!(query(&s, &["А".into()], Direction::Callers, 2).sites, vec![other]);
}

#[test]
fn query_both_unites_separate_directions_and_shortest_depths() {
    let (a, b, c, d, e) = (module("А"), module("Б"), module("В"), module("Г"), module("Д"));
    let (ab, cb, da, ae, ed) = (
        edge(&a, &b, 3),
        edge(&c, &b, 3),
        edge(&d, &a, 3),
        edge(&a, &e, 4),
        edge(&e, &d, 3),
    );
    // Two callers of one target do not form a chain. A direct incoming path and a two-hop outgoing path
    // combine at depth one.
    let s = snapshot(
        vec![a.clone(), b.clone(), c, d.clone(), e.clone()],
        vec![ab.clone(), cb, da.clone(), ae.clone(), ed.clone()],
    );
    let result = query(&s, &["А.Первый".into()], Direction::Both, 2);
    let mut expected_sites = snapshot(vec![], vec![ab, da, ae, ed]);
    expected_sites.normalize();
    assert_eq!(result.sites, expected_sites.edges);
    assert_eq!(
        result.nodes,
        vec![
            QueryNode {
                module: a.key,
                method: Some("Первый".into()),
                depth: 0
            },
            QueryNode {
                module: b.key,
                method: Some("Первый".into()),
                depth: 1
            },
            QueryNode {
                module: d.key,
                method: Some("Первый".into()),
                depth: 1
            },
            QueryNode {
                module: e.key,
                method: Some("Первый".into()),
                depth: 1
            },
        ]
    );
}

#[test]
fn query_matches_full_manager_name_and_its_method_mask() {
    let (mut manager, caller) = (module("Менеджер"), module("Клиент"));
    manager.name = "Document.ЗаказКлиента/ManagerModule".into();
    manager.owner = "Document.ЗаказКлиента".into();
    manager.part = Some("ManagerModule".into());
    manager.kind = ModuleKind::ManagerModule;
    manager.key = ModuleKey::new(&manager.project, &manager.owner, manager.part.as_deref());
    let call = edge(&caller, &manager, 3);
    let s = snapshot(vec![manager.clone(), caller], vec![call.clone()]);
    for (mask, method) in [
        (manager.name.clone(), None),
        (
            "document.ЗаказКлиента/ManagerModule.перв?й".into(),
            Some("Первый".into()),
        ),
    ] {
        let result = query(&s, &[mask], Direction::Callers, 1);
        assert_eq!(
            result.roots,
            vec![QueryNode {
                module: manager.key.clone(),
                method,
                depth: 0
            }]
        );
        assert_eq!(result.sites, vec![call.clone()]);
    }
    assert_eq!(
        query(&s, &[format!("{}.Нет", manager.name)], Direction::Both, 2).roots,
        vec![]
    );
}

#[test]
fn sdp_compares_exact_ratios_when_rounded_values_are_equal() {
    let (a, b) = (module("А"), module("Б"));
    let outgoing: Vec<_> = (0..58).map(|n| module(&format!("Цель{n}"))).collect();
    let incoming: Vec<_> = (0..58).map(|n| module(&format!("Источник{n}"))).collect();
    // Ce(A)=57, Ca(A)=58. The second module has Ce=58, Ca=59. Both instability values round to 0.4957 but
    // 57*117=6669 < 58*115=6670.
    let mut edges = vec![edge(&a, &b, 3)];
    for target in &outgoing {
        edges.push(edge(&b, target, 3));
    }
    for target in &outgoing[..56] {
        edges.push(edge(&a, target, 3));
    }
    for caller in &incoming {
        edges.push(edge(caller, &a, 3));
        edges.push(edge(caller, &b, 4));
    }
    let mut modules = vec![a.clone(), b.clone()];
    modules.extend(outgoing);
    modules.extend(incoming);
    let result = measured(&snapshot(modules, edges));
    assert_eq!((mm(&result, &a).ce, mm(&result, &a).ca_files), (57, 58));
    assert_eq!((mm(&result, &b).ce, mm(&result, &b).ca_files), (58, 59));
    assert_eq!(
        result.sdp_violations,
        vec![SdpViolation {
            from: a.key,
            to: b.key,
            from_instability: 0.4957,
            to_instability: 0.4957,
        }]
    );
}

#[test]
fn merge_ignores_outside_files_and_diagnoses_missing_unparsed_module() {
    let b = module("Б");
    let mut input = own(vec![b.clone()], vec![]);
    input.unparsed.push(UnparsedFile {
        file: "Рабочий/Ошибка.bsl".into(),
        line: Some(1),
        reason: "Parse error".into(),
    });
    let lsp = index(
        &b,
        vec![
            Location {
                file: "tools/Проверка.bsl".into(),
                line: 3,
                col: 10,
                end_col: 16,
            },
            Location {
                file: "Рабочий/Ошибка.bsl".into(),
                line: 3,
                col: 10,
                end_col: 16,
            },
        ],
    );
    let result = merged(input, &lsp);
    assert_eq!(result.edges, vec![]);
    assert_eq!(
        result.discrepancies,
        vec![Discrepancy {
            kind: DiscrepancyKind::LspOnly,
            file: "Рабочий/Ошибка.bsl".into(),
            line: 3,
            col: 10,
            target_module: Some(b.key.0),
            target_method: Some("Первый".into()),
            explained: Some("unparsed-file".into()),
            detail: "Discrepancy in a file with a parse error.".into(),
        }]
    );
    assert_eq!(
        query(&result, &["Б.Первый".into()], Direction::Callers, 1).sites,
        vec![]
    );
}

#[test]
fn merge_unparsed_file_with_retained_module_still_checks_lsp_references() {
    let (a, b) = (module("А"), module("Б"));
    let mut input = own(vec![a.clone(), b.clone()], vec![]);
    input.unparsed.push(UnparsedFile {
        file: a.path.clone(),
        line: Some(20),
        reason: "Error at end of file".into(),
    });
    // The parse error is reported whether or not the module is retained.
    let result = merged(input, &index(&b, vec![location(&a, 5, 10)]));
    let mut expected = edge(&a, &b, 5);
    expected.source = EdgeSource::Lsp;
    expected.form = CallForm::Unrecognized;
    expected.col = 10;
    assert_eq!(result.edges, vec![expected]);
    assert_eq!(
        result.discrepancies,
        vec![Discrepancy {
            kind: DiscrepancyKind::LspOnly,
            file: a.path,
            line: 5,
            col: 10,
            target_module: Some(b.key.0),
            target_method: Some("Первый".into()),
            explained: Some("unparsed-file".into()),
            detail: "Discrepancy in a file with a parse error.".into(),
        }]
    );
}

#[test]
fn merge_unparsed_file_explains_own_edges_and_both_symbol_directions() {
    let (a, b) = (module("А"), module("Б"));
    let mut input = own(vec![a.clone(), b.clone()], vec![edge(&a, &b, 5)]);
    input.unparsed.push(UnparsedFile {
        file: a.path.clone(),
        line: Some(20),
        reason: "Error at end of file".into(),
    });
    let mut lsp = index(&b, vec![]);
    lsp.symbols
        .insert(a.key.0.clone(), vec!["Первый".into(), "Лишний".into()]);
    lsp.symbols.insert(b.key.0.clone(), vec!["Первый".into()]);
    let result = merged(input, &lsp);
    assert_eq!(
        result
            .discrepancies
            .iter()
            .map(|d| (&d.kind, d.file.as_str(), d.explained.as_deref()))
            .collect::<Vec<_>>(),
        vec![
            (
                &DiscrepancyKind::SymbolLspOnly,
                a.path.as_str(),
                Some("unparsed-file")
            ),
            (&DiscrepancyKind::OwnOnly, a.path.as_str(), Some("unparsed-file")),
            (
                &DiscrepancyKind::SymbolOwnOnly,
                a.path.as_str(),
                Some("unparsed-file")
            ),
            (&DiscrepancyKind::SymbolOwnOnly, b.path.as_str(), None),
        ]
    );
    assert_eq!(result.edges, vec![edge(&a, &b, 5)]);
}

#[test]
fn merge_by_name_collision_explains_only_unmatched_test_edges() {
    let (a, t, b) = (module("А"), test_module("Тест"), module("Б"));
    let calls: Vec<_> = [(&a, 3), (&t, 3), (&t, 5)]
        .into_iter()
        .map(|(caller, line)| {
            let mut call = edge(caller, &b, line);
            call.kind = EdgeKind::ByName;
            call.form = CallForm::NotifyDescription;
            call
        })
        .collect();
    let result = merge(
        own(vec![a, t.clone(), b.clone()], calls.clone()),
        &index(&b, vec![location(&t, 5, 12)]),
        vec![],
        revision(),
        &[b.key.0].into(),
    );
    let mut expected = calls;
    expected[2].source = EdgeSource::Both;
    assert_eq!(result.edges, expected);
    assert_eq!(
        result
            .discrepancies
            .iter()
            .map(|d| (d.file.as_str(), d.line, d.explained.as_deref()))
            .collect::<Vec<_>>(),
        vec![(t.path.as_str(), 3, Some("test-collision"))]
    );
}

#[test]
fn merge_deduplicates_lsp_positions_by_literal_range_and_target() {
    let (a, b) = (module("А"), module("Б"));
    let mut input = own(vec![a.clone(), b.clone()], vec![]);
    for col in [9, 30] {
        input.literal_sites.push(LiteralSite {
            file: a.path.clone(),
            line: 5,
            col,
            end_col: col + 16,
            text: "Б.Первый".into(),
        });
    }
    let mut lsp = index(
        &b,
        vec![location(&a, 5, 14), location(&a, 5, 12), location(&a, 5, 32)],
    );
    lsp.references
        .insert(format!("{}#ПЕРВЫЙ", b.key.0), vec![location(&a, 5, 14)]);
    let result = merged(input.clone(), &lsp);
    assert_eq!(
        result
            .edges
            .iter()
            .map(|e| (
                e.kind.clone(),
                e.col,
                e.method_col,
                e.method_end_col,
                e.to.clone()
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                EdgeKind::ByName,
                9,
                9,
                25,
                Target::Internal {
                    module: b.key.clone(),
                    method: "Первый".into()
                }
            ),
            (
                EdgeKind::ByName,
                30,
                30,
                46,
                Target::Internal {
                    module: b.key,
                    method: "Первый".into()
                }
            ),
        ]
    );
    assert_eq!(result.discrepancies, vec![]);
    for locations in lsp.references.values_mut() {
        locations.reverse();
    }
    assert_eq!(merged(input, &lsp), result);
}

#[test]
fn lcom4_topic_name_uses_folded_alphabetical_order_and_export_priority() {
    for exports in [[true, true], [false, false], [false, true]] {
        let mut a = module("А");
        a.methods = vec![method("альфа", exports[0], 1), method("Якорь", exports[1], 11)];
        for method in &mut a.methods {
            method.module_vars_used.push("Состояние".into());
        }
        let result = measured(&snapshot(vec![a.clone()], vec![]));
        assert_eq!(
            mm(&result, &a).topics,
            vec![Topic {
                name: if exports == [false, true] {
                    "Якорь"
                } else {
                    "альфа"
                }
                .into(),
                source: TopicSource::Lcom4,
                methods: vec!["Якорь".into(), "альфа".into()],
            }]
        );
    }
}

#[test]
fn ce_by_name_excludes_self_without_increasing_ce() {
    let a = module("А");
    let mut named = edge(&a, &a, 3);
    named.kind = EdgeKind::ByName;
    named.form = CallForm::NotifyDescription;
    let mut second = named.clone();
    second.line = 4;
    let result = measured(&snapshot(vec![a.clone()], vec![named, second]));
    assert_eq!(
        (
            mm(&result, &a).ce_by_name,
            mm(&result, &a).ce,
            mm(&result, &a).ce_sites
        ),
        (0, 0, 0)
    );
}

#[test]
fn lcom4_by_name_connects_only_methods_of_the_same_module() {
    let (a, b) = (module("А"), module("Б"));
    for form in [CallForm::NotifyDescription, CallForm::NameLiteral] {
        let mut named = edge(&a, &a, 3);
        named.kind = EdgeKind::ByName;
        named.form = form;
        named.to = Target::Internal {
            module: a.key.clone(),
            method: "вТОРОЙ".into(),
        };
        // The handler and source share a component for either reference form.
        let m = measured(&snapshot(vec![a.clone(), b.clone()], vec![named.clone()]));
        assert_eq!(mm(&m, &a).lcom4_groups, vec![vec!["Второй", "Первый"]]);
        assert_eq!((mm(&m, &a).ce_by_name, mm(&m, &a).ce), (0, 0));
        for variant in 0..3 {
            let mut unrelated = named.clone();
            match variant {
                0 => unrelated.from_method = None,
                1 => unrelated.kind = EdgeKind::Metadata,
                _ => {
                    unrelated.to = Target::Internal {
                        module: b.key.clone(),
                        method: "Второй".into(),
                    }
                }
            }
            let m = measured(&snapshot(vec![a.clone(), b.clone()], vec![unrelated]));
            assert_eq!(mm(&m, &a).lcom4_groups, vec![vec!["Второй"], vec!["Первый"]]);
        }
    }
}

#[test]
fn topic_source_without_exports_ignores_private_settings_and_hints() {
    let mut a = module("А");
    for method in &mut a.methods {
        method.export = false;
    }
    let mut settings = Settings::default();
    settings.topics.push(TopicRule {
        name: "Настройка".into(),
        modules: vec!["А".into()],
        methods: vec!["Первый".into()],
    });
    let hints = [(format!("{}#Второй", a.key.0), "Подсказка".into())].into();
    let m = metrics(&snapshot(vec![a.clone()], vec![]), &settings, &hints);
    // No exported topics gives zero and the default Lcom4 source.
    assert_eq!(
        (mm(&m, &a).topic_source.clone(), mm(&m, &a).topic_count),
        (TopicSource::Lcom4, 0)
    );
    assert_eq!(
        mm(&m, &a).topics,
        vec![
            Topic {
                name: "Настройка".into(),
                source: TopicSource::Settings,
                methods: vec!["Первый".into()]
            },
            Topic {
                name: "Подсказка".into(),
                source: TopicSource::Split,
                methods: vec!["Второй".into()]
            },
        ]
    );
}

#[test]
fn merge_matches_token_range_case_and_preserves_expression_start() {
    let (a, b) = (module("А"), module("Б"));
    let mut call = edge(&a, &b, 4);
    call.line = 3; // The module and method names span two lines.
    let lsp = index(&b, vec![location(&a, 4, 12), location(&a, 4, 15)]);
    let result = merged(own(vec![a, b], vec![call.clone()]), &lsp);
    call.source = EdgeSource::Both;
    assert_eq!(result.edges, vec![call]);
    assert_eq!(result.discrepancies, vec![]);
}

#[test]
fn merge_range_end_is_exclusive_and_target_must_match() {
    let (a, b, c) = (module("А"), module("Б"), module("В"));
    let mut lsp = index(&b, vec![location(&a, 4, 16)]);
    lsp.references
        .insert(format!("{}#Первый", c.key.0), vec![location(&a, 4, 12)]);
    let result = merged(own(vec![a.clone(), b.clone(), c], vec![edge(&a, &b, 4)]), &lsp);
    assert_eq!(result.edges.len(), 3);
    assert_eq!(
        result
            .discrepancies
            .iter()
            .filter(|d| d.kind == DiscrepancyKind::LspOnly)
            .count(),
        2
    );
    assert_eq!(
        result
            .discrepancies
            .iter()
            .filter(|d| d.kind == DiscrepancyKind::OwnOnly)
            .count(),
        1
    );
}

#[test]
fn merge_lsp_only_binds_method_and_module_body() {
    let (a, b) = (module("А"), module("Б"));
    let lsp = index(&b, vec![location(&a, 5, 20), location(&a, 30, 0)]);
    let result = merged(own(vec![a.clone(), b.clone()], vec![]), &lsp);
    let mut first = edge(&a, &b, 5);
    first.source = EdgeSource::Lsp;
    first.form = CallForm::Unrecognized;
    first.col = 20;
    first.method_col = 20;
    first.method_end_col = 26;
    let mut body = first.clone();
    body.line = 30;
    body.method_line = 30;
    body.col = 0;
    body.method_col = 0;
    body.method_end_col = 6;
    body.from_method = None;
    assert_eq!(result.edges, vec![first, body]);
    assert_eq!(
        result
            .discrepancies
            .iter()
            .map(|d| (&d.kind, &d.explained))
            .collect::<Vec<_>>(),
        vec![
            (&DiscrepancyKind::LspOnly, &None),
            (&DiscrepancyKind::LspOnly, &None)
        ]
    );
}

#[test]
fn merge_rejections_have_no_edges_and_explain_all_reasons() {
    let (a, b) = (module("А"), module("Б"));
    for (reason, id) in [
        (RejectReason::LocalName, "local-name"),
        (RejectReason::ModuleVar, "local-name"),
        (RejectReason::DeletedBlock, "deleted-block"),
        (RejectReason::DynamicAccessor, "dynamic-accessor"),
    ] {
        let mut input = own(vec![a.clone(), b.clone()], vec![]);
        input.rejected.push(RejectedCandidate {
            file: a.path.clone(),
            method_line: 5,
            method_col: 10,
            receiver: "Б".into(),
            method: "Первый".into(),
            reason,
        });
        // Reject only the token at [10,16).
        for col in [9, 10, 12, 15, 16] {
            let result = merged(input.clone(), &index(&b, vec![location(&a, 5, col)]));
            let inside = (10..16).contains(&col);
            let mut expected = edge(&a, &b, 5);
            expected.source = EdgeSource::Lsp;
            expected.form = CallForm::Unrecognized;
            expected.col = col;
            expected.method_col = col;
            expected.method_end_col = col + 6;
            assert_eq!(result.edges, if inside { vec![] } else { vec![expected] });
            assert_eq!(result.discrepancies.len(), 1);
            assert_eq!(result.discrepancies[0].kind, DiscrepancyKind::LspOnly);
            assert_eq!(result.discrepancies[0].col, col);
            assert_eq!(result.discrepancies[0].explained.as_deref(), inside.then_some(id));
        }
    }
}

#[test]
fn conditional_export_does_not_explain_a_missing_lsp_reference() {
    let (caller, mut target) = (module("Вызовы"), module("Расчёты"));
    for exports in [[true, false], [false, true], [false, false], [true, true]] {
        target.methods = vec![method("Итог", exports[0], 1), method("ИТОГ", exports[1], 11)];
        let mut call = edge(&caller, &target, 3);
        call.to = Target::Internal {
            module: target.key.clone(),
            method: "Итог".into(),
        };
        let result = merged(
            own(vec![caller.clone(), target.clone()], vec![call.clone()]),
            &LspIndex {
                server_version: "recorded".into(),
                references: BTreeMap::from([(format!("{}#Итог", target.key), vec![])]),
                symbols: BTreeMap::from([
                    (caller.key.0.clone(), vec!["Первый".into(), "Второй".into()]),
                    (target.key.0.clone(), vec!["Итог".into()]),
                ]),
            },
        );
        assert_eq!(result.edges, vec![call]);
        assert_eq!(result.unparsed, vec![]);
        assert_eq!(result.discrepancies.len(), 1);
        assert_eq!(result.discrepancies[0].kind, DiscrepancyKind::OwnOnly);
        assert_eq!(result.discrepancies[0].line, 3);
        assert_eq!(
            result.discrepancies[0].explained.as_deref(),
            (!exports.contains(&true)).then_some("non-export-target")
        );
    }
}

#[test]
fn conditional_query_uses_one_canonical_root_for_both_branches() {
    let (mut caller, target) = (module("Расчёты"), module("Сервис"));
    caller.methods = vec![method("Итог", true, 1), method("ИТОГ", true, 11)];
    let calls: Vec<_> = [("Итог", 3), ("ИТОГ", 13)]
        .into_iter()
        .map(|(name, line)| {
            let mut call = edge(&caller, &target, line);
            call.from_method = Some(name.into());
            call
        })
        .collect();
    let snapshot = snapshot(vec![caller.clone(), target.clone()], calls.clone());
    for mask in ["Расчёты.Итог", "расчёты.ИТОГ", "Расчёты.И*"] {
        let result = query(&snapshot, &[mask.into()], Direction::Callees, 1);
        assert_eq!(
            result.roots,
            vec![QueryNode {
                module: caller.key.clone(),
                method: Some("Итог".into()),
                depth: 0
            }]
        );
        assert_eq!(
            result.nodes,
            vec![
                QueryNode {
                    module: caller.key.clone(),
                    method: Some("Итог".into()),
                    depth: 0
                },
                QueryNode {
                    module: target.key.clone(),
                    method: Some("Первый".into()),
                    depth: 1
                },
            ]
        );
        assert_eq!(result.sites, calls);
    }
}

#[test]
fn merge_own_only_explanations_and_bare_internal_call() {
    let (a, mut b) = (module("А"), module("Б"));
    let empty = index(&b, vec![]);
    for (form, kind, export, same, start, explanation) in [
        (
            CallForm::GlobalUnqualified,
            ModuleKind::CommonModule,
            true,
            false,
            0,
            Some("global-unqualified"),
        ),
        (
            CallForm::Internal,
            ModuleKind::CommonModule,
            true,
            true,
            0,
            Some("this-object"),
        ),
        (CallForm::Internal, ModuleKind::CommonModule, true, true, 10, None),
        // non-export-target applies only across modules.
        (
            CallForm::Internal,
            ModuleKind::CommonModule,
            false,
            true,
            10,
            None,
        ),
        (
            CallForm::CommonModule,
            ModuleKind::CommonModule,
            false,
            false,
            0,
            Some("non-export-target"),
        ),
        (
            CallForm::CommonModule,
            ModuleKind::ObjectModule,
            true,
            false,
            0,
            Some("object-form-module"),
        ),
        (
            CallForm::CommonModule,
            ModuleKind::FormModule,
            true,
            false,
            0,
            Some("object-form-module"),
        ),
        (
            CallForm::CommonModule,
            ModuleKind::CommandModule,
            true,
            false,
            0,
            Some("object-form-module"),
        ),
        (
            CallForm::CommonModule,
            ModuleKind::CommonModule,
            true,
            false,
            0,
            None,
        ),
    ] {
        b.kind = kind;
        b.methods[0].export = export;
        let mut call = edge(if same { &b } else { &a }, &b, 5);
        call.form = form;
        call.col = start;
        let result = merged(own(vec![a.clone(), b.clone()], vec![call.clone()]), &empty);
        assert_eq!(result.edges, vec![call]);
        assert_eq!(result.discrepancies.len(), 1);
        assert_eq!(result.discrepancies[0].explained.as_deref(), explanation);
    }
}

#[test]
fn merge_test_collision_does_not_explain_production() {
    let (a, t, b) = (module("А"), test_module("Тест"), module("Б"));
    let result = merge(
        own(
            vec![a.clone(), t.clone(), b.clone()],
            vec![edge(&a, &b, 5), edge(&t, &b, 5)],
        ),
        &index(&b, vec![]),
        vec![],
        revision(),
        &[b.key.0.clone()].into(),
    );
    assert_eq!(
        result
            .discrepancies
            .iter()
            .map(|d| (d.file.as_str(), d.explained.as_deref()))
            .collect::<Vec<_>>(),
        vec![(a.path.as_str(), None), (t.path.as_str(), Some("test-collision"))]
    );
}

#[test]
fn merge_literal_requires_text_matching_the_target_and_start_inside_range() {
    let (a, b, c) = (module("А"), module("Б"), module("В"));
    // Short names work only locally. Qualified names must match both target module and method.
    for (text, target, method, offset, by_name) in [
        ("Б.Первый", &b, "Первый", 2, true),
        ("б.пЕРВЫЙ", &b, "первый", 2, true),
        ("Б.Первый", &c, "Первый", 2, false),
        ("Б.Первый", &b, "Второй", 2, false),
        ("Первый", &a, "Первый", 2, true),
        ("пЕРВЫЙ", &a, "первый", 2, true),
        ("Первый", &b, "Первый", 2, false),
        ("А.Первый", &a, "Первый", 2, true),
        ("Б.Первый", &b, "Первый", 0, true),
        ("Б.Первый", &b, "Первый", 9, true),
        ("Б.Первый", &b, "Первый", 10, false),
        ("Б.Первый", &b, "Первый", -1, false),
    ] {
        let mut input = own(vec![a.clone(), b.clone(), c.clone()], vec![]);
        let site = LiteralSite {
            file: a.path.clone(),
            line: 5,
            col: 4,
            end_col: 6 + text.encode_utf16().count() as u32,
            text: text.into(),
        };
        input.literal_sites.push(site.clone());
        let location = location(&a, 5, (4 + offset) as u32);
        let lsp = LspIndex {
            server_version: "1.1.0-rc.10".into(),
            references: [(format!("{}#{method}", target.key.0), vec![location.clone()])].into(),
            symbols: BTreeMap::new(),
        };
        let result = merged(input, &lsp);
        let mut expected = edge(&a, target, 5);
        expected.source = EdgeSource::Lsp;
        expected.kind = if by_name { EdgeKind::ByName } else { EdgeKind::Call };
        expected.form = if by_name {
            CallForm::NameLiteral
        } else {
            CallForm::Unrecognized
        };
        expected.to = Target::Internal {
            module: target.key.clone(),
            method: if name::eq(method, "Первый") {
                "Первый"
            } else {
                "Второй"
            }
            .into(),
        };
        expected.col = if by_name { site.col } else { location.col };
        expected.method_col = expected.col;
        expected.method_end_col = if by_name { site.end_col } else { location.end_col };
        assert_eq!(
            result.edges,
            vec![expected],
            "{text}, {}, {method}, {offset}",
            target.name
        );
        if by_name {
            assert_eq!(result.discrepancies, vec![]);
        } else {
            assert_eq!(
                result.discrepancies,
                vec![Discrepancy {
                    kind: DiscrepancyKind::LspOnly,
                    file: a.path.clone(),
                    line: 5,
                    col: location.col,
                    target_module: Some(target.key.0.clone()),
                    target_method: Some(
                        if name::eq(method, "Первый") {
                            "Первый"
                        } else {
                            "Второй"
                        }
                        .into()
                    ),
                    explained: None,
                    detail: "Analysis sources disagree.".into(),
                }]
            );
        }
    }
}

#[test]
fn merge_name_literal_keeps_whole_token_coordinates_for_every_source() {
    let (a, b) = (module("А"), module("Б"));
    // The literal spans [4, 14) in UTF-16.
    for source in [EdgeSource::Own, EdgeSource::Lsp, EdgeSource::Both] {
        let mut literal = edge(&a, &b, 5);
        literal.kind = EdgeKind::ByName;
        literal.form = CallForm::NameLiteral;
        literal.col = 4;
        literal.method_col = 4;
        literal.method_end_col = 14;
        let mut input = own(
            vec![a.clone(), b.clone()],
            if source == EdgeSource::Lsp {
                vec![]
            } else {
                vec![literal.clone()]
            },
        );
        input.literal_sites.push(LiteralSite {
            file: a.path.clone(),
            line: 5,
            col: 4,
            end_col: 14,
            text: "Б.Первый".into(),
        });
        let result = merged(
            input,
            &index(
                &b,
                if source == EdgeSource::Own {
                    vec![]
                } else {
                    vec![location(&a, 5, 7)]
                },
            ),
        );
        literal.source = source;
        assert_eq!(result.edges, vec![literal]);
        assert_eq!(result.discrepancies, vec![]);
    }
}

#[test]
fn merge_by_name_matches_and_lsp_literal_is_not_discrepancy() {
    let (a, b) = (module("А"), module("Б"));
    let mut call = edge(&a, &b, 5);
    call.kind = EdgeKind::ByName;
    call.form = CallForm::NotifyDescription;
    call.method_col = 8;
    call.method_end_col = 26;
    let mut input = own(vec![a.clone(), b.clone()], vec![call.clone()]);
    input.literal_sites.push(LiteralSite {
        file: a.path.clone(),
        line: 15,
        col: 9,
        end_col: 25,
        text: "Б.Первый".into(),
    });
    let result = merged(input, &index(&b, vec![location(&a, 5, 12), location(&a, 15, 14)]));
    call.source = EdgeSource::Both;
    assert_eq!(result.edges[0], call);
    let mut literal = edge(&a, &b, 15);
    literal.kind = EdgeKind::ByName;
    literal.form = CallForm::NameLiteral;
    literal.source = EdgeSource::Lsp;
    literal.from_method = Some("Второй".into());
    literal.col = 9;
    literal.method_col = 9;
    literal.method_end_col = 25;
    assert_eq!(result.edges[1], literal);
    assert_eq!(result.discrepancies, vec![]);
}

#[test]
fn merge_passes_metadata_external_by_name_and_diagnostics() {
    let (a, b) = (module("А"), module("Б"));
    let mut calls = vec![edge(&a, &b, 5), edge(&a, &b, 6), edge(&a, &b, 7)];
    calls[0].kind = EdgeKind::Metadata;
    calls[1].kind = EdgeKind::ByName;
    calls[2].to = Target::External {
        module: "База".into(),
        method: "Метод".into(),
    };
    let mut input = own(vec![a.clone(), b.clone()], calls.clone());
    let unresolved = UnresolvedCall {
        kind: UnresolvedKind::Eval,
        module: a.key.clone(),
        method: None,
        file: a.path.clone(),
        line: 25,
        accessor: None,
        literal_module: None,
    };
    let unparsed = UnparsedFile {
        file: "Ошибка.bsl".into(),
        line: Some(3),
        reason: "Parse error".into(),
    };
    input.unresolved.push(unresolved.clone());
    input.unparsed.push(unparsed.clone());
    input.unclassified_receivers = 7;
    let result = merged(input, &index(&b, vec![]));
    assert_eq!(result.edges, calls);
    assert_eq!(result.discrepancies, vec![]);
    assert_eq!(result.unresolved, vec![unresolved]);
    assert_eq!(result.unparsed, vec![unparsed]);
    assert_eq!(result.unclassified_receivers, 7);
}

#[test]
fn merge_symbol_comparison_is_case_insensitive_and_skips_absent_modules() {
    let (a, b) = (module("А"), module("Б"));
    let mut lsp = index(&b, vec![]);
    lsp.symbols
        .insert(a.key.0.clone(), vec!["пЕРВЫЙ".into(), "Лишний".into()]);
    let result = merged(own(vec![a.clone(), b], vec![]), &lsp);
    assert_eq!(
        result
            .discrepancies
            .iter()
            .map(|d| (&d.kind, d.target_method.as_deref(), d.line, d.col))
            .collect::<Vec<_>>(),
        vec![
            (&DiscrepancyKind::SymbolLspOnly, Some("Лишний"), 1, 0),
            (&DiscrepancyKind::SymbolOwnOnly, Some("Второй"), 11, 10)
        ]
    );
}

#[test]
fn known_difference_table_matches_readme() {
    let section = include_str!("../README.md")
        .split_once("## Known differences\n")
        .unwrap()
        .1;
    let start = section.find("| ID | Description |\n").unwrap();
    let table = section[start..].split_once("\n\n").unwrap().0;
    assert_eq!(known_differences_markdown(), format!("{table}\n"));
    assert_eq!(KNOWN_DIFFERENCES.len(), 9);
}

#[test]
fn coupling_counts_modules_sites_roles_and_external_names() {
    let (a, b, c, d, isolated, t) = (
        module("А"),
        module("Б"),
        module("В"),
        module("Г"),
        module("Изолирован"),
        test_module("Тест"),
    );
    // Repeated calls and test calls leave the first module at Ce=2, Ca=1, I=2/3 and the second at Ce=0,
    // Ca=1. An isolated module has I=None.
    let mut calls = vec![
        edge(&a, &b, 3),
        edge(&a, &b, 4),
        edge(&a, &c, 5),
        edge(&d, &a, 3),
        edge(&t, &b, 3),
        edge(&t, &b, 4),
        edge(&t, &b, 5),
        edge(&t, &d, 6),
        edge(&a, &a, 6),
    ];
    for (line, target) in [(7, "База"), (8, "бАЗА"), (9, "ДругаяБаза")] {
        let mut call = edge(&a, &b, line);
        call.to = Target::External {
            module: target.into(),
            method: "Первый".into(),
        };
        calls.push(call);
    }
    let mut by_name = edge(&a, &d, 10);
    by_name.kind = EdgeKind::ByName;
    calls.extend([by_name.clone(), by_name]);
    let mut metadata = edge(&a, &isolated, 20);
    metadata.kind = EdgeKind::Metadata;
    calls.push(metadata);
    let mut s = snapshot(
        vec![
            a.clone(),
            b.clone(),
            c.clone(),
            d.clone(),
            isolated.clone(),
            t.clone(),
        ],
        calls,
    );
    s.unresolved.push(UnresolvedCall {
        kind: UnresolvedKind::CommonModuleAccessor,
        module: a.key.clone(),
        method: None,
        file: a.path.clone(),
        line: 30,
        accessor: Some("ПолучитьМодуль".into()),
        literal_module: Some("Изолирован".into()),
    });
    let m = measured(&s);
    let am = mm(&m, &a);
    assert_eq!(
        (
            am.ce,
            am.ce_sites,
            am.ce_external,
            am.ce_by_name,
            am.ca_files,
            am.ca_sites
        ),
        (2, 3, 2, 1, 1, 1)
    );
    assert_eq!(am.instability, Some(0.6667));
    assert_eq!(
        am.callees,
        vec![
            CalleeUsage {
                module: b.key.clone(),
                sites: 2
            },
            CalleeUsage {
                module: c.key.clone(),
                sites: 1
            }
        ]
    );
    assert_eq!(
        am.externals,
        vec![
            ExternalUsage {
                module: "База".into(),
                sites: 2
            },
            ExternalUsage {
                module: "ДругаяБаза".into(),
                sites: 1
            }
        ]
    );
    let bm = mm(&m, &b);
    assert_eq!(
        (
            bm.ce,
            bm.ca_files,
            bm.ca_sites,
            bm.ca_test_files,
            bm.ca_test_sites,
            bm.instability
        ),
        (0, 1, 2, 1, 3, Some(0.0))
    );
    assert_eq!((mm(&m, &t).ce, mm(&m, &t).ce_sites), (2, 4));
    assert_eq!(mm(&m, &isolated).instability, None);
    assert_eq!((am.lines, am.methods, am.exports), (30, 2, 2));
}

#[test]
fn test_ce_includes_other_test_projects_but_working_graph_excludes_them() {
    let (a, t, t2) = (module("А"), test_module("Тест"), test_module("Другой"));
    let s = snapshot(
        vec![a.clone(), t.clone(), t2.clone()],
        vec![
            edge(&t, &a, 3),
            edge(&t, &t2, 4),
            edge(&t2, &t, 5),
            edge(&a, &t, 6),
        ],
    );
    let m = measured(&s);
    // Both endpoints in the production graph must be production modules.
    assert_eq!((mm(&m, &a).ce, mm(&m, &a).ce_sites), (0, 0));
    assert_eq!((mm(&m, &t).ce, mm(&m, &t).ce_sites), (2, 2));
    assert_eq!((mm(&m, &a).ca_files, mm(&m, &a).ca_test_files), (0, 1));
    assert_eq!(m.cycles, vec![]);
    assert_eq!(m.sdp_violations, vec![]);
    assert_eq!(neighbors(&s, &[a.key]), vec![]);
}

#[test]
fn sdp_reports_one_edge_per_module_pair_with_rounded_instabilities() {
    let (a, b, c, d, e) = (module("А"), module("Б"), module("В"), module("Г"), module("Д"));
    // The repeated edge counts once, giving instability of 1/3 and 1/2.
    let m = measured(&snapshot(
        vec![a.clone(), b.clone(), c.clone(), d.clone(), e.clone()],
        vec![
            edge(&c, &a, 3),
            edge(&d, &a, 4),
            edge(&a, &b, 3),
            edge(&a, &b, 4),
            edge(&b, &e, 3),
        ],
    ));
    assert_eq!(
        m.sdp_violations,
        vec![SdpViolation {
            from: a.key,
            to: b.key,
            from_instability: 0.3333,
            to_instability: 0.5
        }]
    );
}

#[test]
fn lcom4_covers_empty_isolated_calls_and_case_insensitive_shared_variables() {
    let mut a = module("А");
    a.methods = vec![
        method("Альфа", false, 1),
        method("Бета", true, 11),
        method("Гамма", true, 21),
        method("Дельта", false, 31),
    ];
    let isolated = measured(&snapshot(vec![a.clone()], vec![]));
    assert_eq!(
        mm(&isolated, &a).lcom4_groups,
        vec![vec!["Альфа"], vec!["Бета"], vec!["Гамма"], vec!["Дельта"]]
    );
    let mut call = edge(&a, &a, 3);
    call.from_method = Some("аЛЬФА".into());
    call.to = Target::Internal {
        module: a.key.clone(),
        method: "бЕТА".into(),
    };
    a.methods[1].module_vars_used.push("Состояние".into());
    a.methods[2].module_vars_used.push("сОСТОЯНИЕ".into());
    let connected = measured(&snapshot(vec![a.clone()], vec![call.clone()]));
    let am = mm(&connected, &a);
    assert_eq!(
        (am.lcom4, am.lcom4_groups.clone()),
        (
            2,
            vec![
                vec!["Альфа".into(), "Бета".into(), "Гамма".into()],
                vec!["Дельта".into()]
            ]
        )
    );
    assert_eq!(
        am.topics,
        vec![
            Topic {
                name: "Бета".into(),
                source: TopicSource::Lcom4,
                methods: vec!["Альфа".into(), "Бета".into(), "Гамма".into()]
            },
            Topic {
                name: "Дельта".into(),
                source: TopicSource::Lcom4,
                methods: vec!["Дельта".into()]
            }
        ]
    );
    assert_eq!(am.topic_count, 1);
    call.kind = EdgeKind::ByName;
    let named = measured(&snapshot(vec![a.clone()], vec![call]));
    // A by-name reference connects the same pair as the internal call.
    assert_eq!(mm(&named, &a).lcom4_groups, am.lcom4_groups);
    assert_eq!(mm(&named, &a).lcom4, 2);
    a.methods.clear();
    let empty = measured(&snapshot(vec![a.clone()], vec![]));
    assert_eq!((mm(&empty, &a).lcom4, mm(&empty, &a).topic_count), (0, 0));
    assert_eq!(mm(&empty, &a).lcom4_groups, Vec::<Vec<String>>::new());
}

#[test]
fn topic_rules_first_match_then_hints_then_lcom4_and_module_source_priority() {
    let mut a = module("А");
    a.methods.push(method("Служебный", false, 21));
    let s = snapshot(vec![a.clone()], vec![]);
    let hints = [
        (format!("{}#пЕРВЫЙ", a.key.0), "Разделённый".into()),
        (format!("{}#Второй", a.key.0), "Разделённый".into()),
    ]
    .into();
    let mut settings = Settings::default();
    let split = metrics(&s, &settings, &hints);
    assert_eq!(
        (mm(&split, &a).topic_source.clone(), mm(&split, &a).topic_count),
        (TopicSource::Split, 1)
    );
    settings.topics = vec![
        TopicRule {
            name: "Настройка".into(),
            modules: vec!["а".into()],
            methods: vec!["перв?й".into()],
        },
        TopicRule {
            name: "Позднее".into(),
            modules: vec!["*".into()],
            methods: vec!["Первый".into()],
        },
    ];
    let mixed = metrics(&s, &settings, &hints);
    let am = mm(&mixed, &a);
    assert_eq!(
        (am.topic_source.clone(), am.topic_count),
        (TopicSource::Settings, 2)
    );
    assert_eq!(
        am.topics,
        vec![
            Topic {
                name: "Настройка".into(),
                source: TopicSource::Settings,
                methods: vec!["Первый".into()]
            },
            Topic {
                name: "Разделённый".into(),
                source: TopicSource::Split,
                methods: vec!["Второй".into()]
            },
            Topic {
                name: "Служебный".into(),
                source: TopicSource::Lcom4,
                methods: vec!["Служебный".into()]
            }
        ]
    );
    settings.topics[0].methods = vec!["Служебный".into()];
    settings.topics.truncate(1);
    let private = metrics(&s, &settings, &hints);
    assert_eq!(
        (
            mm(&private, &a).topic_source.clone(),
            mm(&private, &a).topic_count
        ),
        (TopicSource::Split, 1)
    );
    // Annotating only a helper cannot confirm two LCOM4 export topics.
    let private = metrics(&s, &settings, &TopicHints::new());
    assert_eq!(
        (
            mm(&private, &a).topic_source.clone(),
            mm(&private, &a).topic_count
        ),
        (TopicSource::Lcom4, 2)
    );
}

#[test]
fn callers_count_export_usage_and_topics_once_per_caller() {
    let (a, b, t) = (module("А"), module("Б"), test_module("Тест"));
    let mut b = b;
    b.methods.push(method("Служебный", false, 21));
    let mut second = edge(&a, &b, 5);
    second.to = Target::Internal {
        module: b.key.clone(),
        method: "вТОРОЙ".into(),
    };
    let mut private = edge(&a, &b, 6);
    private.to = Target::Internal {
        module: b.key.clone(),
        method: "Служебный".into(),
    };
    let s = snapshot(
        vec![a.clone(), b.clone(), t.clone()],
        vec![
            edge(&a, &b, 3),
            edge(&a, &b, 4),
            second,
            private,
            edge(&t, &b, 3),
            edge(&b, &b, 3),
        ],
    );
    let hints = [
        (format!("{}#Первый", b.key.0), "Общая".into()),
        (format!("{}#Второй", b.key.0), "Общая".into()),
    ]
    .into();
    let m = metrics(&s, &Settings::default(), &hints);
    assert_eq!(
        mm(&m, &b).callers,
        vec![
            CallerUsage {
                module: a.key,
                test: false,
                sites: 4,
                methods_used: vec!["Второй".into(), "Первый".into()],
                exports_total: 2,
                topics_used: vec!["Общая".into()]
            },
            CallerUsage {
                module: t.key,
                test: true,
                sites: 1,
                methods_used: vec!["Первый".into()],
                exports_total: 2,
                topics_used: vec!["Общая".into()]
            }
        ]
    );
}

#[test]
fn cycles_cover_acyclic_two_three_tail_and_independent_components() {
    let nodes: Vec<_> = ["А", "Б", "В", "Г", "Д", "Е"].map(module).into();
    for (pairs, expected) in [
        (vec![(0, 1), (1, 2), (0, 2)], vec![]),
        (vec![(0, 1), (1, 0)], vec![vec![0, 1]]),
        (vec![(0, 1), (1, 2), (2, 0), (2, 3)], vec![vec![0, 1, 2]]),
        (
            vec![(0, 1), (0, 1), (1, 0), (2, 3), (3, 4), (4, 2), (4, 5)],
            vec![vec![0, 1], vec![2, 3, 4]],
        ),
    ] {
        let mut calls: Vec<_> = pairs
            .iter()
            .enumerate()
            .map(|(line, &(a, b))| edge(&nodes[a], &nodes[b], line as u32 + 2))
            .collect();
        calls.push(edge(&nodes[5], &nodes[5], 20)); // A self-loop cannot form a cross-module cycle.
        let mut named = edge(&nodes[5], &nodes[0], 21);
        named.kind = EdgeKind::ByName;
        calls.push(named);
        let m = measured(&snapshot(nodes.clone(), calls));
        let expected: Vec<_> = expected
            .iter()
            .map(|group| {
                let mut counts = BTreeMap::new();
                for &(from, to) in &pairs {
                    if group.contains(&from) && group.contains(&to) {
                        *counts.entry((from, to)).or_insert(0) += 1;
                    }
                }
                Cycle {
                    modules: group.iter().map(|&index| nodes[index].key.clone()).collect(),
                    edges: counts
                        .into_iter()
                        .map(|((from, to), sites)| CycleEdge {
                            from: nodes[from].key.clone(),
                            to: nodes[to].key.clone(),
                            sites,
                        })
                        .collect(),
                }
            })
            .collect();
        assert_eq!(m.cycles, expected);
    }
}

#[test]
fn unused_states_ignore_self_recursion_and_include_adopted_new_methods() {
    let (mut a, b, t) = (module("А"), module("Б"), test_module("Тест"));
    a.belonging = Belonging::Adopted;
    a.methods = [
        "БезВызовов",
        "ТолькоТесты",
        "Внутренний",
        "Рабочий",
        "Рекурсивный",
    ]
    .iter()
    .enumerate()
    .map(|(i, name)| method(name, true, i as u32 * 10 + 1))
    .collect();
    let mut calls = vec![];
    for (from, target, caller) in [
        (&t, "ТолькоТесты", "Первый"),
        (&a, "Внутренний", "Рабочий"),
        // An internal call rules out test-only usage.
        (&t, "Внутренний", "Первый"),
        (&b, "Рабочий", "Первый"),
        (&a, "Рекурсивный", "рЕКУРСИВНЫЙ"),
    ] {
        let mut call = edge(from, &a, 5);
        call.from_method = Some(caller.into());
        call.to = Target::Internal {
            module: a.key.clone(),
            method: target.into(),
        };
        calls.push(call);
    }
    let m = measured(&snapshot(vec![a.clone(), b, t], calls));
    assert_eq!(
        mm(&m, &a).unused_exports,
        vec![
            UnusedExport {
                method: "БезВызовов".into(),
                state: UnusedState::NoCalls
            },
            UnusedExport {
                method: "Внутренний".into(),
                state: UnusedState::InternalOnly
            },
            UnusedExport {
                method: "Рекурсивный".into(),
                state: UnusedState::NoCalls
            },
            UnusedExport {
                method: "ТолькоТесты".into(),
                state: UnusedState::TestsOnly
            }
        ]
    );
}

#[test]
fn unused_excludes_hooks_public_api_metadata_and_by_name_but_not_manager() {
    let mut a = module("А");
    a.methods = [
        "Перехватчик",
        "Публичный",
        "Подписка",
        "ПоИмени",
        "Закрытый",
        "Обычный",
    ]
    .iter()
    .enumerate()
    .map(|(i, name)| method(name, true, i as u32 * 10 + 1))
    .collect();
    a.methods[0].extension_hook = true;
    a.methods[4].export = false;
    let mut metadata = edge(&a, &a, 3);
    metadata.kind = EdgeKind::Metadata;
    metadata.from_module = None;
    metadata.from_method = None;
    metadata.to = Target::Internal {
        module: a.key.clone(),
        method: "Подписка".into(),
    };
    let mut by_name = metadata.clone();
    by_name.kind = EdgeKind::ByName;
    by_name.to = Target::Internal {
        module: a.key.clone(),
        method: "ПоИмени".into(),
    };
    let settings = Settings {
        public_api: vec!["а.публичн?й".into()],
        ..Settings::default()
    };
    for kind in [
        ModuleKind::CommonModule,
        ModuleKind::ManagerModule,
        ModuleKind::ObjectModule,
        ModuleKind::FormModule,
        ModuleKind::CommandModule,
    ] {
        a.kind = kind.clone();
        let m = metrics(
            &snapshot(vec![a.clone()], vec![metadata.clone(), by_name.clone()]),
            &settings,
            &TopicHints::new(),
        );
        let expected = if matches!(kind, ModuleKind::CommonModule | ModuleKind::ManagerModule) {
            vec![UnusedExport {
                method: "Обычный".into(),
                state: UnusedState::NoCalls,
            }]
        } else {
            vec![]
        };
        assert_eq!(mm(&m, &a).unused_exports, expected);
    }
    a.role = ProjectRole::Test;
    a.kind = ModuleKind::CommonModule;
    let m = measured(&snapshot(vec![a.clone()], vec![]));
    assert_eq!(mm(&m, &a).unused_exports, vec![]);
}

#[test]
fn query_method_masks_depth_and_directions_include_only_traversed_sites() {
    let (a, b, c, t) = (module("А"), module("Б"), module("В"), test_module("Тест"));
    let mut named = edge(&b, &c, 4);
    named.kind = EdgeKind::ByName;
    let mut metadata = edge(&c, &a, 5);
    metadata.kind = EdgeKind::Metadata;
    let ab = edge(&a, &b, 3);
    let ta = edge(&t, &a, 3);
    let mut s = snapshot(
        vec![a.clone(), b.clone(), c.clone(), t.clone()],
        vec![ab.clone(), named.clone(), metadata, ta.clone()],
    );
    s.normalize();
    let masks = vec!["а.перв?й".into()];
    let zero = query(&s, &masks, Direction::Both, 0);
    let root = QueryNode {
        module: a.key.clone(),
        method: Some("Первый".into()),
        depth: 0,
    };
    assert_eq!(zero.roots, vec![root.clone()]);
    assert_eq!(zero.nodes, zero.roots);
    assert_eq!(zero.sites, vec![]);
    let one = query(&s, &masks, Direction::Callees, 1);
    assert_eq!(one.sites, vec![ab.clone()]);
    assert_eq!(
        one.nodes,
        vec![
            root.clone(),
            QueryNode {
                module: b.key.clone(),
                method: Some("Первый".into()),
                depth: 1
            }
        ]
    );
    let two = query(&s, &masks, Direction::Callees, 2);
    assert_eq!(two.sites, vec![ab.clone(), named.clone()]);
    assert_eq!(
        two.nodes,
        vec![
            root.clone(),
            QueryNode {
                module: b.key.clone(),
                method: Some("Первый".into()),
                depth: 1
            },
            QueryNode {
                module: c.key.clone(),
                method: Some("Первый".into()),
                depth: 2
            }
        ]
    );
    let incoming = query(&s, &masks, Direction::Callers, 2);
    assert_eq!(incoming.sites, vec![ta.clone()]);
    let both = query(&s, &masks, Direction::Both, 1);
    assert_eq!(both.sites, vec![ab, ta]);
    assert_eq!(
        both.nodes,
        vec![
            root,
            QueryNode {
                module: b.key,
                method: Some("Первый".into()),
                depth: 1
            },
            QueryNode {
                module: t.key,
                method: Some("Первый".into()),
                depth: 1
            }
        ]
    );
}

#[test]
fn query_module_masks_body_external_and_method_restriction() {
    let (a, b, c) = (module("А"), module("Б"), module("В"));
    let mut body = edge(&a, &b, 25);
    body.from_method = None;
    let mut second = edge(&a, &c, 15);
    second.from_method = Some("Второй".into());
    let mut external = edge(&a, &b, 6);
    external.to = Target::External {
        module: "База".into(),
        method: "Метод".into(),
    };
    let mut s = snapshot(
        vec![a.clone(), b.clone(), c.clone()],
        vec![body.clone(), second.clone(), external.clone()],
    );
    s.normalize();
    assert_eq!(
        query(&s, &["А.Первый".into()], Direction::Callees, 2).sites,
        vec![external.clone()]
    );
    let all = query(&s, &["а".into(), "А".into()], Direction::Callees, 1);
    assert_eq!(
        all.roots,
        vec![QueryNode {
            module: a.key.clone(),
            method: None,
            depth: 0
        }]
    );
    assert_eq!(all.sites, vec![external, second, body.clone()]);
    assert_eq!(
        all.nodes,
        vec![
            QueryNode {
                module: a.key.clone(),
                method: None,
                depth: 0
            },
            QueryNode {
                module: b.key.clone(),
                method: Some("Первый".into()),
                depth: 1
            },
            QueryNode {
                module: c.key,
                method: Some("Первый".into()),
                depth: 1
            }
        ]
    );
    let incoming = query(&s, &["Б.Первый".into()], Direction::Callers, 1);
    assert_eq!(incoming.sites, vec![body]);
    assert_eq!(
        incoming.nodes[0],
        QueryNode {
            module: a.key,
            method: None,
            depth: 1
        }
    );
    let missing = query(&s, &["НеСуществует*".into()], Direction::Both, 10);
    assert_eq!(
        (missing.roots, missing.nodes, missing.sites),
        (vec![], vec![], vec![])
    );
}

#[test]
fn query_cycles_preserve_shortest_depth_and_multiple_places() {
    let (a, b) = (module("А"), module("Б"));
    let mut ab = edge(&a, &b, 3);
    let ba = edge(&b, &a, 4);
    let mut s = snapshot(
        vec![b.clone(), a.clone()],
        vec![ab.clone(), ba.clone(), ab.clone()],
    );
    s.normalize();
    let result = query(&s, &["А.Первый".into()], Direction::Both, u32::MAX);
    assert_eq!(
        result.nodes,
        vec![
            QueryNode {
                module: a.key,
                method: Some("Первый".into()),
                depth: 0
            },
            QueryNode {
                module: b.key,
                method: Some("Первый".into()),
                depth: 1
            }
        ]
    );
    ab.source = EdgeSource::Own;
    assert_eq!(result.sites, vec![ab.clone(), ab, ba]);
}

#[test]
fn neighbors_are_direct_working_call_neighbors_and_deterministic() {
    let (a, b, c, d, t) = (
        module("А"),
        module("Б"),
        module("В"),
        module("Г"),
        test_module("Тест"),
    );
    let mut named = edge(&a, &d, 8);
    named.kind = EdgeKind::ByName;
    let s = snapshot(
        vec![a.clone(), b.clone(), c.clone(), d.clone(), t.clone()],
        vec![
            edge(&a, &b, 3),
            edge(&a, &b, 4),
            edge(&c, &a, 3),
            edge(&b, &d, 3),
            edge(&t, &a, 3),
            edge(&a, &a, 4),
            named,
        ],
    );
    assert_eq!(
        neighbors(&s, std::slice::from_ref(&a.key)),
        vec![b.key.clone(), c.key.clone()]
    );
    assert_eq!(
        neighbors(&s, &[b.key.clone(), a.key.clone()]),
        vec![a.key, b.key, c.key, d.key]
    );
    assert_eq!(neighbors(&s, &[]), vec![]);
}

#[test]
fn split_preserves_usage_and_applies_hints_only_to_base() {
    let (mut donor, a, b, t) = (
        module("Заплаты"),
        module("КлиентА"),
        module("КлиентБ"),
        test_module("Тест"),
    );
    donor.methods = ["Заказ", "Оплата", "Остаток", "Склад"]
        .iter()
        .enumerate()
        .map(|(index, name)| method(name, true, index as u32 * 10 + 1))
        .collect();
    let (mut sales, mut stock) = (module("Продажи"), module("Запасы"));
    sales.methods = donor.methods[..2].to_vec();
    stock.methods = donor.methods[2..].to_vec();
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut hints = TopicHints::new();
    for (index, method) in donor.methods.iter().enumerate() {
        let target = if index < 2 { &sales } else { &stock };
        hints.insert(format!("{}#{}", donor.key.0, method.name), target.name.clone());
        for caller in [if index < 2 { &a } else { &b }, &t] {
            let mut old = edge(caller, &donor, index as u32 + 3);
            old.to = Target::Internal {
                module: donor.key.clone(),
                method: method.name.clone(),
            };
            let mut new = old.clone();
            new.to = Target::Internal {
                module: target.key.clone(),
                method: method.name.clone(),
            };
            before.push(old);
            after.push(new);
        }
    }
    let base = metrics(
        &snapshot(vec![donor.clone(), a.clone(), b.clone(), t.clone()], before),
        &Settings::default(),
        &hints,
    );
    let head = metrics(
        &snapshot(
            vec![sales.clone(), stock.clone(), a.clone(), b.clone(), t.clone()],
            after,
        ),
        &Settings::default(),
        &TopicHints::new(),
    );
    let dm = mm(&base, &donor);
    assert_eq!(dm.topic_source, TopicSource::Split);
    // Before splitting, two production files have two sites each and one test file has four sites. There
    // are two topics.
    assert_eq!(
        (
            dm.ca_files,
            dm.ca_sites,
            dm.ca_test_files,
            dm.ca_test_sites,
            dm.topic_count
        ),
        (2, 4, 1, 4, 2)
    );
    assert_eq!(
        dm.callers,
        vec![
            CallerUsage {
                module: a.key.clone(),
                test: false,
                sites: 2,
                methods_used: vec!["Заказ".into(), "Оплата".into()],
                exports_total: 4,
                topics_used: vec!["Продажи".into()]
            },
            CallerUsage {
                module: b.key.clone(),
                test: false,
                sites: 2,
                methods_used: vec!["Остаток".into(), "Склад".into()],
                exports_total: 4,
                topics_used: vec!["Запасы".into()]
            },
            CallerUsage {
                module: t.key.clone(),
                test: true,
                sites: 4,
                methods_used: vec!["Заказ".into(), "Оплата".into(), "Остаток".into(), "Склад".into()],
                exports_total: 4,
                topics_used: vec!["Запасы".into(), "Продажи".into()]
            }
        ]
    );
    // After splitting, each module has two independent exports and two LCOM4 topics without hints.
    for (target, caller) in [(&sales, &a), (&stock, &b)] {
        let m = mm(&head, target);
        assert_eq!(
            (
                m.ca_files,
                m.ca_sites,
                m.ca_test_files,
                m.ca_test_sites,
                m.topic_count
            ),
            (1, 2, 1, 2, 2)
        );
        assert_eq!(m.topic_source, TopicSource::Lcom4);
        assert_eq!(
            m.callers,
            vec![
                CallerUsage {
                    module: caller.key.clone(),
                    test: false,
                    sites: 2,
                    methods_used: target.methods.iter().map(|m| m.name.clone()).collect(),
                    exports_total: 2,
                    topics_used: target.methods.iter().map(|m| m.name.clone()).collect()
                },
                CallerUsage {
                    module: t.key.clone(),
                    test: true,
                    sites: 2,
                    methods_used: target.methods.iter().map(|m| m.name.clone()).collect(),
                    exports_total: 2,
                    topics_used: target.methods.iter().map(|m| m.name.clone()).collect()
                }
            ]
        );
    }
}

#[test]
fn english_method_names_match_without_case_and_unicode_masks_are_supported() {
    let (mut a, mut b) = (module("Caller"), module("Service"));
    a.methods = vec![method("Run", true, 1)];
    b.methods = vec![method("Execute", true, 1)];
    let mut call = edge(&a, &b, 4);
    call.from_method = Some("RUN".into());
    call.to = Target::Internal {
        module: b.key.clone(),
        method: "eXECUTE".into(),
    };
    call.method_end_col = 17;
    let lsp = LspIndex {
        server_version: "1.1.0-rc.10".into(),
        symbols: [(a.key.0.clone(), vec!["run".into()])].into(),
        references: [(format!("{}#EXECUTE", b.key.0), vec![location(&a, 4, 11)])].into(),
    };
    let s = merged(own(vec![a.clone(), b.clone()], vec![call]), &lsp);
    assert_eq!(s.edges[0].source, EdgeSource::Both);
    assert_eq!(s.discrepancies, vec![]);
    let q = query(&s, &["sErv?ce.exe*".into()], Direction::Callers, 1);
    assert_eq!(
        q.nodes,
        vec![
            QueryNode {
                module: a.key,
                method: Some("Run".into()),
                depth: 1
            },
            QueryNode {
                module: b.key,
                method: Some("Execute".into()),
                depth: 0
            }
        ]
    );
}

#[test]
fn output_is_independent_of_input_collection_order() {
    let (a, b, t) = (module("А"), module("Б"), test_module("Тест"));
    let mut input = own(
        vec![b.clone(), t.clone(), a.clone()],
        vec![edge(&t, &b, 4), edge(&a, &b, 3), edge(&b, &a, 4)],
    );
    let mut lsp = index(&b, vec![location(&a, 3, 12), location(&t, 4, 12)]);
    let first = merged(input.clone(), &lsp);
    input.modules.reverse();
    input.edges.reverse();
    for module in &mut input.modules {
        module.methods.reverse();
    }
    for locations in lsp.references.values_mut() {
        locations.reverse();
    }
    let second = merged(input, &lsp);
    assert_eq!(first, second);
    assert_eq!(measured(&first), measured(&second));
    let mut permuted = first.clone();
    permuted.modules.reverse();
    permuted.edges.reverse();
    assert_eq!(measured(&first), measured(&permuted));
    assert_eq!(
        query(&first, &["*".into()], Direction::Both, 3),
        query(&permuted, &["*".into()], Direction::Both, 3)
    );
}

#[test]
fn empty_snapshot_and_empty_sources_produce_empty_results() {
    let result = merged(
        own(vec![], vec![]),
        &LspIndex {
            server_version: String::new(),
            references: BTreeMap::new(),
            symbols: BTreeMap::new(),
        },
    );
    assert_eq!(result, snapshot(vec![], vec![]));
    assert_eq!(measured(&result), GraphMetrics { ..Default::default() });
    assert_eq!(
        query(&result, &[], Direction::Both, 5),
        QueryResult {
            reference: vec![],
            masks: vec![],
            direction: Direction::Both,
            depth: 5,
            roots: vec![],
            nodes: vec![],
            sites: vec![]
        }
    );
}

#[test]
fn hints_keep_project_keys_exact_while_matching_method_names_without_case() {
    let mut upper = module("Сервис");
    upper.project = "App".into();
    upper.key = ModuleKey::new("App", &upper.owner, None);
    let mut lower = upper.clone();
    lower.project = "app".into();
    lower.key = ModuleKey::new("app", &lower.owner, None);
    let hints = [(format!("{}#пЕРВЫЙ", upper.key.0), "ТолькоВерхний".into())].into();
    let m = metrics(
        &snapshot(vec![upper.clone(), lower.clone()], vec![]),
        &Settings::default(),
        &hints,
    );
    assert_eq!(mm(&m, &upper).topic_source, TopicSource::Split);
    assert_eq!(mm(&m, &lower).topic_source, TopicSource::Lcom4);
    assert_eq!(
        mm(&m, &lower)
            .topics
            .iter()
            .map(|topic| topic.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Второй", "Первый"]
    );
}

#[test]
fn duplicate_lsp_positions_and_case_variants_do_not_depend_on_index_order() {
    let (a, b) = (module("А"), module("Б"));
    let mut lsp = index(&b, vec![location(&a, 4, 12), location(&a, 4, 12)]);
    lsp.references
        .insert(format!("{}#Первый", b.key.0), vec![location(&a, 4, 12)]);
    lsp.symbols
        .insert(a.key.0.clone(), vec!["Лишний".into(), "лИШНИЙ".into()]);
    let input = own(vec![a, b], vec![]);
    let first = merged(input.clone(), &lsp);
    assert_eq!(first.edges.len(), 1);
    assert_eq!(
        first
            .discrepancies
            .iter()
            .filter(|d| d.kind == DiscrepancyKind::LspOnly)
            .count(),
        1
    );
    assert_eq!(
        first
            .discrepancies
            .iter()
            .filter(|d| d.kind == DiscrepancyKind::SymbolLspOnly)
            .count(),
        1
    );
    for symbols in lsp.symbols.values_mut() {
        symbols.reverse();
    }
    assert_eq!(first, merged(input, &lsp));
}

#[test]
fn merge_uses_intersection_of_nonempty_half_open_ranges() {
    let (a, b) = (module("А"), module("Б"));
    // The overlap with the local parser token [10, 16) must be nonempty.
    for (col, end_col, overlaps) in [
        (12, 16, true),
        (10, 16, true),
        (8, 12, true),
        (8, 18, true),
        (8, 10, false),
        (16, 18, false),
        (12, 12, false),
        (18, 12, false),
    ] {
        for kind in [EdgeKind::Call, EdgeKind::ByName] {
            let mut call = edge(&a, &b, 4);
            call.kind = kind;
            let site = Location {
                file: a.path.clone(),
                line: 4,
                col,
                end_col,
            };
            let result = merged(
                own(vec![a.clone(), b.clone()], vec![call.clone()]),
                &index(&b, vec![site]),
            );
            if overlaps {
                let mut expected = call;
                expected.source = EdgeSource::Both;
                assert_eq!(result.edges, vec![expected]);
                assert_eq!(result.discrepancies, vec![]);
            } else {
                assert_eq!(result.edges.len(), 2);
                assert_eq!(
                    result
                        .edges
                        .iter()
                        .filter(|e| e.source == EdgeSource::Both)
                        .count(),
                    0
                );
                // A ByName reference found only by the local parser is consistent.
                assert_eq!(
                    result.discrepancies.len(),
                    1 + usize::from(call.kind == EdgeKind::Call)
                );
            }
        }
    }
}

#[test]
fn lsp_only_range_is_preserved_independently_of_method_name_length() {
    let (a, b) = (module("А"), module("Б"));
    for (col, end_col) in [(10, 16), (10, 13), (12, 12)] {
        let site = Location {
            file: a.path.clone(),
            line: 4,
            col,
            end_col,
        };
        let result = merged(own(vec![a.clone(), b.clone()], vec![]), &index(&b, vec![site]));
        let mut expected = edge(&a, &b, 4);
        expected.col = col;
        expected.method_col = col;
        expected.method_end_col = end_col;
        expected.source = EdgeSource::Lsp;
        expected.form = CallForm::Unrecognized;
        assert_eq!(result.edges, vec![expected]);
        assert_eq!(result.discrepancies.len(), 1);
        assert_eq!(result.discrepancies[0].kind, DiscrepancyKind::LspOnly);
    }
}

#[test]
fn query_wide_mask_canonicalizes_large_sparse_graph() {
    let modules: Vec<_> = (0..1500)
        .map(|i| {
            let mut m = module(&format!("Модуль{i:04}"));
            m.methods = (0..14)
                .map(|j| method(&format!("Метод{j:02}"), true, j * 10 + 1))
                .collect();
            m
        })
        .collect();
    let mut edges = Vec::new();
    for (i, from) in modules.iter().enumerate() {
        for j in 0..10 {
            let mut call = edge(from, &modules[(i + j + 1) % modules.len()], 3 + j as u32);
            call.from_method = Some(format!("мЕТОД{j:02}"));
            if let Target::Internal { method, .. } = &mut call.to {
                *method = format!("метод{j:02}");
            }
            edges.push(call);
        }
    }
    let mut s = snapshot(modules, edges);
    s.normalize();
    let roots: Vec<_> = s
        .modules
        .iter()
        .map(|m| QueryNode {
            module: m.key.clone(),
            method: None,
            depth: 0,
        })
        .collect();
    for depth in [0, 2, 4] {
        // All modules are roots. Ten methods per module are one edge away. Four more are never referenced
        // and stay outside the traversal.
        let mut nodes = roots.clone();
        if depth > 0 {
            for m in &s.modules {
                for j in 0..10 {
                    nodes.push(QueryNode {
                        module: m.key.clone(),
                        method: Some(format!("Метод{j:02}")),
                        depth: 1,
                    });
                }
            }
        }
        let mut expected = QueryResult {
            reference: vec![],
            masks: vec!["*".into()],
            direction: Direction::Both,
            depth,
            roots: roots.clone(),
            nodes,
            sites: if depth == 0 { vec![] } else { s.edges.clone() },
        };
        expected.reference = s
            .modules
            .iter()
            .map(|m| QueryReference {
                module: m.key.clone(),
                depth: 0,
                chain: vec![s.modules[0].key.clone()],
                callers: 10,
                ..Default::default()
            })
            .collect();
        expected.normalize();
        assert_eq!(query(&s, &["*".into()], Direction::Both, depth), expected);
    }
}

#[test]
fn topic_hints_are_partitioned_by_module_and_folded_method() {
    let mut modules = Vec::new();
    let mut hints = TopicHints::new();
    for i in 0..1500 {
        let mut m = module(&format!("Модуль{i:04}"));
        m.methods = (0..14)
            .map(|j| method(&format!("Метод{j:02}"), true, j * 10 + 1))
            .collect();
        for j in 0..14 {
            hints.insert(format!("{}#мЕТОД{j:02}", m.key.0), format!("Тема{i:04}"));
        }
        modules.push(m);
    }
    hints.insert("БезРазделителя".into(), "НеТема".into());
    hints.insert("Чужой:Модуль#Метод00".into(), "ЧужаяТема".into());
    let s = snapshot(modules, vec![]);
    let m = metrics(&s, &Settings::default(), &hints);
    for (i, module) in s.modules.iter().enumerate() {
        let actual = mm(&m, module);
        // Each original method takes the topic from its own hint.
        assert_eq!(
            (actual.topic_source.clone(), actual.topic_count),
            (TopicSource::Split, 1)
        );
        assert_eq!(
            actual.topics,
            vec![Topic {
                name: format!("Тема{i:04}"),
                source: TopicSource::Split,
                methods: (0..14).map(|j| format!("Метод{j:02}")).collect(),
            }]
        );
    }
}

#[test]
fn hook_statistics_count_declarations_and_sort_replacements() {
    let mut module = module("Перехват");
    module.methods = [
        ("До", "Перед", false),
        ("После", "After", false),
        ("Обёртка", "Вместо", true),
        ("Подмена", "Around", false),
        ("Изменение", "ИзменениеИКонтроль", false),
    ]
    .into_iter()
    .map(|(name, annotation, proceeds)| Method {
        annotations: vec![Annotation {
            name: annotation.into(),
            argument: Some("ТИПОВОЙ".into()),
        }],
        calls_proceed: proceeds,
        extension_hook: true,
        ..method(name, false, 3)
    })
    .collect();
    let head = snapshot(vec![module.clone()], vec![]);
    let stats = crate::hooks::stats(&head);
    assert_eq!(
        stats,
        HookStats {
            before: 1,
            after: 1,
            around: 2,
            change_and_validate: 1,
            around_without_proceed: vec![HookChange {
                module: module.key,
                method: "Подмена".into(),
                line: 3,
                base: None,
                head: HookState {
                    kind: HookKind::Around,
                    target: Some("ТИПОВОЙ".into()),
                    proceeds: false
                }
            }]
        }
    );
    assert_eq!(measured(&head).hooks, stats);
    assert_eq!(
        crate::hooks::stats(&snapshot(vec![], vec![])),
        HookStats::default()
    );
}
