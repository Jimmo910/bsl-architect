use super::*;

fn pair(base: &str, head: &str, base_line: u32, line: u32) -> MethodChange {
    MethodChange {
        base_module: key("Расчёты"),
        base_method: base.into(),
        base_line,
        module: key("Расчёты"),
        method: head.into(),
        line,
    }
}

#[test]
fn local_rename_keeps_one_pair_and_ignores_only_the_name_in_signature() {
    let mut old = method("РассчитатьСумму", "тело");
    old.name_line = 3;
    old.line_end = 5;
    old.body_sketch = vec![1, 2, 3];
    old.parameters = vec![Param {
        name: "Сумма".into(),
        by_value: true,
        default: Some("0".into()),
    }];
    for change in 0..8 {
        let mut new = old.clone();
        new.name = "РассчитатьСуммы".into();
        new.signature_hash = "заголовок-с-новым-именем".into();
        new.name_line = 7;
        new.line_start = 5;
        new.line_end = 9;
        match change {
            1 => new.body_hash = "другое-тело".into(),
            2 => new.parameters[0].by_value = false,
            3 => new.export = false,
            4 => new.is_async = true,
            5 => new.kind = MethodKind::Function,
            6 => new.annotations.push(Annotation {
                name: "НаСервере".into(),
                argument: None,
            }),
            7 => new.calls_proceed = true,
            _ => new.parameters[0].name = "СУММА".into(),
        }
        let base = snapshot(vec![module("Расчёты", vec![old.clone()])], vec![]);
        let head = snapshot(vec![module("Расчёты", vec![new])], vec![]);
        let matched = match_revisions(&base, &head, &[]);
        let expected = pair("РассчитатьСумму", "РассчитатьСуммы", 3, 7);
        assert_eq!(pair_addresses(&matched, &base, &head), vec![expected.clone()]);
        let result = compare(&base, &head);
        assert_eq!(result.methods_added, []);
        assert_eq!(result.methods_moved, []);
        assert_eq!(result.methods_renamed, vec![expected.clone()]);
        assert_eq!(
            result.methods_changed,
            if change == 0 { vec![] } else { vec![expected] }
        );
    }
}

#[test]
fn ambiguous_near_names_do_not_steal_declarations() {
    let base = snapshot(
        vec![module("Расчёты", vec![method("РассчитатьСумму", "1")])],
        vec![],
    );
    let head = snapshot(
        vec![module(
            "Расчёты",
            vec![method("РассчитатьСуммы", "2"), method("РассчитатьСумма", "3")],
        )],
        vec![],
    );
    let matched = match_revisions(&base, &head, &[]);
    assert_eq!(matched.methods_matched, []);
    let result = compare(&base, &head);
    assert_eq!(result.methods_renamed, []);
    assert_eq!(result.methods_moved, []);
    assert_eq!(result.methods_changed, []);
    assert_eq!(
        result
            .methods_added
            .iter()
            .map(|m| m.method.as_str())
            .collect::<Vec<_>>(),
        ["РассчитатьСумма", "РассчитатьСуммы"]
    );
}

#[test]
fn module_rename_keeps_local_rename_and_move_keeps_its_own_kind() {
    let mut old = module("Расчёты", vec![method("РассчитатьСумму", "тело")]);
    old.uuid = Some("uuid".into());
    let mut new = module("НовоеИмя", vec![method("РассчитатьСуммы", "тело")]);
    for same_module in [true, false] {
        new.uuid = same_module.then(|| "uuid".into());
        let base = snapshot(vec![old.clone()], vec![]);
        let head = snapshot(vec![new.clone()], vec![]);
        let matched = match_revisions(&base, &head, &[]);
        assert_eq!(
            matched.methods_matched,
            vec![MethodMatch {
                base_module: old.key.clone(),
                base_index: 0,
                head_module: new.key.clone(),
                head_index: 0
            }]
        );
        let result = compare(&base, &head);
        assert_eq!(result.methods_added, []);
        assert_eq!(result.methods_changed, []);
        assert_eq!(
            result.methods_renamed,
            if same_module {
                vec![MethodChange {
                    module: new.key.clone(),
                    ..pair("РассчитатьСумму", "РассчитатьСуммы", 1, 1)
                }]
            } else {
                vec![]
            }
        );
        assert_eq!(
            result.methods_moved,
            if same_module {
                vec![]
            } else {
                vec![MovedMethod {
                    method: "РассчитатьСумму".into(),
                    from: old.key.clone(),
                    to: new.key.clone(),
                    to_method: "РассчитатьСуммы".into(),
                    basis: MoveBasis::NearName,
                    base_line: 1,
                    line: 1,
                }]
            }
        );
    }
}

