use super::*;
use std::collections::BTreeMap;

mod caller_matching;
mod more_regressions;
mod regressions;
mod split_matching;

fn key(name: &str) -> ModuleKey {
    ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None)
}

fn method(name: &str, body: &str) -> Method {
    Method {
        name: name.into(),
        kind: MethodKind::Procedure,
        export: true,
        line_start: 1,
        line_end: 3,
        name_line: 1,
        name_col: 10,
        body_hash: body.into(),
        signature_hash: format!("сигнатура-{name}"),
        ..Default::default()
    }
}

fn module(name: &str, methods: Vec<Method>) -> Module {
    Module {
        key: key(name),
        project: "Рабочий".into(),
        role: ProjectRole::Production,
        kind: ModuleKind::CommonModule,
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        path: format!("Рабочий/src/CommonModules/{name}/Module.bsl"),
        belonging: Belonging::Own,
        lines: 10,
        methods,
        ..Default::default()
    }
}

fn object_module(name: &str, kind: ModuleKind) -> Module {
    let mut m = module(name, vec![method("Обработать", "тело")]);
    let part = if kind == ModuleKind::ManagerModule {
        "ManagerModule"
    } else {
        "ObjectModule"
    };
    m.owner = format!("Document.{name}");
    m.part = Some(part.into());
    m.key = ModuleKey::new(&m.project, &m.owner, Some(part));
    m.kind = kind;
    m.uuid = Some("общий-uuid-объекта".into());
    m
}

fn snapshot(modules: Vec<Module>, edges: Vec<Edge>) -> Snapshot {
    Snapshot {
        object_belongings: Default::default(),
        subsystems: vec![],
        revision: Revision {
            sha: None,
            dirty: false,
            label: "revision".into(),
        },
        projects: Vec::new(),
        modules,
        edges,
        unresolved: Vec::new(),
        unparsed: Vec::new(),
        discrepancies: Vec::new(),
        unclassified_receivers: 0,
    }
}

fn edge(from: &Module, to: &Module, target_method: &str, line: u32) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Both,
        from_module: Some(from.key.clone()),
        from_method: Some("Вызвать".into()),
        from_object: None,
        to: Target::Internal {
            module: to.key.clone(),
            method: target_method.into(),
        },
        file: from.path.clone(),
        line,
        col: 0,
        method_line: line,
        method_col: 10,
        method_end_col: 20,
    }
}

fn metrics(modules: Vec<ModuleMetrics>) -> GraphMetrics {
    GraphMetrics {
        components: Default::default(),
        modules,
        ..Default::default()
    }
}

fn measured(module: &Module) -> ModuleMetrics {
    ModuleMetrics {
        module: module.key.clone(),
        topic_source: TopicSource::Lcom4,
        lines: module.lines,
        methods: module.methods.len() as u32,
        exports: module.methods.iter().filter(|m| m.export).count() as u32,
        ..Default::default()
    }
}

fn compare(base: &Snapshot, head: &Snapshot) -> DiffResult {
    diff(base, &metrics(Vec::new()), head, &metrics(Vec::new()), &[])
}

#[test]
fn identical_and_empty_snapshots_have_no_changes() {
    // Nothing disappeared. Deltas and warnings are empty.
    let empty = snapshot(Vec::new(), Vec::new());
    let a = module("А", vec![method("Метод", "тело")]);
    for s in [empty, snapshot(vec![a], Vec::new())] {
        let result = compare(&s, &s);
        assert_eq!(result.modules_added, Vec::<ModuleKey>::new());
        assert_eq!(result.modules_removed, Vec::<ModuleKey>::new());
        assert_eq!(result.modules_changed, Vec::<ModuleKey>::new());
        assert_eq!(result.methods_moved, Vec::<MovedMethod>::new());
        assert_eq!(result.metric_deltas, Vec::<MetricDelta>::new());
        assert_eq!(result.exports_changed, Vec::<ExportChange>::new());
        assert_eq!(result.sites_added, Vec::<Edge>::new());
        assert_eq!(result.sites_removed, Vec::<Edge>::new());
    }
}

#[test]
fn uuid_rename_is_same_module_for_edges_sites_cycles_and_metrics() {
    let mut a = module("Старый", vec![method("Метод", "тело")]);
    a.uuid = Some("uuid".into());
    let mut b = module("Новый", a.methods.clone());
    b.uuid = a.uuid.clone();
    let caller = module("Клиент", Vec::new());
    let base = snapshot(
        vec![a.clone(), caller.clone()],
        vec![edge(&caller, &a, "Метод", 3), edge(&a, &caller, "Вызвать", 4)],
    );
    let head = snapshot(
        vec![caller.clone(), b.clone()],
        vec![edge(&caller, &b, "метод", 30), edge(&b, &caller, "Вызвать", 40)],
    );
    let cycle = |m: &Module| Cycle {
        modules: vec![m.key.clone(), caller.key.clone()],
        edges: Vec::new(),
    };
    let mut before = metrics(vec![measured(&a), measured(&caller)]);
    before.cycles.push(cycle(&a));
    let mut after = metrics(vec![measured(&b), measured(&caller)]);
    after.cycles.push(cycle(&b));
    let result = diff(&base, &before, &head, &after, &[]);
    // A rename preserves both edge endpoints and cycle membership.
    assert_eq!(
        result.modules_renamed,
        vec![Renamed {
            from: a.key.clone(),
            to: b.key.clone(),
            uuid: "uuid".into()
        }]
    );
    assert_eq!(result.modules_added, Vec::<ModuleKey>::new());
    assert_eq!(result.modules_removed, Vec::<ModuleKey>::new());
    assert_eq!(result.methods_moved, Vec::<MovedMethod>::new());
    assert_eq!(result.modules_changed, Vec::<ModuleKey>::new());
    assert_eq!(result.edges_added, Vec::<ModuleEdgeDelta>::new());
    assert_eq!(result.edges_removed, Vec::<ModuleEdgeDelta>::new());
    assert_eq!(result.sites_added, Vec::<Edge>::new());
    assert_eq!(result.sites_removed, Vec::<Edge>::new());
    assert_eq!(result.cycles_added, Vec::<Cycle>::new());
    assert_eq!(result.cycles_removed, Vec::<Cycle>::new());
    assert_eq!(
        result.metric_deltas,
        vec![MetricDelta {
            relation: DeltaRelation::Renamed,
            base_module: Some(a.key),
            head_module: Some(b.key),
            base: Some(before.modules[0].clone()),
            head: Some(after.modules[0].clone())
        }]
    );
}

