// Keep Default in full fixtures so shared types can grow.
#![allow(clippy::needless_update)]
use super::*;

#[test]
fn seven_repeated_part_positions_use_columns_and_any_enclosing_loop() {
    // Positions come from seven single-line diff-loop-repeated-part examples. The inner loop header belongs
    // to the repeated part of the outer loop.
    for (call_col, ranges, expected) in [
        (17, vec![(29, 44)], 0),
        (14, vec![(26, 41)], 0),
        (9, vec![(26, 41)], 0),
        (21, vec![(16, 44)], 1),
        (5, vec![(0, 32)], 1),
        (38, vec![(16, 77), (50, 65)], 1),
        (33, vec![(16, 31)], 0),
    ] {
        let mut form = module("Форма");
        form.kind = ModuleKind::FormModule;
        form.methods[0].context = MethodContext::Client;
        form.methods[0].loops = ranges
            .into_iter()
            .map(|(start_col, end_col)| Span {
                start_line: 2,
                start_col,
                end_line: 2,
                end_col,
            })
            .collect();
        form.methods.push(Method {
            name: "Серверный".into(),
            context: MethodContext::Server,
            name_line: 101,
            line_start: 101,
            line_end: 103,
            ..Default::default()
        });
        let mut call = edge(&form, &form, 2);
        call.col = call_col;
        call.method_col = call_col;
        call.to = Target::Internal {
            module: form.key.clone(),
            method: "Серверный".into(),
        };
        let snapshot = Snapshot {
            modules: vec![form.clone()],
            edges: vec![call],
            ..Default::default()
        };
        assert_eq!(
            source(&snapshot, &form.key).server_calls,
            vec![ServerCalls {
                method: "Начать".into(),
                line: 1,
                sites: 1,
                in_loop: expected,
            }]
        );
    }
}

#[test]
fn unspecified_form_target_is_server_but_common_and_command_are_not() {
    for kind in [
        ModuleKind::FormModule,
        ModuleKind::CommonModule,
        ModuleKind::CommandModule,
    ] {
        let mut a = module("Форма");
        a.kind = kind.clone();
        a.methods[0].context = MethodContext::Client;
        a.methods.push(Method {
            name: "Пересчитать".into(),
            name_line: 101,
            line_start: 101,
            line_end: 103,
            ..Default::default()
        });
        let edges = (2..6)
            .map(|line| {
                let mut e = edge(&a, &a, line);
                e.to = Target::Internal {
                    module: a.key.clone(),
                    method: "Пересчитать".into(),
                };
                e
            })
            .collect();
        let snapshot = Snapshot {
            modules: vec![a.clone()],
            edges,
            ..Default::default()
        };
        assert_eq!(
            source(&snapshot, &a.key).server_calls,
            vec![ServerCalls {
                method: "Начать".into(),
                line: 1,
                sites: if kind == ModuleKind::FormModule { 4 } else { 0 },
                in_loop: 0,
            }]
        );
        let mut snapshot = snapshot;
        let working_calls = source(&snapshot, &a.key).server_calls;
        snapshot.modules[0].role = ProjectRole::Test;
        assert_eq!(source(&snapshot, &a.key).server_calls, working_calls);
        snapshot.modules[0].methods[0].context = MethodContext::Unspecified;
        // The default server context of a form does not make it a client caller.
        assert_eq!(source(&snapshot, &a.key).server_calls, vec![]);
        assert_eq!(snapshot.modules[0].methods[1].context, MethodContext::Unspecified);
    }
}