#[test]
fn conditional_second_move_and_first_local_rename_share_one_candidate_pass() {
    let mut first = method("Обработать", "первое");
    first.name_line = 2;
    first.line_start = 2;
    first.body_sketch = (1..=16).collect();
    let mut second = method("Обработать", "второе");
    second.name_line = 6;
    second.line_start = 6;
    let base = snapshot(
        vec![module("Расчёты", vec![first.clone(), second.clone()])],
        vec![],
    );
    let mut renamed = first.clone();
    renamed.name = "ДругоеИмя".into();
    renamed.signature_hash = "другое-имя".into();
    for moved in [false, true] {
        let head = if moved {
            snapshot(
                vec![
                    module("Расчёты", vec![renamed.clone()]),
                    module("Получатель", vec![second.clone()]),
                ],
                vec![],
            )
        } else {
            let mut renamed_second = second.clone();
            renamed_second.name = "ДругоеИмя".into();
            renamed_second.body_sketch = (21..=36).collect();
            let mut old_second = second.clone();
            old_second.body_sketch = renamed_second.body_sketch.clone();
            let base = snapshot(vec![module("Расчёты", vec![first.clone(), old_second])], vec![]);
            let head = snapshot(
                vec![module("Расчёты", vec![first.clone(), renamed_second])],
                vec![],
            );
            let result = compare(&base, &head);
            assert_eq!(result.methods_added, []);
            assert_eq!(result.methods_changed, []);
            assert_eq!(
                result.methods_renamed,
                vec![pair("Обработать", "ДругоеИмя", 6, 6)]
            );
            assert_eq!(result.methods_moved, []);
            continue;
        };
        let matched = match_revisions(&base, &head, &[]);
        assert_eq!(
            pair_addresses(&matched, &base, &head),
            vec![
                pair("Обработать", "ДругоеИмя", 2, 2),
                MethodChange {
                    module: key("Получатель"),
                    ..pair("Обработать", "Обработать", 6, 6)
                }
            ]
        );
        let result = compare(&base, &head);
        assert_eq!(result.methods_added, []);
        assert_eq!(result.methods_changed, []);
        assert_eq!(
            result.methods_renamed,
            vec![pair("Обработать", "ДругоеИмя", 2, 2)]
        );
        assert_eq!(
            result.methods_moved,
            vec![MovedMethod {
                from: key("Расчёты"),
                to: key("Получатель"),
                method: "Обработать".into(),
                to_method: "Обработать".into(),
                basis: MoveBasis::NameAndBody,
                base_line: 6,
                line: 6,
            }]
        );
    }
}

#[test]
fn case_only_name_pair_is_not_a_rename() {
    let old = method("Рассчитать", "тело");
    let mut new = old.clone();
    new.name = "РАССЧИТАТЬ".into();
    let result = compare(
        &snapshot(vec![module("Расчёты", vec![old])], vec![]),
        &snapshot(vec![module("Расчёты", vec![new])], vec![]),
    );
    assert_eq!(result.methods_added, []);
    assert_eq!(result.methods_changed, []);
    assert_eq!(result.methods_renamed, []);
}