#[test]
fn uuid_matching_distinguishes_manager_object_project_and_ambiguity() {
    let manager = object_module("Старый", ModuleKind::ManagerModule);
    let object = object_module("Старый", ModuleKind::ObjectModule);
    let new_manager = object_module("Новый", ModuleKind::ManagerModule);
    let new_object = object_module("Новый", ModuleKind::ObjectModule);
    let matched = match_revisions(
        &snapshot(vec![object.clone(), manager.clone()], Vec::new()),
        &snapshot(vec![new_manager.clone(), new_object.clone()], Vec::new()),
        &[],
    );
    assert_eq!(
        matched.modules_matched,
        vec![
            ModuleMatch {
                base: manager.key.clone(),
                head: new_manager.key
            },
            ModuleMatch {
                base: object.key,
                head: new_object.key
            }
        ]
    );
    // Two candidates of the same kind with the same UUID are ambiguous.
    let duplicate = object_module("Второй", ModuleKind::ManagerModule);
    let mut alien = object_module("Чужой", ModuleKind::ManagerModule);
    alien.project = "Другой".into();
    alien.key = ModuleKey::new(&alien.project, &alien.owner, alien.part.as_deref());
    let head = snapshot(
        vec![duplicate.clone(), manager.clone(), alien.clone()],
        Vec::new(),
    );
    let old = object_module("Удалённый", ModuleKind::ManagerModule);
    let matched = match_revisions(&snapshot(vec![old.clone()], Vec::new()), &head, &[]);
    assert_eq!(matched.modules_matched, Vec::<ModuleMatch>::new());
    assert_eq!(matched.modules_removed, vec![old.key]);
    let mut added = vec![duplicate.key, manager.key, alien.key];
    added.sort();
    assert_eq!(matched.modules_added, added);
}

#[test]
fn same_key_wins_over_uuid_and_missing_uuid_never_matches() {
    let mut a = module("А", Vec::new());
    a.uuid = Some("старый".into());
    let mut b = a.clone();
    b.uuid = Some("новый".into());
    let no_uuid = module("БезUuid", Vec::new());
    let empty_uuid = {
        let mut m = module("ПустойUuid", Vec::new());
        m.uuid = Some(String::new());
        m
    };
    let matched = match_revisions(
        &snapshot(vec![a.clone(), no_uuid.clone()], Vec::new()),
        &snapshot(vec![b.clone(), empty_uuid.clone()], Vec::new()),
        &[],
    );
    assert_eq!(
        matched.modules_matched,
        vec![ModuleMatch {
            base: a.key,
            head: b.key
        }]
    );
    assert_eq!(matched.modules_removed, vec![no_uuid.key]);
    assert_eq!(matched.modules_added, vec![empty_uuid.key]);
}

#[test]
fn moves_use_all_three_bases_and_keep_retained_methods() {
    let exact = method("Точный", "тело1");
    let name = method("Имя", "тело2");
    let mut similar = method("Раньше", "тело3");
    similar.body_sketch = vec![1, 2, 3];
    let retained = method("НаМесте", "тело4");
    let donor = module(
        "Донор",
        vec![exact.clone(), name.clone(), similar.clone(), retained.clone()],
    );
    let mut new_name = name.clone();
    new_name.name = "ИМЯ".into();
    new_name.body_hash = "изменено".into();
    let mut new_similar = method("Теперь", "другое-тело");
    new_similar.body_sketch = vec![1, 2, 4];
    let dest = module(
        "Получатель",
        vec![exact.clone(), new_name.clone(), new_similar.clone()],
    );
    let kept = module("Донор", vec![retained]);
    let matched = match_revisions(
        &snapshot(vec![donor.clone()], Vec::new()),
        &snapshot(vec![kept, dest.clone()], Vec::new()),
        &[],
    );
    // The sketches share {1,2} out of {1,2,3,4}, so similarity is 2/4 = 0.5.
    let mut expected = vec![
        MovedMethod {
            method: exact.name,
            from: donor.key.clone(),
            to: dest.key.clone(),
            to_method: "Точный".into(),
            basis: MoveBasis::NameAndBody,
            base_line: 1,
            line: 1,
        },
        MovedMethod {
            method: name.name,
            from: donor.key.clone(),
            to: dest.key.clone(),
            to_method: new_name.name,
            basis: MoveBasis::Name,
            base_line: 1,
            line: 1,
        },
        MovedMethod {
            method: similar.name,
            from: donor.key,
            to: dest.key,
            to_method: new_similar.name,
            basis: MoveBasis::Similarity,
            base_line: 1,
            line: 1,
        },
    ];
    expected.sort();
    assert_eq!(matched.methods_moved, expected);
    assert_eq!(matched.modules_split, Vec::<Split>::new());
    assert_eq!(split_topic_hints(&matched), BTreeMap::new());
}

#[test]
fn ambiguous_names_and_low_or_empty_similarity_do_not_move() {
    let mut a = method("Повтор", "а");
    a.body_sketch = vec![1, 2, 3];
    let mut b = method("Повтор", "б");
    b.body_sketch = vec![4, 5, 6];
    let mut c = method("Переименован", "в");
    c.body_sketch = vec![1, 7, 8];
    let matched = match_revisions(
        &snapshot(vec![module("А", vec![a]), module("Б", vec![b])], Vec::new()),
        &snapshot(
            vec![module("В", vec![method("Повтор", "д"), c, method("Пустой", "е")])],
            Vec::new(),
        ),
        &[],
    );
    // The missing name is ambiguous and sketch similarity is 1/5 < 0.5.
    assert_eq!(matched.methods_moved, Vec::<MovedMethod>::new());
}

#[test]
fn similarity_is_greedy_one_to_one_with_name_tie_breaking() {
    let mut a = method("Альфа", "а");
    a.body_sketch = vec![1, 2];
    let mut b = method("Бета", "б");
    b.body_sketch = vec![1, 2];
    let mut c = method("Гамма", "в");
    c.body_sketch = vec![1, 2, 3];
    let mut d = method("Дельта", "г");
    d.body_sketch = vec![1, 2];
    let old = module("Старый", vec![b.clone(), a.clone()]);
    let new = module("Новый", vec![d.clone(), c.clone()]);
    let matched = match_revisions(
        &snapshot(vec![old.clone()], Vec::new()),
        &snapshot(vec![new.clone()], Vec::new()),
        &[],
    );
    // Delta (1) beats Gamma (2/3) despite sorting later by name.
    // Alpha wins a tie on the base side.
    assert_eq!(
        matched.methods_moved,
        vec![
            MovedMethod {
                method: a.name,
                from: old.key.clone(),
                to: new.key.clone(),
                to_method: d.name,
                basis: MoveBasis::Similarity,
                base_line: 1,
                line: 1,
            },
            MovedMethod {
                method: b.name,
                from: old.key,
                to: new.key,
                to_method: c.name,
                basis: MoveBasis::Similarity,
                base_line: 1,
                line: 1,
            },
        ]
    );
}