#[test]
fn pass_through_counts_export_names_only_when_every_exported_branch_delegates() {
    let (mut a, b) = (module("ПередачаВызовСервера"), module("Логика"));
    a.common = Some(CommonModuleProps {
        server_call: true,
        ..Default::default()
    });
    a.methods[0].export = true;
    a.methods[0].line_end = 3;
    let mut alternative = a.methods[0].clone();
    alternative.name = "НАЧАТЬ".into();
    alternative.name_line = 5;
    alternative.line_start = 5;
    alternative.header_end_line = 5;
    alternative.line_end = 7;
    let mut helper = alternative.clone();
    helper.name = "Помощник".into();
    helper.export = false;
    helper.name_line = 9;
    helper.line_start = 9;
    helper.header_end_line = 9;
    helper.line_end = 11;
    a.methods.extend([alternative, helper]);
    let mut second = edge(&a, &b, 6);
    second.from_method = Some("НАЧАТЬ".into());
    let mut private = edge(&a, &b, 10);
    private.from_method = Some("Помощник".into());
    let mut snapshot = Snapshot {
        modules: vec![a.clone(), b.clone()],
        edges: vec![edge(&a, &b, 2), second, private],
        ..Default::default()
    };
    assert_eq!(source(&snapshot, &a.key).pass_through, 1);
    snapshot.modules[0].methods[1].complexity = 2;
    assert_eq!(source(&snapshot, &a.key).pass_through, 0);
    // A non-exported declaration with the same name and a body leaves the entry point unchanged.
    snapshot.modules[0].methods[1].export = false;
    assert_eq!(source(&snapshot, &a.key).pass_through, 1);
    snapshot.modules[0].methods[0].export = false;
    assert_eq!(source(&snapshot, &a.key).pass_through, 0);
}

