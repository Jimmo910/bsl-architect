use super::*;

fn added(module: &str, method: &str) -> MethodRef {
    MethodRef {
        module: key(module),
        method: method.into(),
        line: 1,
    }
}
fn changed(base: &str, head: &str, method: &str) -> MethodChange {
    MethodChange {
        module: key(head),
        method: method.into(),
        base_module: key(base),
        base_method: method.into(),
        line: 1,
        base_line: 1,
    }
}

#[test]
fn added_and_removed_methods_are_not_changed_pairs() {
    let a = module("Модуль", vec![method("Старый", "а")]);
    let b = module("Модуль", vec![method("Новый", "б")]);
    let result = compare(&snapshot(vec![a], vec![]), &snapshot(vec![b], vec![]));
    assert_eq!(result.methods_added, vec![added("Модуль", "Новый")]);
    assert_eq!(result.methods_changed, vec![]);
    assert_eq!(result.methods_moved, vec![]);
}

#[test]
fn whole_added_module_has_all_methods_including_private_and_duplicate_declarations() {
    let mut private = method("Внутренний", "в");
    private.export = false;
    let a = module("Новый", vec![method("Метод", "а"), method("Метод", "б"), private]);
    let result = compare(&snapshot(vec![], vec![]), &snapshot(vec![a], vec![]));
    assert_eq!(
        result.methods_added,
        vec![
            added("Новый", "Внутренний"),
            added("Новый", "Метод"),
            added("Новый", "Метод")
        ]
    );
    assert_eq!(result.methods_changed, vec![]);
}

#[test]
fn deleted_module_does_not_add_or_change_methods() {
    let base = snapshot(vec![module("Удалённый", vec![method("Метод", "а")])], vec![]);
    let result = compare(&base, &snapshot(vec![], vec![]));
    assert_eq!((result.methods_added, result.methods_changed), (vec![], vec![]));
}

#[test]
fn body_or_signature_change_is_reported_once() {
    for (body, signature) in [(true, false), (false, true), (true, true)] {
        let a = module("Модуль", vec![method("Метод", "а")]);
        let mut b = a.clone();
        if body {
            b.methods[0].body_hash = "б".into();
        }
        if signature {
            b.methods[0].signature_hash = "новый заголовок".into();
        }
        let result = compare(&snapshot(vec![a], vec![]), &snapshot(vec![b], vec![]));
        assert_eq!(result.methods_added, vec![]);
        assert_eq!(result.methods_changed, vec![changed("Модуль", "Модуль", "Метод")]);
    }
}