#[test]
fn exact_match_precedes_unique_name_and_similarity() {
    let mut a = method("Метод", "точное");
    a.body_sketch = vec![1, 2, 3];
    let mut same_body = a.clone();
    same_body.name = "МЕТОД".into();
    let changed = method("Метод", "изменённое");
    let old = module("Старый", vec![a]);
    let exact = module("ЯТочный", vec![same_body]);
    let other = module("АИзменённый", vec![changed]);
    let m = match_revisions(
        &snapshot(vec![old.clone()], Vec::new()),
        &snapshot(vec![other, exact.clone()], Vec::new()),
        &[],
    );
    assert_eq!(
        m.methods_moved,
        vec![MovedMethod {
            method: "Метод".into(),
            from: old.key,
            to: exact.key,
            to_method: "МЕТОД".into(),
            basis: MoveBasis::NameAndBody,
            base_line: 1,
            line: 1,
        }]
    );
}

#[test]
fn split_into_two_and_eight_modules_produces_base_topic_names() {
    for count in [2, 8] {
        let methods: Vec<_> = (0..count)
            .map(|i| method(&format!("Метод{i}"), &format!("тело{i}")))
            .collect();
        let donor = module("Заплаты", methods.clone());
        let destinations: Vec<_> = methods
            .iter()
            .enumerate()
            .map(|(i, m)| module(&format!("ЗаплатыТема{i}"), vec![m.clone()]))
            .collect();
        let matched = match_revisions(
            &snapshot(vec![donor.clone()], Vec::new()),
            &snapshot(destinations.clone(), Vec::new()),
            &[],
        );
        // Each method moves to a separate new module, giving count methods and count original topics.
        assert_eq!(
            matched.modules_split,
            vec![Split {
                from: donor.key.clone(),
                into: destinations.iter().map(|m| m.key.clone()).collect(),
                methods: count
            }]
        );
        let hints: BTreeMap<_, _> = methods
            .iter()
            .zip(&destinations)
            .map(|(m, d)| (format!("{}#{}", donor.key, m.name), d.name.clone()))
            .collect();
        assert_eq!(split_topic_hints(&matched), hints);
    }
}

#[test]
fn surviving_donor_can_split_but_retained_method_has_no_hint() {
    let a = method("А", "а");
    let b = method("Б", "б");
    let retained = method("Остался", "в");
    let donor = module("Донор", vec![a.clone(), b.clone(), retained.clone()]);
    let dest_a = module("А", vec![a]);
    let dest_b = module("Б", vec![b]);
    let m = match_revisions(
        &snapshot(vec![donor.clone()], Vec::new()),
        &snapshot(
            vec![module("Донор", vec![retained]), dest_a.clone(), dest_b.clone()],
            Vec::new(),
        ),
        &[],
    );
    assert_eq!(
        m.modules_split,
        vec![Split {
            from: donor.key.clone(),
            into: vec![dest_a.key, dest_b.key],
            methods: 2
        }]
    );
    assert_eq!(
        split_topic_hints(&m),
        BTreeMap::from([
            (format!("{}#А", donor.key), "А".into()),
            (format!("{}#Б", donor.key), "Б".into())
        ])
    );
}

#[test]
fn changed_modules_follow_only_contract_fields() {
    let mut a = module("А", vec![method("Первый", "тело1"), method("Второй", "тело2")]);
    a.common = Some(CommonModuleProps {
        server: true,
        client_managed: false,
        client_ordinary: false,
        external_connection: false,
        server_call: false,
        global: false,
        privileged: false,
        return_values_reuse: "DontUse".into(),
    });
    let base = snapshot(vec![a.clone()], Vec::new());
    let mut cosmetic = a.clone();
    cosmetic.methods.reverse();
    cosmetic.methods[0].line_start = 20;
    cosmetic.path = "другой/путь.bsl".into();
    assert_eq!(
        compare(&base, &snapshot(vec![cosmetic], Vec::new())).modules_changed,
        Vec::<ModuleKey>::new()
    );
    for change in 0..7 {
        let mut b = a.clone();
        match change {
            0 => b.methods.push(method("Новый", "новое")),
            1 => {
                b.methods.pop();
            }
            2 => b.methods[0].body_hash = "новое".into(),
            3 => b.methods[0].signature_hash = "новое".into(),
            4 => b.lines += 1,
            5 => b.common.as_mut().unwrap().global = true,
            _ => b.common = None,
        }
        assert_eq!(
            compare(&base, &snapshot(vec![b], Vec::new())).modules_changed,
            vec![a.key.clone()]
        );
    }
}

#[test]
fn graph_pairs_and_site_multisets_ignore_line_shift_and_keep_multiplicity() {
    let a = module("А", Vec::new());
    let b = module("Б", Vec::new());
    let c = module("В", Vec::new());
    let ab = edge(&a, &b, "Метод", 2);
    let ac = edge(&a, &c, "Метод", 3);
    let mut shifted = ab.clone();
    shifted.line = 200;
    shifted.method_line = 200;
    shifted.col = 5;
    shifted.method_col = 20;
    shifted.source = EdgeSource::Own;
    let ba = edge(&b, &a, "Метод", 300);
    let ba_second = edge(&b, &a, "Метод", 301);
    let ac_second = edge(&a, &c, "Метод", 4);
    let ac_third = edge(&a, &c, "Метод", 5);
    let mut extra = shifted.clone();
    extra.line = 201;
    extra.method_line = 201;
    let base = snapshot(
        vec![a.clone(), b.clone(), c.clone()],
        vec![ab, ac.clone(), ac_second.clone(), ac_third.clone()],
    );
    let head = snapshot(
        base.modules.clone(),
        vec![extra.clone(), shifted, ba.clone(), ba_second.clone()],
    );
    let result = compare(&base, &head);
    // The a-to-b edge gains one call, the a-to-c edge disappears and the b-to-a edge appears.
    assert_eq!(
        result.edges_added,
        vec![ModuleEdgeDelta {
            from: b.key.clone(),
            to: a.key.clone(),
            sites: 2
        }]
    );
    assert_eq!(
        result.edges_removed,
        vec![ModuleEdgeDelta {
            from: a.key,
            to: c.key,
            sites: 3
        }]
    );
    assert_eq!(
        result.sites_added,
        vec![extra.clone(), ba.clone(), ba_second.clone()]
    );
    assert_eq!(result.sites_removed, vec![ac, ac_second, ac_third]);
    let reverse = compare(&head, &base);
    assert_eq!(reverse.sites_removed, vec![extra, ba, ba_second]);
}