fn module(name: &str) -> Module {
    Module {
        key: ModuleKey::new("П", &format!("CommonModule.{name}"), None),
        project: "П".into(),
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        kind: ModuleKind::CommonModule,
        methods: vec![Method {
            name: "Начать".into(),
            name_line: 1,
            header_end_line: 1,
            line_start: 1,
            line_end: 100,
            complexity: 1,
            ..Default::default()
        }],
        ..Default::default()
    }
}
fn edge(from: &Module, to: &Module, line: u32) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        from_module: Some(from.key.clone()),
        from_method: Some("Начать".into()),
        to: Target::Internal {
            module: to.key.clone(),
            method: "Начать".into(),
        },
        file: format!("{}.bsl", from.name),
        line,
        col: 0,
        method_line: line,
        method_col: 0,
        method_end_col: 1,
        form: CallForm::CommonModule,
        source: EdgeSource::Both,
        from_object: None,
    }
}
fn measured(snapshot: &Snapshot) -> GraphMetrics {
    let mut result = GraphMetrics {
        modules: snapshot
            .modules
            .iter()
            .map(|m| ModuleMetrics {
                module: m.key.clone(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    enrich(snapshot, &mut result);
    result.normalize();
    result
}
fn source(snapshot: &Snapshot, key: &ModuleKey) -> ModuleMetrics {
    measured(snapshot)
        .modules
        .into_iter()
        .find(|m| &m.module == key)
        .unwrap()
}
#[test]
fn envy_requires_five_seventy_percent_and_more_than_twice_internal() {
    let (a, b) = (module("А"), module("Б"));
    for (foreign, internal, expected) in [(6, 1, 1), (5, 3, 0), (5, 2, 1), (4, 0, 0), (7, 3, 1), (6, 3, 0)] {
        let snapshot = Snapshot {
            modules: vec![a.clone(), b.clone()],
            edges: (0..foreign)
                .map(|i| edge(&a, &b, i + 2))
                .chain((0..internal).map(|i| edge(&a, &a, i + 20)))
                .collect(),
            ..Default::default()
        };
        let data = measured(&snapshot);
        let actual = &data.modules[0].envy;
        assert_eq!(actual.len(), expected, "{foreign}/{internal}");
        if expected == 1 {
            assert_eq!(
                actual[0],
                Envy {
                    method: "Начать".into(),
                    line: 1,
                    target: b.key.clone(),
                    sites: foreign,
                    internal_sites: internal,
                    ..Default::default()
                }
            );
        }
    }
}
#[test]
fn envy_excludes_repeated_suffix_family_same_object_and_counts_external_denominator() {
    let a = module("ЛогикаКлиент");
    let b = module("логикаВЫЗОВСЕРВЕРАПовтИсп");
    let mut snapshot = Snapshot {
        modules: vec![a.clone(), b.clone()],
        edges: (2..8).map(|i| edge(&a, &b, i)).collect(),
        ..Default::default()
    };
    assert_eq!(source(&snapshot, &a.key).envy, vec![]);
    snapshot.modules[1] = module("Данные");
    for e in &mut snapshot.edges {
        e.to = Target::Internal {
            module: snapshot.modules[1].key.clone(),
            method: "Начать".into(),
        };
    }
    assert_eq!(source(&snapshot, &a.key).envy[0].sites, 6);
    snapshot.modules[0].kind = ModuleKind::FormModule;
    snapshot.modules[0].owner = "Document.Заказ".into();
    snapshot.modules[1].kind = ModuleKind::ManagerModule;
    snapshot.modules[1].owner = "Document.Заказ".into();
    assert_eq!(source(&snapshot, &a.key).envy, vec![]);
    snapshot.modules[1].owner = "Document.Архив".into();
    for line in 20..23 {
        let mut e = edge(&a, &b, line);
        e.to = Target::External {
            module: "База".into(),
            method: "Метод".into(),
        };
        snapshot.edges.push(e);
    }
    assert_eq!(source(&snapshot, &a.key).envy, vec![]);
}
#[test]
fn depth_condenses_cycles_breaks_ties_and_ignores_test_and_name_edges() {
    let modules: Vec<_> = ["А", "Б", "В", "Г", "Д", "Я"].map(module).into();
    let mut snapshot = Snapshot {
        edges: [(0, 1), (1, 2), (2, 0), (1, 3), (3, 4), (2, 5), (5, 4)]
            .map(|(a, b)| edge(&modules[a], &modules[b], 2))
            .into(),
        modules,
        ..Default::default()
    };
    let d = depths(&snapshot);
    assert_eq!(
        d[&snapshot.modules[0].key],
        (2, Some(snapshot.modules[3].key.clone()))
    );
    assert_eq!(
        d[&snapshot.modules[1].key],
        (2, Some(snapshot.modules[3].key.clone()))
    );
    assert_eq!(
        d[&snapshot.modules[2].key],
        (2, Some(snapshot.modules[3].key.clone()))
    );
    assert_eq!(d[&snapshot.modules[4].key], (0, None));
    let mut extra = edge(&snapshot.modules[4], &snapshot.modules[0], 2);
    extra.kind = EdgeKind::ByName;
    snapshot.edges.push(extra);
    let mut test = module("Тест");
    test.role = ProjectRole::Test;
    snapshot.edges.push(edge(&test, &snapshot.modules[0], 2));
    snapshot.modules.push(test);
    assert_eq!(depths(&snapshot)[&snapshot.modules[6].key], (0, None));
    snapshot.modules.reverse();
    snapshot.edges.reverse();
    let reversed = depths(&snapshot);
    for (key, value) in d {
        assert_eq!(reversed[&key], value);
    }
}
#[test]
fn depth_four_modules_is_three_and_isolated_is_zero() {
    let modules: Vec<_> = ["А", "Б", "В", "Г", "Д"].map(module).into();
    let snapshot = Snapshot {
        edges: (0..3).map(|i| edge(&modules[i], &modules[i + 1], 2)).collect(),
        modules,
        ..Default::default()
    };
    let d = depths(&snapshot);
    assert_eq!(
        d[&snapshot.modules[0].key],
        (3, Some(snapshot.modules[1].key.clone()))
    );
    assert_eq!(d[&snapshot.modules[4].key], (0, None));
}
#[test]
fn depth_ten_thousand_modules_uses_no_recursive_stack_or_stored_chains() {
    const MODULES: usize = 10_000;
    let modules: Vec<_> = (0..MODULES).map(|i| module(&format!("М{i:05}"))).collect();
    let snapshot = Snapshot {
        edges: (0..MODULES - 1)
            .map(|i| edge(&modules[i], &modules[i + 1], 2))
            .collect(),
        modules,
        ..Default::default()
    };
    ops::take();
    adjacency::take_reads();
    let d = depths(&snapshot);
    assert_eq!(d.len(), MODULES);
    assert_eq!(d[&snapshot.modules[0].key].0, u32::try_from(MODULES - 1).unwrap());
    assert_eq!(d[&snapshot.modules[MODULES - 1].key], (0, None));
    // Check O(V + E) through adjacency reads. A chain of MODULES vertices has MODULES - 1 edges, each read
    // once. Every vertex except the starting endpoint enters the queue once.
    assert_eq!(adjacency::take_reads(), MODULES - 1);
    assert_eq!(ops::take(), BTreeMap::from([("depth-enqueue", MODULES - 1)]));
}
#[test]
fn depth_reads_every_edge_of_a_layered_graph_once() {
    const LAYERS: usize = 6;
    const WIDTH: usize = 4;
    let modules: Vec<_> = (0..LAYERS * WIDTH).map(|i| module(&format!("М{i:03}"))).collect();
    // Each vertex calls every vertex in the next layer.
    let edges = (0..LAYERS - 1)
        .flat_map(|layer| {
            let modules = &modules;
            (0..WIDTH).flat_map(move |from| {
                (0..WIDTH).map(move |to| {
                    edge(
                        &modules[layer * WIDTH + from],
                        &modules[(layer + 1) * WIDTH + to],
                        2,
                    )
                })
            })
        })
        .collect();
    let snapshot = Snapshot {
        edges,
        modules,
        ..Default::default()
    };
    ops::take();
    adjacency::take_reads();
    let d = depths(&snapshot);
    assert_eq!(d[&snapshot.modules[0].key].0, u32::try_from(LAYERS - 1).unwrap());
    assert_eq!(d[&snapshot.modules[LAYERS * WIDTH - 1].key].0, 0);
    // There are (LAYERS - 1) * WIDTH * WIDTH edges. The queue starts with the last layer.
    assert_eq!(adjacency::take_reads(), (LAYERS - 1) * WIDTH * WIDTH);
    assert_eq!(
        ops::take(),
        BTreeMap::from([("depth-enqueue", LAYERS * WIDTH - WIDTH)])
    );
}
#[test]
fn server_counts_precise_loop_columns_own_adopted_external_and_contexts() {
    let mut a = module("Форма");
    a.methods[0].context = MethodContext::Client;
    a.methods[0].loops = vec![Span {
        start_line: 2,
        start_col: 0,
        end_line: 2,
        end_col: 20,
    }];
    a.methods.push(Method {
        name: "Сервер".into(),
        context: MethodContext::ServerNoContext,
        name_line: 101,
        line_start: 101,
        line_end: 103,
        ..Default::default()
    });
    let mut b = module("Обмен");
    b.common = Some(CommonModuleProps {
        server_call: true,
        ..Default::default()
    });
    let mut adopted = b.clone();
    adopted.key = ModuleKey::new("П", "CommonModule.База", None);
    adopted.belonging = Belonging::Adopted;
    let mut sites: Vec<_> = (0..3)
        .map(|i| {
            let mut e = edge(&a, &a, 2);
            e.col = i * 25;
            e.method_col = e.col;
            e.to = Target::Internal {
                module: a.key.clone(),
                method: "Сервер".into(),
            };
            e
        })
        .collect();
    sites.push(edge(&a, &b, 3));
    sites.push(edge(&a, &a, 4));
    sites.push(edge(&a, &adopted, 5));
    let snapshot = Snapshot {
        modules: vec![a.clone(), b, adopted],
        edges: sites,
        ..Default::default()
    };
    let calls = &source(&snapshot, &a.key).server_calls;
    assert_eq!(
        calls,
        &vec![ServerCalls {
            method: "Начать".into(),
            line: 1,
            sites: 5,
            in_loop: 1,
            ..Default::default()
        }]
    );
    let mut snapshot = snapshot;
    for (name, expected) in [("BaseServerCall", 6), ("БазаВЫЗОВСЕРВЕРА", 6), ("БазаСервер", 5)]
    {
        let mut e = edge(&a, &a, 6);
        e.to = Target::External {
            module: name.into(),
            method: "Метод".into(),
        };
        snapshot.edges.push(e);
        assert_eq!(source(&snapshot, &a.key).server_calls[0].sites, expected);
        snapshot.edges.pop();
    }
    snapshot.modules[2].common.as_mut().unwrap().server_call = false;
    assert_eq!(source(&snapshot, &a.key).server_calls[0].sites, 4);
}
#[test]
fn pass_through_requires_one_call_simple_body_and_at_most_five_body_lines() {
    let (mut a, b) = (module("Тонкий"), module("Логика"));
    a.common = Some(CommonModuleProps {
        server_call: true,
        ..Default::default()
    });
    a.methods[0].export = true;
    for (complexity, end, count, expected) in [
        (1, 7, 1, 1),
        (1, 8, 1, 0),
        (2, 7, 1, 0),
        (1, 7, 2, 0),
        (1, 7, 0, 0),
    ] {
        a.methods[0].complexity = complexity;
        a.methods[0].line_end = end;
        let snapshot = Snapshot {
            modules: vec![a.clone(), b.clone()],
            edges: (0..count).map(|i| edge(&a, &b, i + 2)).collect(),
            ..Default::default()
        };
        assert_eq!(measured(&snapshot).modules[1].pass_through, expected);
    }
}
#[test]
fn query_reference_has_global_depth_chain_callers_history_and_envy_at_walk_depth_zero() {
    let modules: Vec<_> = ["А", "Б", "В", "Г"].map(module).into();
    let snapshot = Snapshot {
        edges: (2..8)
            .map(|i| edge(&modules[0], &modules[1], i))
            .chain([(1, 2), (2, 3), (3, 0)].map(|(a, b)| edge(&modules[a], &modules[b], 2)))
            .collect(),
        modules,
        ..Default::default()
    };
    let metrics = crate::metrics(&snapshot, &Settings::default(), &BTreeMap::new());
    let mut q = crate::query(&snapshot, &["А.Начать".into()], Direction::Both, 0);
    let h = HistoryInfo {
        modules: vec![ModuleHistory {
            module: snapshot.modules[0].key.clone(),
            wide_commit_share: 0.25,
            ..Default::default()
        }],
        ..Default::default()
    };
    query_reference(&snapshot, &metrics, Some(&h), &mut q);
    assert_eq!(q.roots[0].depth, 0);
    assert_eq!(
        q.reference,
        vec![QueryReference {
            module: snapshot.modules[0].key.clone(),
            method: Some("Начать".into()),
            depth: 0,
            chain: vec![snapshot.modules[0].key.clone()],
            callers: 1,
            wide_commit_share: Some(0.25),
            envy: vec![Envy {
                method: "Начать".into(),
                line: 1,
                target: snapshot.modules[1].key.clone(),
                sites: 6,
                internal_sites: 0,
                ..Default::default()
            }],
            ..Default::default()
        }]
    );
    query_reference(&snapshot, &metrics, None, &mut q);
    assert_eq!(q.reference[0].wide_commit_share, None);
}

#[test]
fn server_place_at_loop_end_is_outside_the_half_open_span() {
    let mut a = module("Клиент");
    a.methods[0].context = MethodContext::Client;
    a.methods[0].loops = vec![Span {
        start_line: 2,
        start_col: 0,
        end_line: 2,
        end_col: 20,
    }];
    let mut e = edge(&a, &a, 2);
    e.col = 20;
    e.to = Target::External {
        module: "ОбменВызовСервера".into(),
        method: "Передать".into(),
    };
    let snapshot = Snapshot {
        modules: vec![a.clone()],
        edges: vec![e],
        ..Default::default()
    };
    assert_eq!(
        source(&snapshot, &a.key).server_calls,
        vec![ServerCalls {
            method: "Начать".into(),
            line: 1,
            sites: 1,
            in_loop: 0,
            ..Default::default()
        }]
    );
}

#[test]
fn query_counts_unique_by_name_callers_including_test_only_and_keeps_global_depth() {
    let mut modules: Vec<_> = ["А", "Б", "В", "Тест"].map(module).into();
    modules[3].role = ProjectRole::Test;
    let mut by_name = edge(&modules[3], &modules[0], 2);
    by_name.kind = EdgeKind::ByName;
    let mut repeat = by_name.clone();
    repeat.line = 3;
    let snapshot = Snapshot {
        edges: vec![
            edge(&modules[0], &modules[1], 2),
            edge(&modules[1], &modules[2], 2),
            by_name,
            repeat,
        ],
        modules,
        ..Default::default()
    };
    let metrics = crate::metrics(&snapshot, &Settings::default(), &BTreeMap::new());
    for mask in ["А", "А.Начать"] {
        let mut q = crate::query(&snapshot, &[mask.into()], Direction::Both, 0);
        query_reference(&snapshot, &metrics, None, &mut q);
        assert_eq!(q.reference[0].callers, 1);
        assert_eq!(q.roots[0].depth, 0);
        assert_eq!(q.reference[0].depth, 2);
        assert_eq!(
            q.reference[0].chain,
            snapshot.modules[..3]
                .iter()
                .map(|m| m.key.clone())
                .collect::<Vec<_>>()
        );
    }
    let mut snapshot = snapshot;
    snapshot.modules[3].role = ProjectRole::Production;
    let mut q = crate::query(&snapshot, &["А.Начать".into()], Direction::Both, 0);
    query_reference(&snapshot, &metrics, None, &mut q);
    assert_eq!(q.reference[0].callers, 1);
}
