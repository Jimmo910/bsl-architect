use super::*;

#[test]
fn internal_sites_do_not_make_export_changes_reportable() {
    for kind in [EdgeKind::Call, EdgeKind::ByName] {
        let api = module("АПИ", vec![method("Тело", "старое")]);
        let mut internal = edge(&api, &api, "Тело", 7);
        internal.kind = kind.clone();
        let base = snapshot(vec![api.clone()], vec![internal.clone()]);
        for change in 0..4 {
            let mut head = base.clone();
            match change {
                0 => head.modules[0].methods[0].body_hash = "новое".into(),
                1 => head.modules[0].methods[0].signature_hash = "новая-сигнатура".into(),
                2 => {
                    head.modules[0].methods.clear();
                    head.edges.clear();
                }
                _ => {
                    let moved = module("Назначение", api.methods.clone());
                    let mut site = edge(&moved, &moved, "Тело", 8);
                    site.kind = kind.clone();
                    head = snapshot(vec![moved], vec![site]);
                }
            }
            // Production callers belong to other modules. Internal Call and ByName references never make
            // API changes significant.
            assert_eq!(compare(&base, &head).exports_changed, Vec::<ExportChange>::new());
        }
    }
}

#[test]
fn export_callers_keep_other_production_and_test_modules_on_both_sides() {
    let api = module("АПИ", vec![method("Тело", "старое")]);
    let caller = module("Клиент", Vec::new());
    let mut test = module("Проверка", Vec::new());
    test.role = ProjectRole::Test;
    let mut by_name = edge(&caller, &api, "Тело", 12);
    by_name.kind = EdgeKind::ByName;
    let mut internal_by_name = edge(&api, &api, "Тело", 8);
    internal_by_name.kind = EdgeKind::ByName;
    let base = snapshot(
        vec![api.clone(), caller.clone(), test.clone()],
        vec![
            edge(&api, &api, "Тело", 7),
            internal_by_name,
            edge(&caller, &api, "Тело", 11),
            by_name,
            edge(&test, &api, "Тело", 13),
        ],
    );
    let mut head = base.clone();
    head.modules[0].methods[0].body_hash = "новое".into();
    for site in &mut head.edges {
        site.line += 10;
    }
    // Two production sites including ByName and one test site. Internal sites are excluded.
    assert_eq!(
        compare(&base, &head).exports_changed,
        vec![ExportChange {
            module: api.key,
            method: "Тело".into(),
            change: ExportChangeKind::BodyChanged,
            base_line: Some(1),
            head_line: Some(1),
            callers_base: vec![
                SiteRef {
                    file: caller.path.clone(),
                    line: 11
                },
                SiteRef {
                    file: caller.path.clone(),
                    line: 12
                },
                SiteRef {
                    file: test.path.clone(),
                    line: 13
                },
            ],
            callers_head: vec![
                SiteRef {
                    file: caller.path.clone(),
                    line: 21
                },
                SiteRef {
                    file: caller.path,
                    line: 22
                },
                SiteRef {
                    file: test.path,
                    line: 23
                },
            ],

            compatibility: Compatibility::BodyOnly,
            ..Default::default()
        }]
    );
}

#[test]
fn stronger_local_renames_are_consumed_before_weaker_moves_and_splits() {
    for renamed_module in [false, true] {
        let mut first = method("Первый", "а");
        first.body_sketch = (1..=10).collect();
        let mut second = method("Второй", "б");
        second.body_sketch = (21..=30).collect();
        let mut donor = module("Донор", vec![first, second]);
        donor.uuid = Some("uuid".into());
        let mut retained = module(
            if renamed_module {
                "НовоеИмя"
            } else {
                "Донор"
            },
            vec![method("ПервыйНовый", "в"), method("ВторойНовый", "г")],
        );
        retained.uuid = donor.uuid.clone();
        retained.methods[0].body_sketch = (1..=10).collect();
        retained.methods[1].body_sketch = (21..=30).collect();
        let mut a = module("А", vec![method("ЧужойПервый", "д")]);
        a.methods[0].body_sketch = (1..=12).collect();
        let mut b = module("Б", vec![method("ЧужойВторой", "е")]);
        b.methods[0].body_sketch = (21..=32).collect();
        let base = snapshot(vec![donor], Vec::new());
        let head = snapshot(vec![retained, a, b], Vec::new());
        let matched = match_revisions(&base, &head, &[]);
        // Each local match scores 1 and the external match scores 10/12. The best pair stays in the matched
        // module, so there is no move or split.
        assert_eq!(matched.methods_moved, Vec::<MovedMethod>::new());
        assert_eq!(matched.modules_split, Vec::<Split>::new());
        assert_eq!(split_topic_hints(&matched), BTreeMap::<String, String>::new());
    }
}