#[test]
fn unchanged_old_debt_module_rename_or_second_declaration_move_has_no_added_or_changed() {
    let mut first = method("Обработать", "один");
    first.name_line = 2;
    first.line_start = 2;
    let mut second = method("Обработать", "два");
    second.name_line = 6;
    second.line_start = 6;
    let mut old = module("Обработчики", vec![first.clone(), second.clone()]);
    old.uuid = Some("uuid".into());
    let base = snapshot(vec![old.clone()], vec![]);
    for moved in [false, true] {
        let mut target = module(
            "Получатель",
            if moved {
                vec![second.clone()]
            } else {
                old.methods.clone()
            },
        );
        target.uuid = (!moved).then(|| "uuid".into());
        let head = snapshot(
            if moved {
                vec![module("Обработчики", vec![first.clone()]), target.clone()]
            } else {
                vec![target.clone()]
            },
            vec![],
        );
        let matched = match_revisions(&base, &head, &[]);
        let expected = |line| MethodChange {
            base_module: old.key.clone(),
            base_method: "Обработать".into(),
            base_line: line,
            module: target.key.clone(),
            method: "Обработать".into(),
            line,
        };
        let mut pairs = vec![expected(2), expected(6)];
        if moved {
            pairs[0].module = old.key.clone();
        }
        assert_eq!(pair_addresses(&matched, &base, &head), pairs);
        let result = compare(&base, &head);
        assert_eq!(result.methods_added, []);
        assert_eq!(result.methods_changed, []);
        assert_eq!(result.methods_renamed, []);
        assert_eq!(result.methods_moved.len(), usize::from(moved));
        assert_eq!(result.modules_renamed.len(), usize::from(!moved));
    }
}

#[test]
fn local_rename_to_an_existing_export_name_does_not_add_that_name_twice() {
    let mut old = method("РассчитатьСумму", "один");
    old.visibility = Visibility::Public;
    let mut existing = method("РассчитатьСуммы", "два");
    existing.visibility = Visibility::Public;
    existing.line_start = 2;
    existing.name_line = 2;
    let base = snapshot(
        vec![module("Расчёты", vec![old.clone(), existing.clone()])],
        vec![],
    );
    let mut renamed = old;
    renamed.name = "РассчитатьСуммы".into();
    renamed.signature_hash = existing.signature_hash.clone();
    renamed.line_start = 6;
    renamed.name_line = 6;
    let head = snapshot(vec![module("Расчёты", vec![existing, renamed])], vec![]);
    let result = compare(&base, &head);
    assert_eq!(result.methods_added, []);
    assert_eq!(result.methods_changed, []);
    assert_eq!(
        result.methods_renamed,
        vec![pair("РассчитатьСумму", "РассчитатьСуммы", 1, 6)]
    );
    assert_eq!(
        result
            .exports_changed
            .iter()
            .map(|c| (c.method.as_str(), c.change.clone(), c.base_line, c.head_line))
            .collect::<Vec<_>>(),
        [("РассчитатьСумму", ExportChangeKind::Removed, Some(1), None)]
    );
}

#[test]
fn local_similarity_requires_sixteen_sketch_entries_on_both_sides() {
    // Similarity >= 0.5 requires at least 16 entries in each sketch.
    for (old_len, new_len, renamed) in [
        (1, 1, false),
        (15, 15, false),
        (15, 16, false),
        (16, 15, false),
        (16, 16, true),
        (16, 32, true),
    ] {
        for module_renamed in [false, true] {
            let mut old = method("Старая", "тело");
            old.body_sketch = (1..=old_len).collect();
            let mut new = method("НоваяПроверка", "тело");
            new.body_sketch = (1..=new_len).collect();
            let mut source = module("Расчёты", vec![old]);
            source.uuid = Some("расчёты".into());
            let mut target = module(
                if module_renamed {
                    "НовоеИмя"
                } else {
                    "Расчёты"
                },
                vec![new],
            );
            target.uuid = source.uuid.clone();
            let expected = MethodChange {
                module: target.key.clone(),
                ..pair("Старая", "НоваяПроверка", 1, 1)
            };
            let added = MethodRef {
                module: target.key.clone(),
                method: "НоваяПроверка".into(),
                line: 1,
            };
            let base = snapshot(vec![source], vec![]);
            let head = snapshot(vec![target], vec![]);
            let matched = match_revisions(&base, &head, &[]);
            let result = compare(&base, &head);
            let expected_pairs = if renamed { vec![expected] } else { vec![] };
            assert_eq!(pair_addresses(&matched, &base, &head), expected_pairs);
            assert_eq!(result.methods_renamed, expected_pairs);
            assert_eq!(result.methods_added, if renamed { vec![] } else { vec![added] });
            assert_eq!(result.methods_changed, []);
            assert_eq!(result.methods_moved, []);
        }
    }
}