#[test]
fn working_graph_excludes_tests_internal_by_name_metadata_and_external() {
    let a = module("А", Vec::new());
    let b = module("Б", Vec::new());
    let mut test = module("Тест", Vec::new());
    test.role = ProjectRole::Test;
    let mut by_name = edge(&a, &b, "М", 1);
    by_name.kind = EdgeKind::ByName;
    let mut metadata = edge(&a, &b, "М", 2);
    metadata.kind = EdgeKind::Metadata;
    metadata.from_module = None;
    let mut external = edge(&a, &b, "М", 3);
    external.to = Target::External {
        module: "База".into(),
        method: "М".into(),
    };
    let sites = vec![
        by_name,
        metadata,
        external,
        edge(&test, &a, "М", 4),
        edge(&a, &test, "М", 5),
        edge(&a, &a, "М", 6),
    ];
    let head = snapshot(vec![a, b, test], sites.clone());
    let r = compare(&snapshot(head.modules.clone(), Vec::new()), &head);
    assert_eq!(r.edges_added, Vec::<ModuleEdgeDelta>::new());
    assert_eq!(r.sites_added.len(), 6);
    let mut expected = sites;
    expected.sort_by_key(|e| (e.file.clone(), e.method_line, e.method_col, e.to.clone()));
    assert_eq!(r.sites_added, expected);
}

#[test]
fn site_identity_uses_module_fallback_but_preserves_target_and_kind() {
    let a = module("А", Vec::new());
    let b = module("Б", Vec::new());
    let original = edge(&a, &b, "Цель", 1);
    for change in 0..4 {
        let mut new = original.clone();
        match change {
            0 => new.from_method = Some("Другой".into()),
            1 => {
                new.to = Target::Internal {
                    module: b.key.clone(),
                    method: "ДругаяЦель".into(),
                }
            }
            2 => new.kind = EdgeKind::ByName,
            _ => new.from_module = Some(b.key.clone()),
        }
        let result = compare(
            &snapshot(vec![a.clone(), b.clone()], vec![original.clone()]),
            &snapshot(vec![a.clone(), b.clone()], vec![new.clone()]),
        );
        if change == 0 {
            assert_eq!(result.sites_added, Vec::<Edge>::new());
            assert_eq!(result.sites_removed, Vec::<Edge>::new());
        } else {
            assert_eq!(result.sites_added, vec![new]);
            assert_eq!(result.sites_removed, vec![original.clone()]);
        }
    }
}

#[test]
fn cycles_compare_module_sets_and_keep_original_side_details() {
    let a = module("А", Vec::new());
    let b = module("Б", Vec::new());
    let c = module("В", Vec::new());
    let s = snapshot(vec![a.clone(), b.clone(), c.clone()], Vec::new());
    let old = Cycle {
        modules: vec![a.key.clone(), b.key.clone()],
        edges: vec![CycleEdge {
            from: a.key.clone(),
            to: b.key.clone(),
            sites: 1,
        }],
    };
    let new = Cycle {
        modules: vec![a.key, c.key],
        edges: Vec::new(),
    };
    let mut bm = metrics(Vec::new());
    bm.cycles.push(old.clone());
    let mut hm = metrics(Vec::new());
    hm.cycles.push(new.clone());
    let r = diff(&s, &bm, &s, &hm, &[]);
    assert_eq!(r.cycles_added, vec![new]);
    assert_eq!(r.cycles_removed, vec![old.clone()]);
    let mut same_set = old;
    same_set.modules.reverse();
    same_set.edges.clear();
    hm.cycles = vec![same_set];
    let r = diff(&s, &bm, &s, &hm, &[]);
    assert_eq!(r.cycles_added, Vec::<Cycle>::new());
    assert_eq!(r.cycles_removed, Vec::<Cycle>::new());
}

#[test]
fn metric_neighbors_use_union_of_graphs_and_only_five_metrics() {
    let a = module("А", Vec::new());
    let mut changed_a = a.clone();
    changed_a.lines += 1;
    let b = module("Б", Vec::new());
    let c = module("В", Vec::new());
    let d = module("Г", Vec::new());
    let far = module("Далёкий", Vec::new());
    let base = snapshot(
        vec![a.clone(), b.clone(), c.clone(), d.clone(), far.clone()],
        vec![edge(&b, &a, "М", 1), edge(&a, &d, "М", 2)],
    );
    let head = snapshot(
        vec![changed_a.clone(), b.clone(), c.clone(), d.clone(), far.clone()],
        vec![edge(&a, &c, "М", 1)],
    );
    let bm = metrics(base.modules.iter().map(measured).collect());
    let mut hm = metrics(head.modules.iter().map(measured).collect());
    hm.modules[1].ce = 0;
    hm.modules[1].ca_sites = 2;
    hm.modules[2].ca_files = 1;
    hm.modules[3].ce_sites = 5;
    hm.modules[4].topic_count = 3;
    let r = diff(&base, &bm, &head, &hm, &[]);
    // The neighbor changes from b to c. For d, only ce_sites changes. The distant module is unrelated.
    assert_eq!(
        r.metric_deltas,
        vec![
            MetricDelta {
                relation: DeltaRelation::Changed,
                base_module: Some(a.key.clone()),
                head_module: Some(a.key),
                base: Some(bm.modules[0].clone()),
                head: Some(hm.modules[0].clone())
            },
            MetricDelta {
                relation: DeltaRelation::Neighbor,
                base_module: Some(b.key.clone()),
                head_module: Some(b.key),
                base: Some(bm.modules[1].clone()),
                head: Some(hm.modules[1].clone())
            },
            MetricDelta {
                relation: DeltaRelation::Neighbor,
                base_module: Some(c.key.clone()),
                head_module: Some(c.key),
                base: Some(bm.modules[2].clone()),
                head: Some(hm.modules[2].clone())
            },
        ]
    );
}