#[test]
fn local_similarity_consumes_both_sides_and_respects_global_ranking() {
    let mut original = method("Исходный", "а");
    original.body_sketch = (1..=10).collect();
    let donor = module("Донор", vec![original.clone()]);
    let mut local = module("Донор", vec![method("АЛокальный", "б")]);
    local.methods[0].body_sketch = (1..=10).collect();
    let mut rival = module("Соперник", vec![method("Другой", "в")]);
    rival.methods[0].body_sketch = (1..=12).collect();
    let mut destination = module("Назначение", vec![method("ЯЧужой", "г")]);
    destination.methods[0].body_sketch = (1..=12).collect();
    // A local match of 1.0 claims the head candidate before the second donor (10/12).
    assert_eq!(
        match_revisions(
            &snapshot(vec![donor.clone(), rival.clone()], Vec::new()),
            &snapshot(vec![local.clone()], Vec::new()),
            &[]
        )
        .methods_moved,
        Vec::<MovedMethod>::new(),
    );
    let base = snapshot(vec![donor.clone(), rival], Vec::new());
    let head = snapshot(vec![local.clone(), destination.clone()], Vec::new());
    // The local match claims both sides, leaving the second donor an external match of 1.0.
    assert_eq!(
        match_revisions(&base, &head, &[]).methods_moved,
        vec![MovedMethod {
            method: "Другой".into(),
            from: key("Соперник"),
            to: destination.key.clone(),
            to_method: "ЯЧужой".into(),
            basis: MoveBasis::Similarity,
            base_line: 1,
            line: 1,
        }]
    );
    // Keep the move when the external target scores higher (1 vs 10/12).
    local.methods[0].body_sketch = (1..=12).collect();
    destination.methods[0].body_sketch = original.body_sketch;
    assert_eq!(
        match_revisions(
            &snapshot(vec![donor.clone()], Vec::new()),
            &snapshot(vec![local, destination.clone()], Vec::new()),
            &[]
        )
        .methods_moved,
        vec![MovedMethod {
            method: "Исходный".into(),
            from: donor.key,
            to: destination.key,
            to_method: "ЯЧужой".into(),
            basis: MoveBasis::Similarity,
            base_line: 1,
            line: 1,
        }]
    );
}

fn in_role(mut module: Module, role: ProjectRole) -> Module {
    module.project = if role == ProjectRole::Test {
        "Тесты"
    } else {
        "Рабочий"
    }
    .into();
    module.role = role;
    module.key = ModuleKey::new(&module.project, &module.owner, module.part.as_deref());
    module.path = format!("{}/src/CommonModules/{}/Module.bsl", module.project, module.name);
    module
}

#[test]
fn all_move_bases_match_only_within_the_same_project_role() {
    for basis in [MoveBasis::NameAndBody, MoveBasis::Name, MoveBasis::Similarity] {
        for from_role in [ProjectRole::Production, ProjectRole::Test] {
            for to_role in [ProjectRole::Production, ProjectRole::Test] {
                let mut before = method("Метод", "а");
                let mut after = method("Метод", "а");
                if basis != MoveBasis::NameAndBody {
                    after.body_hash = "б".into();
                }
                if basis == MoveBasis::Similarity {
                    before.body_sketch = vec![1, 2, 3];
                    after.body_sketch = vec![1, 2, 3];
                    after.name = "НовыйМетод".into();
                }
                let donor = in_role(module("Донор", vec![before]), from_role.clone());
                let target = in_role(module("Назначение", vec![after]), to_role.clone());
                let matched = match_revisions(
                    &snapshot(vec![donor.clone()], Vec::new()),
                    &snapshot(vec![target.clone()], Vec::new()),
                    &[],
                );
                // Match within each role at every step.
                let expected = if from_role == to_role {
                    vec![MovedMethod {
                        method: "Метод".into(),
                        from: donor.key,
                        to: target.key,
                        to_method: target.methods[0].name.clone(),
                        basis: basis.clone(),
                        base_line: 1,
                        line: 1,
                    }]
                } else {
                    Vec::new()
                };
                assert_eq!(matched.methods_moved, expected);
                assert_eq!(matched.modules_split, Vec::<Split>::new());
            }
        }
    }
}