#[test]
fn moved_method_is_changed_only_when_body_or_header_changed() {
    for (body, signature, expected_basis) in [
        (false, false, MoveBasis::NameAndBody),
        (true, false, MoveBasis::Name),
        (false, true, MoveBasis::NameAndBody),
    ] {
        let a = module("Донор", vec![method("Метод", "а")]);
        let mut b = module("Получатель", a.methods.clone());
        if body {
            b.methods[0].body_hash = "б".into();
        }
        if signature {
            b.methods[0].signature_hash = "новый заголовок".into();
        }
        let result = compare(&snapshot(vec![a], vec![]), &snapshot(vec![b], vec![]));
        assert_eq!(
            result.methods_moved,
            vec![MovedMethod {
                method: "Метод".into(),
                from: key("Донор"),
                to: key("Получатель"),
                to_method: "Метод".into(),
                basis: expected_basis,
                base_line: 1,
                line: 1,
            }]
        );
        assert_eq!(result.methods_added, vec![]);
        assert_eq!(
            result.methods_changed,
            if body || signature {
                vec![changed("Донор", "Получатель", "Метод")]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn renamed_module_retains_pairs_and_original_method_spelling() {
    let mut a = module("Старый", vec![method("Обработать", "а")]);
    a.uuid = Some("uuid".into());
    let mut b = module("Новый", a.methods.clone());
    b.uuid = a.uuid.clone();
    b.methods[0].name = "ОБРАБОТАТЬ".into();
    // Case does not affect the normalized header hash.
    let base = snapshot(vec![a], vec![]);
    let mut head = snapshot(vec![b], vec![]);
    assert_eq!(
        (
            compare(&base, &head).methods_added,
            compare(&base, &head).methods_changed
        ),
        (vec![], vec![])
    );
    head.modules[0].methods[0].body_hash = "б".into();
    assert_eq!(
        compare(&base, &head).methods_changed,
        vec![MethodChange {
            module: key("Новый"),
            method: "ОБРАБОТАТЬ".into(),
            base_module: key("Старый"),
            base_method: "Обработать".into(),
            line: 1,
            base_line: 1,
        }]
    );
}

#[test]
fn conditional_declarations_keep_identity_and_remaining_declaration_order() {
    // Both conditional declarations change bodies and headers.
    let mut first = method("Метод", "я");
    first.line_start = 2;
    first.signature_hash = "я".into();
    let mut second = method("Метод", "а");
    second.line_start = 8;
    second.signature_hash = "а".into();
    let a = module("Модуль", vec![first, second]);
    let mut b = a.clone();
    for (i, m) in b.methods.iter_mut().enumerate() {
        m.body_hash = format!("новое тело {i}");
        m.signature_hash = format!("новый заголовок {i}");
    }
    let base = snapshot(vec![a], vec![]);
    let head = snapshot(vec![b], vec![]);
    let matched = match_revisions(&base, &head, &[]);
    assert_eq!(
        matched.methods_matched,
        (0..2)
            .map(|i| MethodMatch {
                base_module: key("Модуль"),
                base_index: i,
                head_module: key("Модуль"),
                head_index: i
            })
            .collect::<Vec<_>>()
    );
    let result = diff_with_match(&matched, &base, &metrics(vec![]), &head, &metrics(vec![]), &[]);
    assert_eq!(result.methods_added, vec![]);
    assert_eq!(
        result.methods_changed,
        vec![changed("Модуль", "Модуль", "Метод"); 2]
    );
}

#[test]
fn conditional_unchanged_declaration_does_not_hide_extra_or_changed_declaration() {
    let a = module("Модуль", vec![method("Метод", "а")]);
    let mut b = a.clone();
    b.methods.push(method("метод", "б"));
    let base = snapshot(vec![a], vec![]);
    let head = snapshot(vec![b], vec![]);
    assert_eq!(
        compare(&base, &head).methods_added,
        vec![added("Модуль", "метод")]
    );
    assert_eq!(compare(&base, &head).methods_changed, vec![]);
    assert_eq!(compare(&head, &base).methods_added, vec![]);
    assert_eq!(compare(&head, &base).methods_changed, vec![]);
}

#[test]
fn similarity_pair_inside_module_is_renamed_and_changed() {
    let mut a = module("Модуль", vec![method("ОбработкаПервого", "а")]);
    a.methods[0].body_sketch = (1..=16).collect();
    let mut b = a.clone();
    b.methods[0].name = "СовсемДругойМетод".into();
    b.methods[0].signature_hash = "другой заголовок".into();
    b.methods[0].body_hash = "б".into();
    let result = compare(&snapshot(vec![a], vec![]), &snapshot(vec![b], vec![]));
    assert_eq!(result.methods_added, vec![]);
    assert_eq!(result.methods_moved, vec![]);
    let pair = MethodChange {
        base_module: key("Модуль"),
        base_method: "ОбработкаПервого".into(),
        base_line: 1,
        module: key("Модуль"),
        method: "СовсемДругойМетод".into(),
        line: 1,
    };
    assert_eq!(result.methods_renamed, vec![pair.clone()]);
    assert_eq!(result.methods_changed, vec![pair]);
}

#[test]
fn new_diff_fields_roundtrip_with_stable_module_and_method_order() {
    let base = snapshot(vec![], vec![]);
    let a = module("Я", vec![method("Я", "я"), method("А", "а")]);
    let b = module("А", vec![method("Б", "б")]);
    let one = compare(&base, &snapshot(vec![a.clone(), b.clone()], vec![]));
    let two = compare(&base, &snapshot(vec![b, a], vec![]));
    assert_eq!(
        one.methods_added,
        vec![added("А", "Б"), added("Я", "А"), added("Я", "Я")]
    );
    let json = serde_json::to_string(&one).unwrap();
    assert_eq!(json, serde_json::to_string(&two).unwrap());
    assert_eq!(serde_json::from_str::<DiffResult>(&json).unwrap(), one);
}

#[test]
fn local_rename_keeps_legacy_export_removal_behavior() {
    let mut a = module("Модуль", vec![method("ОбработкаПервого", "а")]);
    a.methods[0].body_sketch = (1..=16).collect();
    let caller = module("Клиент", vec![]);
    let base = snapshot(
        vec![a.clone(), caller.clone()],
        vec![edge(&caller, &a, "ОбработкаПервого", 4)],
    );
    let mut b = a.clone();
    b.methods[0].name = "СовсемДругоеИмя".into();
    b.methods[0].signature_hash = "новый заголовок".into();
    let head = snapshot(vec![b, caller.clone()], vec![]);
    let result = compare(&base, &head);
    assert_eq!(result.methods_added, vec![]);
    assert_eq!(
        result.methods_renamed,
        vec![MethodChange {
            base_module: key("Модуль"),
            base_method: "ОбработкаПервого".into(),
            base_line: 1,
            module: key("Модуль"),
            method: "СовсемДругоеИмя".into(),
            line: 1
        }]
    );
    assert_eq!(result.methods_changed, vec![]);
    assert_eq!(
        result.exports_changed,
        vec![ExportChange {
            module: a.key,
            method: "ОбработкаПервого".into(),
            change: ExportChangeKind::Removed,
            base_line: Some(1),
            callers_base: vec![SiteRef {
                file: caller.path,
                line: 4
            }],
            callers_head: vec![],
            compatibility: Compatibility::Incompatible,
            ..Default::default()
        }]
    );
}

#[test]
fn swapping_conditional_bodies_changes_both_positional_pairs() {
    let mut first = method("Итог", "возврат-1");
    first.line_start = 2;
    let mut second = method("Итог", "возврат-2");
    second.line_start = 8;
    let a = module("Расчёты", vec![first, second]);
    let caller = module("Клиент", vec![]);
    let base = snapshot(
        vec![a.clone(), caller.clone()],
        vec![edge(&caller, &a, "Итог", 20)],
    );
    let mut head = base.clone();
    head.modules[0].methods[0].body_hash = "возврат-2".into();
    head.modules[0].methods[1].body_hash = "возврат-1".into();
    let result = compare(&base, &head);
    assert_eq!(
        result.methods_changed,
        vec![changed("Расчёты", "Расчёты", "Итог"); 2]
    );
    assert_eq!(result.methods_added, vec![]);
}

#[test]
fn only_one_of_two_conditional_exports_is_moved() {
    let mut first = method("Итог", "возврат-1");
    first.line_start = 2;
    let mut second = method("Итог", "возврат-2");
    second.line_start = 8;
    let a = module("А", vec![first.clone(), second]);
    let b = module("Б", vec![first]);
    let caller = module("Клиент", vec![]);
    let base = snapshot(
        vec![a.clone(), caller.clone()],
        vec![edge(&caller, &a, "Итог", 20)],
    );
    let head = snapshot(vec![b, caller.clone()], vec![]);
    let result = compare(&base, &head);
    assert_eq!(
        result.exports_changed,
        [ExportChangeKind::Removed, ExportChangeKind::Moved].map(|change| ExportChange {
            compatibility: if change == ExportChangeKind::Removed {
                Compatibility::Incompatible
            } else {
                Compatibility::NotApplicable
            },
            module: a.key.clone(),
            method: "Итог".into(),
            base_line: Some(1),
            head_line: (change == ExportChangeKind::Moved).then_some(1),
            change,
            callers_base: vec![SiteRef {
                file: caller.path.clone(),
                line: 20
            }],
            callers_head: vec![],

            ..Default::default()
        })
    );
    assert_eq!(result.methods_moved.len(), 1);

    // Moving the second branch preserves the interface while the exported name remains.
    let retained = module("А", vec![a.methods[0].clone()]);
    let moved = module("Б", vec![a.methods[1].clone()]);
    let head = snapshot(vec![retained, moved, caller], base.edges.clone());
    let result = compare(&base, &head);
    assert_eq!(result.exports_changed, []);
    assert_eq!(result.methods_moved.len(), 1);
}

#[test]
fn near_name_inside_same_module_is_renamed_and_changed() {
    let base = snapshot(
        vec![module("Расчёты", vec![method("РассчитатьСумму", "1")])],
        vec![],
    );
    let head = snapshot(
        vec![module("Расчёты", vec![method("РассчитатьСуммы", "2")])],
        vec![],
    );
    let result = compare(&base, &head);
    assert_eq!(result.methods_added, vec![]);
    let pair = MethodChange {
        base_module: key("Расчёты"),
        base_method: "РассчитатьСумму".into(),
        base_line: 1,
        module: key("Расчёты"),
        method: "РассчитатьСуммы".into(),
        line: 1,
    };
    assert_eq!(result.methods_renamed, vec![pair.clone()]);
    assert_eq!(result.methods_changed, vec![pair]);
    assert_eq!(result.methods_moved, vec![]);
}

#[test]
fn conditional_export_summary_preserves_removed_declaration_spelling() {
    let mut first = method("Итог", "возврат-1");
    first.line_start = 2;
    let mut second = method("ИТОГ", "возврат-2");
    second.line_start = 8;
    let a = module("Расчёты", vec![first.clone(), second]);
    let caller = module("Клиент", vec![]);
    let base = snapshot(
        vec![a.clone(), caller.clone()],
        vec![edge(&caller, &a, "Итог", 20)],
    );
    let head = snapshot(vec![module("Расчёты", vec![first]), caller.clone()], vec![]);
    assert_eq!(compare(&base, &head).exports_changed, Vec::<ExportChange>::new());
}