#[test]
fn added_removed_modules_and_neighbors_have_correct_metric_sides() {
    let old = module("Удалён", Vec::new());
    let new = module("Добавлен", Vec::new());
    let neighbor = module("Сосед", Vec::new());
    let base = snapshot(
        vec![old.clone(), neighbor.clone()],
        vec![edge(&neighbor, &old, "М", 1)],
    );
    let head = snapshot(
        vec![new.clone(), neighbor.clone()],
        vec![edge(&new, &neighbor, "М", 1)],
    );
    let mut bm = metrics(vec![measured(&old), measured(&neighbor)]);
    bm.modules[1].ce = 1;
    let mut hm = metrics(vec![measured(&new), measured(&neighbor)]);
    hm.modules[1].ca_files = 1;
    let r = diff(&base, &bm, &head, &hm, &[]);
    // Added modules have only head data, removed ones only base data. The shared neighbor has both.
    let mut expected = vec![
        MetricDelta {
            relation: DeltaRelation::Removed,
            base_module: Some(old.key),
            head_module: None,
            base: Some(bm.modules[0].clone()),
            head: None,
        },
        MetricDelta {
            relation: DeltaRelation::Added,
            base_module: None,
            head_module: Some(new.key),
            base: None,
            head: Some(hm.modules[0].clone()),
        },
        MetricDelta {
            relation: DeltaRelation::Neighbor,
            base_module: Some(neighbor.key.clone()),
            head_module: Some(neighbor.key),
            base: Some(bm.modules[1].clone()),
            head: Some(hm.modules[1].clone()),
        },
    ];
    expected.sort_by_key(|d| (d.base_module.clone(), d.head_module.clone(), d.relation.clone()));
    assert_eq!(r.metric_deltas, expected);
}

fn unbound(
    from: &Module,
    receiver: &str,
    target_method: &str,
    missing_method: bool,
    line: u32,
) -> UnboundCall {
    UnboundCall {
        from_module: from.key.clone(),
        from_method: Some("Обработать".into()),
        receiver: receiver.into(),
        method: target_method.into(),
        file: from.path.clone(),
        line,
        col: 0,
        missing_method,
    }
}

#[test]
fn deleted_module_call_is_found_in_form_without_graph_edge() {
    let removed = module("Заплаты", vec![method("Выполнить", "тело")]);
    let mut form = module("Форма", Vec::new());
    form.kind = ModuleKind::FormModule;
    let base = snapshot(vec![removed, form.clone()], Vec::new());
    let head = snapshot(vec![form.clone()], Vec::new());
    let call = unbound(&form, "ЗАПЛАТЫ", "Выполнить", false, 514);
    let r = diff(&base, &metrics(Vec::new()), &head, &metrics(Vec::new()), &[call]);
    assert_eq!(
        r.removed_calls,
        vec![RemovedCall {
            kind: RemovedKind::Module,
            module: "ЗАПЛАТЫ".into(),
            target: Some(key("Заплаты")),
            method: "Выполнить".into(),
            file: form.path.clone(),
            line: 514,
            from_module: form.key.clone(),
            from_method: Some("Обработать".into()),
        }]
    );
    // The local receiver is absent from head_unbound. Without a candidate there is no finding.
    assert_eq!(compare(&base, &head).removed_calls, Vec::<RemovedCall>::new());
}

#[test]
fn removed_export_method_requires_missing_method_and_base_export() {
    let mut private = method("Внутренний", "другое");
    private.export = false;
    let old = module("Заплаты", vec![method("Экспортный", "тело"), private]);
    let new = module("Заплаты", Vec::new());
    let form = module("Форма", Vec::new());
    let calls = vec![
        unbound(&form, "заплаты", "ЭКСПОРТНЫЙ", true, 2),
        unbound(&form, "Заплаты", "Внутренний", true, 3),
        unbound(&form, "Заплаты", "НеБыло", true, 4),
        unbound(&form, "Заплаты", "Экспортный", false, 5),
        unbound(&form, "Внешний", "Метод", false, 6),
    ];
    let r = diff(
        &snapshot(vec![old, form.clone()], Vec::new()),
        &metrics(Vec::new()),
        &snapshot(vec![new, form.clone()], Vec::new()),
        &metrics(Vec::new()),
        &calls,
    );
    assert_eq!(
        r.removed_calls,
        vec![RemovedCall {
            kind: RemovedKind::Method,
            module: "заплаты".into(),
            target: Some(key("Заплаты")),
            method: "ЭКСПОРТНЫЙ".into(),
            file: form.path,
            line: 2,
            from_module: form.key,
            from_method: Some("Обработать".into()),
        }]
    );
}

#[test]
fn removed_manager_calls_support_russian_and_english_receivers() {
    let manager = object_module("Заказ", ModuleKind::ManagerModule);
    let from = module("Форма", Vec::new());
    let base = snapshot(vec![manager.clone(), from.clone()], Vec::new());
    let head = snapshot(vec![from.clone()], Vec::new());
    let calls = vec![
        unbound(&from, "документы.ЗАКАЗ", "Обработать", false, 1),
        unbound(&from, "Documents.Заказ", "Обработать", false, 2),
        unbound(&from, "Catalogs.Заказ", "Обработать", false, 3),
    ];
    let r = diff(&base, &metrics(Vec::new()), &head, &metrics(Vec::new()), &calls);
    assert_eq!(
        r.removed_calls
            .iter()
            .map(|c| (c.kind.clone(), c.module.as_str(), c.line))
            .collect::<Vec<_>>(),
        vec![
            (RemovedKind::Module, "документы.ЗАКАЗ", 1),
            (RemovedKind::Module, "Documents.Заказ", 2)
        ]
    );
    let mut retained = manager;
    retained.methods.clear();
    let call = unbound(&from, "Documents.Заказ", "обработать", true, 4);
    let r = diff(
        &base,
        &metrics(Vec::new()),
        &snapshot(vec![retained, from], Vec::new()),
        &metrics(Vec::new()),
        &[call],
    );
    assert_eq!(
        r.removed_calls
            .iter()
            .map(|c| (c.kind.clone(), c.line))
            .collect::<Vec<_>>(),
        vec![(RemovedKind::Method, 4)]
    );
}