#[test]
fn short_local_similarity_reserves_candidates_before_moves() {
    let mut old = method("Старая", "тело");
    old.body_sketch = vec![1];
    let mut local = method("НоваяПроверка", "тело");
    local.body_sketch = old.body_sketch.clone();
    let mut remote = method("ЯвноДругоеИмя", "тело");
    remote.body_sketch = old.body_sketch.clone();
    let base = snapshot(vec![module("Расчёты", vec![old])], vec![]);
    let head = snapshot(
        vec![module("Расчёты", vec![local]), module("Получатель", vec![remote])],
        vec![],
    );
    let matched = match_revisions(&base, &head, &[]);
    assert_eq!(matched.methods_matched, []);
    let result = compare(&base, &head);
    assert_eq!(result.methods_renamed, []);
    assert_eq!(result.methods_moved, []);
    assert_eq!(result.methods_changed, []);
    assert_eq!(
        result.methods_added,
        vec![
            MethodRef {
                module: key("Получатель"),
                method: "ЯвноДругоеИмя".into(),
                line: 1
            },
            MethodRef {
                module: key("Расчёты"),
                method: "НоваяПроверка".into(),
                line: 1
            },
        ]
    );
}

#[test]
fn short_local_callers_pair_has_no_sketch_length_requirement() {
    let old = module("Расчёты", vec![method("Старая", "а")]);
    let new = module("Расчёты", vec![method("НоваяПроверка", "б")]);
    let caller = module("Клиент", vec![method("Вызвать", "вызов")]);
    let base = snapshot(
        vec![old.clone(), caller.clone()],
        vec![edge(&caller, &old, "Старая", 2)],
    );
    let head = snapshot(
        vec![new.clone(), caller.clone()],
        vec![edge(&caller, &new, "НоваяПроверка", 2)],
    );
    let expected = pair("Старая", "НоваяПроверка", 1, 1);
    let result = compare(&base, &head);
    assert_eq!(result.methods_renamed, vec![expected.clone()]);
    assert_eq!(result.methods_changed, vec![expected]);
    assert_eq!(result.methods_added, []);
    assert_eq!(result.methods_moved, []);
}

fn pair_addresses(matched: &RevisionMatch, base: &Snapshot, head: &Snapshot) -> Vec<MethodChange> {
    let old: BTreeMap<_, _> = base
        .modules
        .iter()
        .map(|m| (&m.key, ordered_methods(m)))
        .collect();
    let new: BTreeMap<_, _> = head
        .modules
        .iter()
        .map(|m| (&m.key, ordered_methods(m)))
        .collect();
    matched
        .methods_matched
        .iter()
        .filter_map(|pair| {
            let a = old.get(&pair.base_module)?.get(pair.base_index)?;
            let b = new.get(&pair.head_module)?.get(pair.head_index)?;
            Some(MethodChange {
                base_module: pair.base_module.clone(),
                base_method: a.name.clone(),
                base_line: a.name_line,
                module: pair.head_module.clone(),
                method: b.name.clone(),
                line: b.name_line,
            })
        })
        .collect()
}
