use super::*;

fn module(name: &str, lines: u32) -> Module {
    Module {
        key: ModuleKey::new("Проект", &format!("CommonModule.{name}"), None),
        project: "Проект".into(),
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        kind: ModuleKind::CommonModule,
        lines,
        ..Default::default()
    }
}
fn setup(a: u32, b: u32, shared: u32, settings: &HistorySettings) -> HistoryInfo {
    let a_module = module("А", 1000);
    let b_module = module("Б", 1000);
    let mut input = vec![(2, vec![a_module.key.clone(), b_module.key.clone()], 2); shared as usize];
    input.extend(vec![(1, vec![a_module.key.clone()], 1); (a - shared) as usize]);
    input.extend(vec![(1, vec![b_module.key.clone()], 1); (b - shared) as usize]);
    let snapshot = Snapshot {
        modules: vec![a_module.clone(), b_module.clone()],
        ..Default::default()
    };
    let mut info = HistoryInfo {
        modules: vec![
            ModuleHistory {
                module: a_module.key,
                commits: a,
                ..Default::default()
            },
            ModuleHistory {
                module: b_module.key,
                commits: b,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    enrich(&mut info, &snapshot, &GraphMetrics::default(), input, settings);
    info
}

#[test]
fn shared_degree_boundaries_and_no_rounded_comparison() {
    let settings = HistorySettings::default();
    let h = setup(8, 8, 6, &settings);
    assert_eq!((h.pairs[0].shared, h.pairs[0].degree), (6, 0.75));
    assert_eq!(setup(10, 10, 5, &settings).pairs[0].degree, 0.5);
    assert_eq!(setup(10, 10, 4, &settings).pairs, vec![]);
    assert_eq!(setup(5, 5, 4, &settings).pairs, vec![]);
    // Rounding to 0.5 must not classify 5/10.0005 as a strong pair.
    assert_eq!(setup(10000, 10001, 5000, &settings).pairs, vec![]);
    assert!(degree_at_least(1, 2, 0.5));
    assert!(degree_at_least(1, 10, 0.1));
    assert!(degree_at_least(3, 10, 0.3));
    assert!(!degree_at_least(1, 10, 0.10000000000000002));
    assert!(!degree_at_least(1, 2, f64::from_bits(0.5_f64.to_bits() + 1)));
    assert!(degree_at_least(1, u64::MAX, f64::MIN_POSITIVE));
    assert!(!degree_at_least(0, 2, 0.1));
}

#[test]
fn module_thresholds_do_not_aggregate_small_form_with_large_manager() {
    let mut big = module("Крупный", 1000);
    big.owner = "Document.Заказ".into();
    big.kind = ModuleKind::ManagerModule;
    big.part = Some("ManagerModule".into());
    big.key = ModuleKey::new("Проект", &big.owner, big.part.as_deref());
    let mut form = module("Форма", 10);
    form.owner = big.owner.clone();
    form.kind = ModuleKind::FormModule;
    form.part = Some("Form.Форма".into());
    form.key = ModuleKey::new("Проект", &form.owner, form.part.as_deref());
    let often = module("Частый", 1000);
    let settings = HistorySettings {
        hotspot_min_commits: 5,
        hotspot_min_lines: 1000,
        pain_min_commits: 5,
        pain_min_callers: 10,
        wide_commit_objects: 2,
        ..Default::default()
    };
    let snapshot = Snapshot {
        modules: vec![big.clone(), form.clone(), often.clone()],
        ..Default::default()
    };
    let mut info = HistoryInfo {
        modules: vec![
            ModuleHistory {
                module: big.key.clone(),
                commits: 1,
                ..Default::default()
            },
            ModuleHistory {
                module: form.key.clone(),
                commits: 6,
                ..Default::default()
            },
            ModuleHistory {
                module: often.key.clone(),
                commits: 6,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let graph = GraphMetrics {
        modules: vec![
            ModuleMetrics {
                module: big.key.clone(),
                ca_files: 10,
                ..Default::default()
            },
            ModuleMetrics {
                module: form.key.clone(),
                ca_files: 0,
                ..Default::default()
            },
            ModuleMetrics {
                module: often.key.clone(),
                ca_files: 10,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut commits = vec![(2, vec![form.key.clone(), often.key.clone()], 2); 3];
    commits.extend(vec![(1, vec![form.key.clone()], 1); 3]);
    commits.extend(vec![(1, vec![often.key.clone()], 1); 3]);
    commits.push((1, vec![big.key.clone()], 1));
    enrich(&mut info, &snapshot, &graph, commits, &settings);
    let flags: BTreeMap<_, _> = info
        .modules
        .iter()
        .map(|m| (&m.module, (m.hotspot, m.pain, m.wide_commit_share)))
        .collect();
    assert_eq!(flags[&big.key], (false, false, 0.0));
    assert_eq!(flags[&form.key], (false, false, 0.5));
    assert_eq!(flags[&often.key], (true, true, 0.5));
    let big_history = info.modules.iter_mut().find(|m| m.module == big.key).unwrap();
    big_history.commits = 0;
    enrich(&mut info, &snapshot, &graph, [], &settings);
    let big_history = info.modules.iter().find(|m| m.module == big.key).unwrap();
    assert!(!big_history.pain);
    assert_eq!(big_history.wide_commit_share, 0.0);
}

#[test]
fn families_static_links_pair_order_and_permutations() {
    let modules: Vec<_> = ["Заказ", "ЗаказКлиент", "Данные", "Обмен"]
        .map(|n| module(n, 1000))
        .into();
    let mut snapshot = Snapshot {
        modules: modules.clone(),
        edges: vec![{
            let mut edge = crate::tests::edge(&modules[2], &modules[0], 1);
            edge.kind = EdgeKind::ByName;
            edge
        }],
        ..Default::default()
    };
    let mut info = HistoryInfo {
        modules: modules
            .iter()
            .map(|m| ModuleHistory {
                module: m.key.clone(),
                commits: 8,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mut commits = vec![(4, modules.iter().map(|m| m.key.clone()).collect(), 4); 6];
    commits.extend(modules.iter().flat_map(|m| vec![(1, vec![m.key.clone()], 1); 2]));
    enrich(
        &mut info,
        &snapshot,
        &GraphMetrics::default(),
        commits.clone(),
        &HistorySettings::default(),
    );
    assert_eq!(info.pairs.len(), 6);
    assert_eq!(
        info.pairs.iter().map(|p| (&p.a, &p.b)).collect::<Vec<_>>(),
        vec![
            (&modules[2].key, &modules[0].key),
            (&modules[2].key, &modules[1].key),
            (&modules[2].key, &modules[3].key),
            (&modules[0].key, &modules[1].key),
            (&modules[0].key, &modules[3].key),
            (&modules[1].key, &modules[3].key)
        ]
    );
    assert_eq!(
        info.pairs
            .iter()
            .filter(|p| p.same_family)
            .map(|p| (&p.a, &p.b))
            .collect::<Vec<_>>(),
        vec![(&modules[0].key, &modules[1].key)]
    );
    assert_eq!(
        info.pairs
            .iter()
            .filter(|p| p.static_link)
            .map(|p| (&p.a, &p.b))
            .collect::<Vec<_>>(),
        vec![(&modules[2].key, &modules[0].key)]
    );
    let expected = info.clone();
    info.modules.reverse();
    snapshot.modules.reverse();
    commits.reverse();
    enrich(
        &mut info,
        &snapshot,
        &GraphMetrics::default(),
        commits,
        &HistorySettings::default(),
    );
    assert_eq!(info, expected);
}

#[test]
fn exact_strength_sorts_before_keys() {
    let a = module("А", 1);
    let b = module("Б", 1);
    let c = module("В", 1);
    let snapshot = Snapshot {
        modules: vec![a.clone(), b.clone(), c.clone()],
        ..Default::default()
    };
    let mut info = HistoryInfo {
        modules: vec![
            ModuleHistory {
                module: a.key.clone(),
                commits: 10,
                ..Default::default()
            },
            ModuleHistory {
                module: b.key.clone(),
                commits: 10,
                ..Default::default()
            },
            ModuleHistory {
                module: c.key.clone(),
                commits: 9,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut commits = vec![(2, vec![a.key.clone(), b.key.clone()], 2); 5];
    commits.extend(vec![(2, vec![a.key.clone(), c.key.clone()], 2); 5]);
    commits.extend(vec![(1, vec![b.key.clone()], 1); 5]);
    commits.extend(vec![(1, vec![c.key.clone()], 1); 4]);
    enrich(
        &mut info,
        &snapshot,
        &GraphMetrics::default(),
        commits,
        &HistorySettings::default(),
    );
    assert_eq!(
        info.pairs
            .iter()
            .map(|p| (&p.a, &p.b, p.shared, p.degree))
            .collect::<Vec<_>>(),
        vec![(&a.key, &c.key, 5, 0.5263), (&a.key, &b.key, 5, 0.5)]
    );
    info.pairs.reverse();
    info.sort_pairs();
    assert_eq!(info.pairs[0].b, c.key);
}

#[test]
fn large_file_and_object_filters_each_prevent_the_fifth_shared_commit() {
    let modules: Vec<_> = (0..21).map(|i| module(&format!("М{i:02}"), 1)).collect();
    let snapshot = Snapshot {
        modules: modules.clone(),
        ..Default::default()
    };
    let keys: Vec<_> = modules.iter().map(|m| m.key.clone()).collect();
    for (files, count) in [(51, 2), (21, 21)] {
        let mut info = HistoryInfo {
            modules: modules
                .iter()
                .enumerate()
                .map(|(i, m)| ModuleHistory {
                    module: m.key.clone(),
                    commits: if i < 2 { 4 } else { 0 },
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let mut commits = vec![(2, keys[..2].to_vec(), 2); 4];
        // 51 files can include removed or excluded modules. The 21 objects have 21 modules.
        commits.push((files, keys[..count].to_vec(), count));
        enrich(
            &mut info,
            &snapshot,
            &GraphMetrics::default(),
            commits,
            &HistorySettings::default(),
        );
        assert_eq!(info.pairs, vec![], "{files} files, {count} objects");
        assert_eq!(
            info.modules
                .iter()
                .map(|m| m.wide_commit_share)
                .collect::<Vec<_>>(),
            vec![0.0; 21]
        );
    }
}

#[test]
fn degree_rounds_the_integer_fraction_at_a_decimal_half() {
    assert_eq!(
        setup(800, 800, 427, &HistorySettings::default()).pairs[0].degree,
        0.5338
    );
}

#[test]
fn wide_share_preserves_a_single_wide_commit_among_thirty_thousand() {
    let modules: Vec<_> = (0..5).map(|i| module(&format!("М{i}"), 1)).collect();
    let snapshot = Snapshot {
        modules: modules.clone(),
        ..Default::default()
    };
    let mut info = HistoryInfo {
        modules: modules
            .iter()
            .enumerate()
            .map(|(i, m)| ModuleHistory {
                module: m.key.clone(),
                commits: if i == 0 { 30_000 } else { 1 },
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let commits = std::iter::once((5, modules.iter().map(|m| m.key.clone()).collect(), 5))
        .chain(std::iter::repeat_n((1, vec![modules[0].key.clone()], 1), 29_999));
    enrich(
        &mut info,
        &snapshot,
        &GraphMetrics::default(),
        commits,
        &HistorySettings::default(),
    );
    assert_eq!(info.modules[0].wide_commit_share, 1.0 / 30_000.0);
}

#[test]
fn common_families_cross_projects_but_object_parts_keep_the_project() {
    let a = module("ЗаказыКлиент", 1);
    let mut b = module("ЗаказыСервер", 1);
    b.project = "Другой".into();
    b.key = ModuleKey::new(&b.project, &b.owner, None);
    let mut first = module("Заказ", 1);
    first.owner = "Document.Заказ".into();
    first.kind = ModuleKind::ManagerModule;
    first.part = Some("ManagerModule".into());
    first.key = ModuleKey::new(&first.project, &first.owner, first.part.as_deref());
    let mut second = first.clone();
    second.project = "Другой".into();
    second.key = ModuleKey::new(&second.project, &second.owner, second.part.as_deref());
    let modules = vec![a, b, first, second];
    let snapshot = Snapshot {
        modules: modules.clone(),
        ..Default::default()
    };
    let mut info = HistoryInfo {
        modules: modules
            .iter()
            .map(|m| ModuleHistory {
                module: m.key.clone(),
                commits: 5,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    enrich(
        &mut info,
        &snapshot,
        &GraphMetrics::default(),
        vec![(4, modules.iter().map(|m| m.key.clone()).collect(), 4); 5],
        &HistorySettings::default(),
    );
    assert_eq!(
        info.pairs
            .iter()
            .filter(|p| p.same_family)
            .map(|p| (&p.a, &p.b))
            .collect::<Vec<_>>(),
        vec![(&modules[1].key, &modules[0].key)]
    );
}

#[test]
fn hotspot_and_pain_include_exact_thresholds_and_exclude_each_lower_boundary() {
    let cases = [
        ("Граница", 5, 1000, 10, true, true),
        ("МалоПравок", 4, 1000, 10, false, false),
        ("МалоСтрок", 5, 999, 10, false, true),
        ("МалоВызывающих", 5, 1000, 9, true, false),
        ("НетПравок", 0, 1000, 10, false, false),
        ("НетВызывающих", 5, 1000, 0, true, false),
    ];
    let snapshot = Snapshot {
        modules: cases
            .iter()
            .map(|(name, _, lines, _, _, _)| module(name, *lines))
            .collect(),
        ..Default::default()
    };
    let graph = GraphMetrics {
        modules: snapshot
            .modules
            .iter()
            .zip(cases)
            .map(|(m, (_, _, _, callers, _, _))| ModuleMetrics {
                module: m.key.clone(),
                ca_files: callers,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mut info = HistoryInfo {
        modules: snapshot
            .modules
            .iter()
            .zip(cases)
            .map(|(m, (_, commits, _, _, _, _))| ModuleHistory {
                module: m.key.clone(),
                commits,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let commits: Vec<_> = snapshot
        .modules
        .iter()
        .zip(cases)
        .flat_map(|(m, (_, commits, _, _, _, _))| vec![(1, vec![m.key.clone()], 1); commits as usize])
        .collect();
    enrich(
        &mut info,
        &snapshot,
        &graph,
        commits,
        &HistorySettings {
            hotspot_min_commits: 5,
            hotspot_min_lines: 1000,
            pain_min_commits: 5,
            pain_min_callers: 10,
            ..Default::default()
        },
    );
    for (m, (_, commits, _, _, hotspot, pain)) in snapshot.modules.iter().zip(cases) {
        let actual = info.modules.iter().find(|h| h.module == m.key).unwrap();
        assert_eq!(
            (
                actual.commits,
                actual.hotspot,
                actual.pain,
                actual.wide_commit_share
            ),
            (commits, hotspot, pain, 0.0),
            "{}",
            m.name
        );
    }
}

#[test]
fn pair_sort_uses_exact_strength_when_displayed_degrees_are_equal() {
    let a = module("А", 1);
    let weak = module("Б", 1);
    let strong = module("Я", 1);
    let snapshot = Snapshot {
        modules: vec![a.clone(), weak.clone(), strong.clone()],
        ..Default::default()
    };
    let mut info = HistoryInfo {
        modules: vec![
            ModuleHistory {
                module: a.key.clone(),
                commits: 10000,
                ..Default::default()
            },
            ModuleHistory {
                module: weak.key.clone(),
                commits: 10001,
                ..Default::default()
            },
            ModuleHistory {
                module: strong.key.clone(),
                commits: 10000,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut commits: Vec<_> = (0..5)
        .flat_map(|_| {
            [
                (2, vec![a.key.clone(), weak.key.clone()], 2),
                (2, vec![a.key.clone(), strong.key.clone()], 2),
            ]
        })
        .collect();
    commits.extend(vec![(1, vec![a.key.clone()], 1); 9990]);
    commits.extend(vec![(1, vec![weak.key.clone()], 1); 9996]);
    commits.extend(vec![(1, vec![strong.key.clone()], 1); 9995]);
    enrich(
        &mut info,
        &snapshot,
        &GraphMetrics::default(),
        commits,
        &HistorySettings {
            coupling_min_degree: 0.0004,
            ..Default::default()
        },
    );
    // 10/20000 > 10/20001 even though both display as 0.0005.
    assert_eq!(
        info.pairs.iter().map(|p| (&p.b, p.degree)).collect::<Vec<_>>(),
        vec![(&strong.key, 0.0005), (&weak.key, 0.0005)]
    );
    let expected = info.pairs.clone();
    info.pairs.reverse();
    info.sort_pairs();
    assert_eq!(info.pairs, expected);
}

#[test]
fn commit_filter_includes_exact_file_and_object_limits_and_excludes_next() {
    let modules: Vec<_> = (0..21).map(|i| module(&format!("М{i:02}"), 1)).collect();
    let snapshot = Snapshot {
        modules: modules.clone(),
        ..Default::default()
    };
    let keys: Vec<_> = modules.iter().map(|m| m.key.clone()).collect();
    let settings = HistorySettings {
        coupling_min_shared: 1,
        wide_commit_objects: 2,
        ..Default::default()
    };
    for (files, objects, included) in [(50, 2, true), (20, 20, true), (51, 2, false), (21, 21, false)] {
        let mut info = HistoryInfo {
            modules: modules
                .iter()
                .enumerate()
                .map(|(i, m)| ModuleHistory {
                    module: m.key.clone(),
                    commits: u32::from(included && i < objects),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        enrich(
            &mut info,
            &snapshot,
            &GraphMetrics::default(),
            [(files, keys[..objects].to_vec(), objects)],
            &settings,
        );
        let expected_pairs: Vec<_> = (0..objects)
            .flat_map(|a| (a + 1..objects).map(move |b| (a, b)))
            .map(|(a, b)| ChangePair {
                a: keys[a].clone(),
                b: keys[b].clone(),
                shared: 1,
                degree: 1.0,
                ..Default::default()
            })
            .collect();
        assert_eq!(
            info.pairs,
            if included { expected_pairs } else { vec![] },
            "{files} files, {objects} objects"
        );
        assert_eq!(
            info.modules
                .iter()
                .map(|m| (m.commits, m.wide_commit_share))
                .collect::<Vec<_>>(),
            (0..21)
                .map(|i| if included && i < objects {
                    (1, 1.0)
                } else {
                    (0, 0.0)
                })
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn oversized_commits_preserve_existing_shared_counts_and_wide_share() {
    let modules: Vec<_> = (0..21).map(|i| module(&format!("М{i:02}"), 1)).collect();
    let snapshot = Snapshot {
        modules: modules.clone(),
        ..Default::default()
    };
    let keys: Vec<_> = modules.iter().map(|m| m.key.clone()).collect();
    let settings = HistorySettings {
        coupling_min_shared: 1,
        wide_commit_objects: 3,
        ..Default::default()
    };
    let initial = HistoryInfo {
        modules: modules
            .iter()
            .enumerate()
            .map(|(i, m)| ModuleHistory {
                module: m.key.clone(),
                commits: u32::from(i < 2),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mut baseline = initial.clone();
    enrich(
        &mut baseline,
        &snapshot,
        &GraphMetrics::default(),
        [(2, keys[..2].to_vec(), 2)],
        &settings,
    );
    assert_eq!(
        baseline.pairs,
        vec![ChangePair {
            a: keys[0].clone(),
            b: keys[1].clone(),
            shared: 1,
            degree: 1.0,
            ..Default::default()
        }]
    );
    assert_eq!(
        baseline
            .modules
            .iter()
            .map(|m| (m.commits, m.wide_commit_share))
            .collect::<Vec<_>>(),
        (0..21).map(|i| (u32::from(i < 2), 0.0)).collect::<Vec<_>>()
    );
    for (files, objects) in [(51, 3), (21, 21)] {
        let mut info = initial.clone();
        enrich(
            &mut info,
            &snapshot,
            &GraphMetrics::default(),
            [
                (2, keys[..2].to_vec(), 2),
                (files, keys[..objects].to_vec(), objects),
            ],
            &settings,
        );
        assert_eq!(info, baseline, "{files} files, {objects} objects");
    }
}