#[test]
fn removed_calls_respect_project_scope_and_module_rename() {
    let mut old = module("Старый", vec![method("Был", "тело")]);
    old.uuid = Some("uuid".into());
    let mut new = module("Новый", Vec::new());
    new.uuid = old.uuid.clone();
    let from = module("Форма", Vec::new());
    let mut alien = old.clone();
    alien.project = "Тесты".into();
    alien.role = ProjectRole::Test;
    alien.key = ModuleKey::new("Тесты", &alien.owner, None);
    let calls = vec![
        unbound(&from, "Старый", "Был", false, 1),
        unbound(&from, "Новый", "Был", true, 2),
    ];
    let base = snapshot(vec![old, alien.clone(), from.clone()], Vec::new());
    let head = snapshot(vec![new, alien, from], Vec::new());
    let r = diff(&base, &metrics(Vec::new()), &head, &metrics(Vec::new()), &calls);
    // The old name disappears after the rename and the new name loses an exported method.
    assert_eq!(
        r.removed_calls
            .iter()
            .map(|c| (c.kind.clone(), c.line))
            .collect::<Vec<_>>(),
        vec![(RemovedKind::Module, 1), (RemovedKind::Method, 2)]
    );
}

#[test]
fn export_changes_cover_removed_moved_signature_body_and_callers_on_both_sides() {
    let methods = vec![
        method("Удалён", "а"),
        method("Перенесён", "б"),
        method("Сигнатура", "в"),
        method("Тело", "г"),
        method("БезВызывающих", "д"),
    ];
    let old = module("АПИ", methods.clone());
    let caller = module("Клиент", Vec::new());
    let dest = module("Получатель", vec![methods[1].clone()]);
    let mut new = module("АПИ", methods[2..].to_vec());
    new.methods[0].signature_hash = "изменено".into();
    new.methods[0].body_hash = "тоже-изменено".into();
    new.methods[1].body_hash = "изменено".into();
    new.methods[2].body_hash = "изменено".into();
    let base = snapshot(
        vec![old.clone(), caller.clone()],
        vec![
            edge(&caller, &old, "Удалён", 1),
            edge(&caller, &old, "Перенесён", 2),
            edge(&caller, &old, "Тело", 4),
        ],
    );
    let mut by_name = edge(&caller, &new, "Сигнатура", 30);
    by_name.kind = EdgeKind::ByName;
    let head = snapshot(
        vec![new.clone(), dest.clone(), caller.clone()],
        vec![
            edge(&caller, &dest, "Перенесён", 20),
            by_name,
            edge(&caller, &new, "Тело", 40),
        ],
    );
    let r = compare(&base, &head);
    let site = |line| SiteRef {
        file: caller.path.clone(),
        line,
    };
    let mut expected = vec![
        ExportChange {
            module: old.key.clone(),
            method: "Удалён".into(),
            change: ExportChangeKind::Removed,
            base_line: Some(1),
            callers_base: vec![site(1)],
            callers_head: Vec::new(),

            compatibility: Compatibility::Incompatible,
            ..Default::default()
        },
        ExportChange {
            module: old.key.clone(),
            method: "Перенесён".into(),
            change: ExportChangeKind::Moved,
            base_line: Some(1),
            head_line: Some(1),
            callers_base: vec![site(2)],
            callers_head: vec![site(20)],

            compatibility: Compatibility::NotApplicable,
            ..Default::default()
        },
        ExportChange {
            module: old.key.clone(),
            method: "Сигнатура".into(),
            change: ExportChangeKind::SignatureChanged,
            base_line: Some(1),
            head_line: Some(1),
            callers_base: Vec::new(),
            callers_head: vec![site(30)],

            compatibility: Compatibility::Compatible,
            ..Default::default()
        },
        ExportChange {
            module: old.key,
            method: "Тело".into(),
            change: ExportChangeKind::BodyChanged,
            base_line: Some(1),
            head_line: Some(1),
            callers_base: vec![site(4)],
            callers_head: vec![site(40)],

            compatibility: Compatibility::BodyOnly,
            ..Default::default()
        },
    ];
    expected.sort();
    assert_eq!(r.exports_changed, expected);
}

#[test]
fn export_changes_include_test_callers_but_exclude_metadata_private_and_unsupported_modules() {
    let public = method("Метод", "тело");
    let mut private = method("Закрытый", "тело");
    private.export = false;
    let api = module("АПИ", vec![public.clone(), private.clone()]);
    let mut form = module("Форма", vec![public.clone()]);
    form.kind = ModuleKind::FormModule;
    let mut test = module("Тесты", vec![public]);
    test.role = ProjectRole::Test;
    let caller = module("Клиент", Vec::new());
    let mut metadata = edge(&caller, &api, "Метод", 1);
    metadata.kind = EdgeKind::Metadata;
    let base = snapshot(
        vec![api.clone(), form.clone(), test.clone(), caller.clone()],
        vec![
            edge(&test, &api, "Метод", 2),
            metadata,
            edge(&caller, &api, &private.name, 3),
            edge(&caller, &form, "Метод", 4),
            edge(&caller, &test, "Метод", 5),
        ],
    );
    let head = snapshot(vec![caller], Vec::new());
    assert_eq!(
        compare(&base, &head).exports_changed,
        vec![ExportChange {
            module: api.key,
            method: "Метод".into(),
            change: ExportChangeKind::Removed,
            compatibility: Compatibility::Incompatible,
            base_line: Some(1),
            callers_base: vec![SiteRef {
                file: test.path,
                line: 2
            }],
            ..Default::default()
        }]
    );
}

#[test]
fn adopted_manager_export_flag_change_is_export_removed() {
    let mut manager = object_module("Заказ", ModuleKind::ManagerModule);
    manager.belonging = Belonging::Adopted;
    let mut new = manager.clone();
    new.methods[0].export = false;
    new.methods[0].signature_hash = "закрытый".into();
    let caller = module("Клиент", Vec::new());
    let base = snapshot(
        vec![manager.clone(), caller.clone()],
        vec![edge(&caller, &manager, "Обработать", 1)],
    );
    let head = snapshot(vec![new, caller.clone()], Vec::new());
    assert_eq!(
        compare(&base, &head).exports_changed,
        vec![ExportChange {
            module: manager.key,
            method: "Обработать".into(),
            change: ExportChangeKind::ExportRemoved,
            base_line: Some(1),
            head_line: Some(1),
            callers_base: vec![SiteRef {
                file: caller.path,
                line: 1
            }],
            callers_head: Vec::new(),
            compatibility: Compatibility::Incompatible,
            ..Default::default()
        }]
    );
}

fn unresolved(module: &Module, line: u32) -> UnresolvedCall {
    UnresolvedCall {
        kind: UnresolvedKind::CommonModuleAccessor,
        module: module.key.clone(),
        method: Some("Вызвать".into()),
        file: module.path.clone(),
        line,
        accessor: Some("ОбщегоНазначения.ОбщийМодуль".into()),
        literal_module: Some("Динамический".into()),
    }
}