#[test]
fn unique_names_are_counted_separately_for_each_role() {
    let mut old = Vec::new();
    let mut new = Vec::new();
    let mut expected = Vec::new();
    for role in [ProjectRole::Production, ProjectRole::Test] {
        let donor = in_role(module("Донор", vec![method("Метод", "а")]), role.clone());
        let target = in_role(module("Назначение", vec![method("Метод", "б")]), role);
        expected.push(MovedMethod {
            method: "Метод".into(),
            from: donor.key.clone(),
            to: target.key.clone(),
            to_method: "Метод".into(),
            basis: MoveBasis::Name,
            base_line: 1,
            line: 1,
        });
        old.push(donor);
        new.push(target);
    }
    expected.sort();
    // Each role has one instance of the name, though the snapshot has two.
    assert_eq!(
        match_revisions(&snapshot(old, Vec::new()), &snapshot(new, Vec::new()), &[]).methods_moved,
        expected
    );
}

#[test]
fn splits_and_topic_hints_stay_within_each_role() {
    for role in [ProjectRole::Production, ProjectRole::Test] {
        let donor = in_role(
            module("Донор", vec![method("Первый", "а"), method("Второй", "б")]),
            role.clone(),
        );
        let a = in_role(module("А", vec![donor.methods[0].clone()]), role.clone());
        let b = in_role(module("Б", vec![donor.methods[1].clone()]), role.clone());
        let base = snapshot(vec![donor.clone()], Vec::new());
        let head = snapshot(vec![a.clone(), b.clone()], Vec::new());
        let matched = match_revisions(&base, &head, &[]);
        assert_eq!(
            matched.modules_split,
            vec![Split {
                from: donor.key.clone(),
                into: vec![a.key.clone(), b.key.clone()],
                methods: 2,
            }]
        );
        assert_eq!(
            split_topic_hints(&matched),
            BTreeMap::from([
                (format!("{}#Первый", donor.key), "А".into()),
                (format!("{}#Второй", donor.key), "Б".into()),
            ])
        );
        let other_role = if role == ProjectRole::Test {
            ProjectRole::Production
        } else {
            ProjectRole::Test
        };
        let cross_role = snapshot(vec![a.clone(), in_role(b, other_role)], Vec::new());
        let matched = match_revisions(&base, &cross_role, &[]);
        // Only one move qualifies. Targets with different roles do not form a split.
        assert_eq!(
            matched.methods_moved,
            vec![MovedMethod {
                method: "Первый".into(),
                from: donor.key,
                to: a.key,
                to_method: "Первый".into(),
                basis: MoveBasis::NameAndBody,
                base_line: 1,
                line: 1,
            }]
        );
        assert_eq!(matched.modules_split, Vec::<Split>::new());
        assert_eq!(split_topic_hints(&matched), BTreeMap::<String, String>::new());
    }
}

#[test]
fn production_export_copied_into_tests_is_removed_instead_of_moved() {
    let api = module("АПИ", vec![method("Метод", "а")]);
    let caller = module("Клиент", Vec::new());
    let test = in_role(module("Проверка", api.methods.clone()), ProjectRole::Test);
    let base = snapshot(
        vec![api.clone(), caller.clone()],
        vec![edge(&caller, &api, "Метод", 5)],
    );
    let head = snapshot(vec![test, caller.clone()], Vec::new());
    assert_eq!(
        compare(&base, &head).exports_changed,
        vec![ExportChange {
            module: api.key,
            method: "Метод".into(),
            change: ExportChangeKind::Removed,
            base_line: Some(1),
            callers_base: vec![SiteRef {
                file: caller.path,
                line: 5
            }],
            callers_head: Vec::new(),

            compatibility: Compatibility::Incompatible,
            ..Default::default()
        }]
    );
}

#[test]
fn renamed_uuid_preserves_base_spelling() {
    for head_uuid in ["AB-CD", "ab-cd"] {
        let mut old = module("Старый", Vec::new());
        old.uuid = Some("AB-CD".into());
        let mut new = module("Новый", Vec::new());
        new.uuid = Some(head_uuid.into());
        // UUID matching ignores case. Renamed preserves the original base value.
        assert_eq!(
            match_revisions(
                &snapshot(vec![old.clone()], Vec::new()),
                &snapshot(vec![new.clone()], Vec::new()),
                &[]
            )
            .modules_renamed,
            vec![Renamed {
                from: old.key,
                to: new.key,
                uuid: "AB-CD".into()
            }]
        );
    }
}