#[test]
fn unresolved_added_is_multiset_without_lines_and_with_renames() {
    let mut old = module("Старый", Vec::new());
    old.uuid = Some("uuid".into());
    let mut new = module("Новый", Vec::new());
    new.uuid = old.uuid.clone();
    let mut base = snapshot(vec![old.clone()], Vec::new());
    base.unresolved = vec![unresolved(&old, 1)];
    let mut head = snapshot(vec![new.clone()], Vec::new());
    let mut shifted = unresolved(&new, 100);
    shifted.method = Some("ВЫЗВАТЬ".into());
    let extra = unresolved(&new, 101);
    let mut different = unresolved(&new, 102);
    different.literal_module = Some("Другой".into());
    head.unresolved = vec![different.clone(), extra.clone(), shifted];
    assert_eq!(compare(&base, &head).unresolved_added, vec![extra, different]);
    assert_eq!(
        compare(&head, &base).unresolved_added,
        Vec::<UnresolvedCall>::new()
    );
}

#[test]
fn unresolved_identity_includes_all_contract_fields() {
    let a = module("А", Vec::new());
    let b = module("Б", Vec::new());
    let call = unresolved(&a, 1);
    for field in 0..5 {
        let mut changed = call.clone();
        match field {
            0 => changed.module = b.key.clone(),
            1 => changed.method = None,
            2 => changed.kind = UnresolvedKind::Eval,
            3 => changed.accessor = None,
            _ => changed.literal_module = None,
        }
        let mut base = snapshot(vec![a.clone(), b.clone()], Vec::new());
        base.unresolved = vec![call.clone()];
        let mut head = base.clone();
        head.unresolved = vec![changed.clone()];
        assert_eq!(compare(&base, &head).unresolved_added, vec![changed]);
    }
}

#[test]
fn result_is_independent_of_input_order_and_cached_matching_agrees() {
    let donor = module("Донор", vec![method("А", "а"), method("Б", "б")]);
    let a = module("А", vec![donor.methods[0].clone()]);
    let b = module("Б", vec![donor.methods[1].clone()]);
    let caller = module("Клиент", Vec::new());
    let mut base = snapshot(
        vec![donor.clone(), caller.clone()],
        vec![edge(&caller, &donor, "А", 2), edge(&caller, &donor, "Б", 1)],
    );
    let mut head = snapshot(
        vec![a.clone(), b.clone(), caller.clone()],
        vec![edge(&caller, &a, "А", 20), edge(&caller, &b, "Б", 10)],
    );
    base.unresolved = vec![unresolved(&donor, 3), unresolved(&caller, 4)];
    head.unresolved = vec![unresolved(&caller, 40), unresolved(&a, 30)];
    let bm = metrics(base.modules.iter().map(measured).collect());
    let hm = metrics(head.modules.iter().map(measured).collect());
    let expected = diff(&base, &bm, &head, &hm, &[]);
    let matched = match_revisions(&base, &head, &[]);
    base.modules.reverse();
    base.modules[1].methods.reverse();
    base.edges.reverse();
    base.unresolved.reverse();
    head.modules.reverse();
    head.edges.reverse();
    head.unresolved.reverse();
    let mut reversed_bm = bm.clone();
    reversed_bm.modules.reverse();
    let mut reversed_hm = hm.clone();
    reversed_hm.modules.reverse();
    assert_eq!(match_revisions(&base, &head, &[]), matched);
    assert_eq!(diff(&base, &reversed_bm, &head, &reversed_hm, &[]), expected);
    assert_eq!(diff_with_match(&matched, &base, &bm, &head, &hm, &[]), expected);
}

#[test]
fn uuid_match_requires_same_project_and_unique_candidates_on_each_side() {
    let mut old = module("Старый", Vec::new());
    old.uuid = Some("uuid".into());
    let mut new = module("Новый", Vec::new());
    new.uuid = old.uuid.clone();
    let mut alien = new.clone();
    alien.project = "Другой".into();
    alien.key = ModuleKey::new(&alien.project, &alien.owner, None);
    let m = match_revisions(
        &snapshot(vec![old.clone()], Vec::new()),
        &snapshot(vec![alien.clone()], Vec::new()),
        &[],
    );
    assert_eq!(m.modules_matched, Vec::<ModuleMatch>::new());
    assert_eq!(m.modules_removed, vec![old.key.clone()]);
    assert_eq!(m.modules_added, vec![alien.key]);
    let mut duplicate = module("Дубль", Vec::new());
    duplicate.uuid = old.uuid.clone();
    let m = match_revisions(
        &snapshot(vec![old.clone(), duplicate.clone()], Vec::new()),
        &snapshot(vec![new.clone()], Vec::new()),
        &[],
    );
    assert_eq!(m.modules_matched, Vec::<ModuleMatch>::new());
    let mut expected = vec![old.key, duplicate.key];
    expected.sort();
    assert_eq!(m.modules_removed, expected);
    assert_eq!(m.modules_added, vec![new.key]);
}

#[test]
fn name_matching_uses_remaining_candidates_after_exact_matching() {
    let first = module("Первый", vec![method("Метод", "тело1")]);
    let second = module("Второй", vec![method("МЕТОД", "тело2")]);
    let exact = module("Точный", vec![method("Метод", "тело1")]);
    let changed = module("Изменённый", vec![method("метод", "тело3")]);
    let m = match_revisions(
        &snapshot(vec![first.clone(), second.clone()], Vec::new()),
        &snapshot(vec![exact.clone(), changed.clone()], Vec::new()),
        &[],
    );
    // The exact match leaves one method on each side with the same case-folded name.
    let mut expected = vec![
        MovedMethod {
            method: "Метод".into(),
            from: first.key,
            to: exact.key,
            to_method: "Метод".into(),
            basis: MoveBasis::NameAndBody,
            base_line: 1,
            line: 1,
        },
        MovedMethod {
            method: "МЕТОД".into(),
            from: second.key,
            to: changed.key,
            to_method: "метод".into(),
            basis: MoveBasis::Name,
            base_line: 1,
            line: 1,
        },
    ];
    expected.sort();
    assert_eq!(m.methods_moved, expected);
}

#[test]
fn retained_name_with_changed_body_is_not_a_move_to_a_copy_elsewhere() {
    let old = module("А", vec![method("Метод", "тело1")]);
    let new = module("А", vec![method("МЕТОД", "тело2")]);
    let copy = module("Б", vec![method("Метод", "тело1")]);
    let r = compare(
        &snapshot(vec![old.clone()], Vec::new()),
        &snapshot(vec![new, copy], Vec::new()),
    );
    assert_eq!(r.methods_moved, Vec::<MovedMethod>::new());
    assert_eq!(r.modules_changed, vec![old.key]);
}

#[test]
fn full_donor_move_to_one_destination_is_not_a_split() {
    let donor = module("Старый", vec![method("А", "а"), method("Б", "б")]);
    let new = module("Новый", donor.methods.clone());
    let m = match_revisions(
        &snapshot(vec![donor.clone()], Vec::new()),
        &snapshot(vec![new.clone()], Vec::new()),
        &[],
    );
    assert_eq!(m.modules_split, Vec::<Split>::new());
    assert_eq!(split_topic_hints(&m), BTreeMap::new());
    assert_eq!(
        m.methods_moved,
        vec![
            MovedMethod {
                method: "А".into(),
                from: donor.key.clone(),
                to: new.key.clone(),
                to_method: "А".into(),
                basis: MoveBasis::NameAndBody,
                base_line: 1,
                line: 1,
            },
            MovedMethod {
                method: "Б".into(),
                from: donor.key,
                to: new.key,
                to_method: "Б".into(),
                basis: MoveBasis::NameAndBody,
                base_line: 1,
                line: 1,
            },
        ]
    );
}

#[test]
fn renamed_and_changed_module_keeps_renamed_metric_relation() {
    let mut old = module("Старый", Vec::new());
    old.uuid = Some("uuid".into());
    let mut new = module("Новый", vec![method("НовыйМетод", "тело")]);
    new.uuid = old.uuid.clone();
    new.lines = 20;
    let bm = metrics(vec![measured(&old)]);
    let hm = metrics(vec![measured(&new)]);
    let r = diff(
        &snapshot(vec![old.clone()], Vec::new()),
        &bm,
        &snapshot(vec![new.clone()], Vec::new()),
        &hm,
        &[],
    );
    assert_eq!(r.modules_changed, vec![new.key.clone()]);
    assert_eq!(
        r.metric_deltas,
        vec![MetricDelta {
            relation: DeltaRelation::Renamed,
            base_module: Some(old.key),
            head_module: Some(new.key),
            base: Some(bm.modules[0].clone()),
            head: Some(hm.modules[0].clone())
        }]
    );
}

#[test]
fn each_neighbor_metric_from_definition_triggers_a_delta() {
    let original = module("А", Vec::new());
    let mut changed = original.clone();
    changed.lines += 1;
    let neighbor = module("Б", Vec::new());
    let base = snapshot(
        vec![original.clone(), neighbor.clone()],
        vec![edge(&original, &neighbor, "М", 1)],
    );
    let head = snapshot(vec![changed.clone(), neighbor.clone()], base.edges.clone());
    let bm = metrics(vec![measured(&original), measured(&neighbor)]);
    for field in 0..5 {
        let mut hm = metrics(vec![measured(&changed), measured(&neighbor)]);
        match field {
            0 => hm.modules[1].ce = 1,
            1 => hm.modules[1].ca_files = 1,
            2 => hm.modules[1].ca_sites = 1,
            3 => hm.modules[1].topic_count = 1,
            _ => hm.modules[1].lines = 11,
        }
        let r = diff(&base, &bm, &head, &hm, &[]);
        assert_eq!(
            r.metric_deltas
                .iter()
                .map(|d| (d.relation.clone(), d.head_module.clone()))
                .collect::<Vec<_>>(),
            vec![
                (DeltaRelation::Changed, Some(original.key.clone())),
                (DeltaRelation::Neighbor, Some(neighbor.key.clone()))
            ]
        );
    }
}

#[test]
fn export_move_by_similarity_uses_new_method_name_for_head_callers() {
    let mut old_method = method("СтарыйМетод", "старое");
    old_method.body_sketch = vec![1, 2, 3];
    let mut new_method = method("НовыйМетод", "новое");
    new_method.body_sketch = vec![1, 2, 4];
    let old = module("Старый", vec![old_method]);
    let new = module("Новый", vec![new_method]);
    let caller = module("Клиент", Vec::new());
    let base = snapshot(vec![old.clone(), caller.clone()], Vec::new());
    let head = snapshot(
        vec![new.clone(), caller.clone()],
        vec![edge(&caller, &new, "НОВЫЙМЕТОД", 7)],
    );
    assert_eq!(
        compare(&base, &head).exports_changed,
        vec![ExportChange {
            module: old.key,
            method: "СтарыйМетод".into(),
            change: ExportChangeKind::Moved,
            base_line: Some(1),
            head_line: Some(1),
            callers_base: Vec::new(),
            callers_head: vec![SiteRef {
                file: caller.path,
                line: 7
            }],
            compatibility: Compatibility::NotApplicable,
            ..Default::default()
        }]
    );
}

#[test]
fn split_head_hints_cover_all_methods_of_parts_and_no_other_modules() {
    // Two moves create a split. A new helper also inherits its part's topic.
    let donor = module("Донор", vec![method("Первый", "а"), method("Второй", "б")]);
    let mut helper = method("Служебный", "в");
    helper.export = false;
    let first = module("Часть1", vec![donor.methods[0].clone(), helper]);
    let second = module("Часть2", vec![donor.methods[1].clone()]);
    let other = module("Другой", vec![method("Третий", "г")]);
    let base = snapshot(vec![donor], vec![]);
    let head = snapshot(vec![first, second, other], vec![]);
    let matched = match_revisions(&base, &head, &[]);
    assert_eq!(
        split_topic_hints_head(&matched, &head),
        BTreeMap::from([
            (format!("{}#Первый", key("Часть1")), "Часть1".into()),
            (format!("{}#Служебный", key("Часть1")), "Часть1".into()),
            (format!("{}#Второй", key("Часть2")), "Часть2".into()),
        ])
    );
    assert_eq!(
        split_topic_hints_head(&match_revisions(&head, &head, &[]), &head),
        BTreeMap::new()
    );
    let mut reversed = head.clone();
    reversed.modules.reverse();
    assert_eq!(
        split_topic_hints_head(&matched, &head),
        split_topic_hints_head(&matched, &reversed)
    );
}

mod shared_infra;

mod compat;

mod compat_accuracy;
mod cycles_subsystems;

mod unified;

mod revision_cost;
mod site_memory;
mod site_partners;
