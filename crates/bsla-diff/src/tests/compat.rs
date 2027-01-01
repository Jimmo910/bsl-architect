use super::*;

pub(super) fn param(name: &str, default: Option<&str>, by_value: bool) -> Param {
    Param {
        name: name.into(),
        default: default.map(str::to_string),
        by_value,
    }
}
pub(super) fn signature(parameters: Vec<Param>) -> Method {
    Method {
        parameters,
        visibility: Visibility::Public,
        ..method("Рассчитать", "тело")
    }
}
pub(super) fn compare_signature(base: Method, mut head: Method) -> ExportChange {
    head.signature_hash = "новая сигнатура".into();
    let target = module("Интерфейс", vec![base]);
    let caller = module("Клиент", vec![]);
    let result = compare(
        &snapshot(
            vec![target.clone(), caller.clone()],
            vec![edge(&caller, &target, "Рассчитать", 10)],
        ),
        &snapshot(
            vec![module("Интерфейс", vec![head]), caller.clone()],
            vec![edge(&caller, &target, "Рассчитать", 10)],
        ),
    );
    assert_eq!(result.exports_changed.len(), 1);
    result.exports_changed[0].clone()
}
macro_rules! signature_case {
    ($name:ident, $a:expr, $b:expr, $class:ident, $details:expr) => {
        #[test]
        fn $name() {
            let result = compare_signature(signature($a), signature($b));
            assert_eq!(result.change, ExportChangeKind::SignatureChanged);
            assert_eq!(result.compatibility, Compatibility::$class);
            assert_eq!(result.details, $details);
            assert!(result.public);
        }
    };
}
signature_case!(
    optional_tail_is_compatible,
    vec![param("А", None, false)],
    vec![param("А", None, false), param("Б", Some("0"), false)],
    Compatible,
    vec![SignatureChange::ParamAdded {
        name: "Б".into(),
        index: 1,
        optional: true
    }]
);
signature_case!(
    mandatory_tail_breaks,
    vec![param("А", None, false)],
    vec![param("А", None, false), param("Б", None, false)],
    Incompatible,
    vec![SignatureChange::ParamAdded {
        name: "Б".into(),
        index: 1,
        optional: false
    }]
);
signature_case!(
    optional_middle_breaks,
    vec![param("А", None, false), param("Б", Some("0"), false)],
    vec![
        param("А", None, false),
        param("Новый", Some("0"), false),
        param("Б", Some("0"), false)
    ],
    Incompatible,
    vec![SignatureChange::ParamAdded {
        name: "Новый".into(),
        index: 1,
        optional: true
    }]
);
signature_case!(
    parameter_removed_breaks,
    vec![param("А", None, false), param("Б", Some("0"), false)],
    vec![param("А", None, false)],
    Incompatible,
    vec![SignatureChange::ParamRemoved {
        name: "Б".into(),
        index: 1
    }]
);
signature_case!(
    order_change_breaks,
    vec![param("А", None, false), param("Б", None, false)],
    vec![param("Б", None, false), param("А", None, false)],
    Incompatible,
    vec![SignatureChange::ParamsReordered]
);
signature_case!(
    default_added_is_compatible,
    vec![param("А", None, false)],
    vec![param("А", Some("0"), false)],
    Compatible,
    vec![SignatureChange::DefaultAdded { name: "А".into() }]
);
signature_case!(
    default_removed_breaks,
    vec![param("А", Some("0"), false)],
    vec![param("А", None, false)],
    Incompatible,
    vec![SignatureChange::DefaultRemoved { name: "А".into() }]
);
signature_case!(
    default_changed_is_compatible,
    vec![param("А", Some("0"), false)],
    vec![param("А", Some("1"), false)],
    Compatible,
    vec![SignatureChange::DefaultChanged { name: "А".into() }]
);
signature_case!(
    by_value_added_breaks,
    vec![param("А", None, false)],
    vec![param("А", None, true)],
    Incompatible,
    vec![SignatureChange::ByValueChanged { name: "А".into() }]
);
signature_case!(
    by_value_removed_breaks,
    vec![param("А", None, true)],
    vec![param("А", None, false)],
    Incompatible,
    vec![SignatureChange::ByValueChanged { name: "А".into() }]
);
signature_case!(
    parameter_renamed_is_compatible,
    vec![param("А", None, false)],
    vec![param("НовоеИмя", None, false)],
    Compatible,
    vec![SignatureChange::ParamRenamed {
        from: "А".into(),
        to: "НовоеИмя".into(),
        index: 0
    }]
);
#[test]
fn procedure_function_and_async_changes_break() {
    for (a, b) in [
        (MethodKind::Procedure, MethodKind::Function),
        (MethodKind::Function, MethodKind::Procedure),
    ] {
        let base = Method {
            kind: a,
            ..signature(vec![])
        };
        let head = Method {
            kind: b,
            ..base.clone()
        };
        let change = compare_signature(base, head);
        assert_eq!(
            (change.compatibility, change.details),
            (Compatibility::Incompatible, vec![SignatureChange::KindChanged])
        );
    }
    let base = signature(vec![]);
    let head = Method {
        is_async: true,
        ..base.clone()
    };
    let change = compare_signature(base, head);
    assert_eq!(
        (change.compatibility, change.details),
        (Compatibility::Incompatible, vec![SignatureChange::AsyncChanged])
    );
}
#[test]
fn body_only_and_service_without_callers() {
    let base = signature(vec![]);
    let head = Method {
        body_hash: "новое тело".into(),
        ..base.clone()
    };
    // A compatible change to a public method without callers produces no entry.
    let a = snapshot(vec![module("Интерфейс", vec![base.clone()])], vec![]);
    let mut b = snapshot(vec![module("Интерфейс", vec![head])], vec![]);
    assert_eq!(compare(&a, &b).exports_changed, vec![]);
    let caller = module("Клиент", vec![]);
    b.modules.push(caller.clone());
    b.edges.push(edge(&caller, &a.modules[0], "Рассчитать", 10));
    let result = compare(&a, &b);
    assert_eq!(
        (
            result.exports_changed[0].change.clone(),
            result.exports_changed[0].compatibility.clone()
        ),
        (ExportChangeKind::BodyChanged, Compatibility::BodyOnly)
    );
    let base = Method {
        visibility: Visibility::Private,
        ..base
    };
    let head = Method {
        parameters: vec![param("Новый", None, false)],
        signature_hash: "новый".into(),
        ..base.clone()
    };
    assert_eq!(
        compare(
            &snapshot(vec![module("Интерфейс", vec![base])], vec![]),
            &snapshot(vec![module("Интерфейс", vec![head])], vec![])
        )
        .exports_changed,
        vec![]
    );
}
#[test]
fn added_public_and_new_export_are_compatible() {
    for previous in [
        vec![],
        vec![Method {
            export: false,
            ..signature(vec![])
        }],
    ] {
        let base_line = (!previous.is_empty()).then_some(1);
        let result = compare(
            &snapshot(vec![module("Интерфейс", previous)], vec![]),
            &snapshot(vec![module("Интерфейс", vec![signature(vec![])])], vec![]),
        );
        assert_eq!(
            result.exports_changed,
            vec![ExportChange {
                module: key("Интерфейс"),
                method: "Рассчитать".into(),
                change: ExportChangeKind::Added,
                base_line,
                head_line: Some(1),
                compatibility: Compatibility::Compatible,
                public: true,
                ..Default::default()
            }]
        );
    }
}
#[test]
fn public_masks_and_moves_break_old_full_name() {
    let method = method("Рассчитать", "тело");
    let base = snapshot(vec![module("Старый", vec![method.clone()])], vec![]);
    let head = snapshot(vec![module("Новый", vec![method])], vec![]);
    let result = diff_with_public_api(
        &base,
        &GraphMetrics::default(),
        &head,
        &GraphMetrics::default(),
        &[],
        &["сТаРыЙ.рАсСчИтАтЬ".into()],
    );
    assert_eq!(result.exports_changed.len(), 1);
    assert_eq!(
        (
            result.exports_changed[0].change.clone(),
            result.exports_changed[0].compatibility.clone(),
            result.exports_changed[0].public
        ),
        (ExportChangeKind::Moved, Compatibility::Incompatible, true)
    );
    assert_eq!(compare(&base, &head).exports_changed, vec![]);
}
#[test]
fn export_removed_with_resolved_call_is_removed_call() {
    let target = module("Интерфейс", vec![signature(vec![])]);
    let caller = module("Клиент", vec![]);
    let base = snapshot(
        vec![target.clone(), caller.clone()],
        vec![edge(&caller, &target, "Рассчитать", 10)],
    );
    let mut head = base.clone();
    head.modules[0].methods[0].export = false;
    head.modules[0].methods[0].signature_hash = "без экспорта".into();
    let result = compare(&base, &head);
    assert_eq!(
        result.removed_calls,
        vec![RemovedCall {
            kind: RemovedKind::ExportRemoved,
            module: target.name.clone(),
            target: Some(target.key.clone()),
            method: "Рассчитать".into(),
            file: caller.path,
            line: 10,
            from_module: caller.key,
            from_method: Some("Вызвать".into()),
        }]
    );
    assert_eq!(result.exports_changed[0].change, ExportChangeKind::ExportRemoved);
    assert_eq!(
        result.exports_changed[0].compatibility,
        Compatibility::Incompatible
    );
}
#[test]
fn annotation_changes_are_diffed_by_shared_pairs() {
    let old = Method {
        annotations: vec![Annotation {
            name: "После".into(),
            argument: Some("Типовой".into()),
        }],
        extension_hook: true,
        ..method("Обёртка", "тело")
    };
    let new = Method {
        annotations: vec![Annotation {
            name: "Around".into(),
            argument: Some("ТИПОВОЙ".into()),
        }],
        ..old.clone()
    };
    let base = snapshot(vec![module("Перехват", vec![old])], vec![]);
    let head = snapshot(vec![module("Перехват", vec![new])], vec![]);
    let result = compare(&base, &head);
    assert_eq!(result.modules_changed, vec![key("Перехват")]);
    let mut expected_change = MethodChange {
        module: key("Перехват"),
        method: "Обёртка".into(),
        base_module: key("Перехват"),
        base_method: "Обёртка".into(),
        ..Default::default()
    };
    expected_change.line = 1;
    expected_change.base_line = 1;
    assert_eq!(result.methods_changed, vec![expected_change]);
    assert_eq!(
        result.hooks_changed,
        vec![HookChange {
            module: key("Перехват"),
            method: "Обёртка".into(),
            line: 1,
            base: Some(HookState {
                kind: HookKind::After,
                target: Some("Типовой".into()),
                proceeds: false
            }),
            head: HookState {
                kind: HookKind::Around,
                target: Some("ТИПОВОЙ".into()),
                proceeds: false
            }
        }]
    );
    assert_eq!(compare(&head, &head).hooks_changed, vec![]);
}

#[test]
fn public_removed_with_remaining_unbound_call_is_not_lost() {
    let target = module("Интерфейс", vec![signature(vec![])]);
    let caller = module("Клиент", vec![]);
    let base = snapshot(vec![target.clone(), caller.clone()], vec![]);
    let head = snapshot(vec![module("Интерфейс", vec![]), caller.clone()], vec![]);
    let call = unbound(&caller, "Интерфейс", "Рассчитать", true, 10);
    let result = diff(
        &base,
        &GraphMetrics::default(),
        &head,
        &GraphMetrics::default(),
        &[call],
    );
    assert_eq!(result.exports_changed.len(), 1);
    assert_eq!(
        result.exports_changed[0].callers_head,
        vec![SiteRef {
            file: caller.path,
            line: 10
        }]
    );
    assert_eq!(result.removed_calls.len(), 1);
}
#[test]
fn renamed_module_with_export_removed_still_blocks_resolved_call() {
    let mut target = module("Старый", vec![signature(vec![])]);
    target.uuid = Some("тот-же".into());
    let caller = module("Клиент", vec![]);
    let base = snapshot(
        vec![target.clone(), caller.clone()],
        vec![edge(&caller, &target, "Рассчитать", 10)],
    );
    let mut renamed = module("Новый", target.methods.clone());
    renamed.uuid = target.uuid;
    renamed.methods[0].export = false;
    renamed.methods[0].signature_hash = "без экспорта".into();
    let head = snapshot(
        vec![renamed.clone(), caller.clone()],
        vec![edge(&caller, &renamed, "Рассчитать", 10)],
    );
    let result = compare(&base, &head);
    assert_eq!(
        result
            .removed_calls
            .iter()
            .map(|c| (c.module.as_str(), c.target.clone(), c.line))
            .collect::<Vec<_>>(),
        vec![("Новый", Some(key("Старый")), 10)]
    );
    assert_eq!(result.exports_changed[0].change, ExportChangeKind::ExportRemoved);
}

#[test]
fn removing_export_preserves_internal_calls_and_ignores_unrelated_methods() {
    let target = module(
        "Интерфейс",
        vec![signature(vec![]), method("Другой", "другое тело")],
    );
    let caller = module("Клиент", vec![]);
    let base = snapshot(
        vec![target.clone(), caller.clone()],
        vec![
            edge(&target, &target, "Рассчитать", 4),
            edge(&caller, &target, "Другой", 10),
        ],
    );
    let mut head = base.clone();
    head.modules[0].methods[0].export = false;
    head.modules[0].methods[0].signature_hash = "без экспорта".into();
    let result = compare(&base, &head);
    assert_eq!(result.removed_calls, vec![]);
    assert_eq!(
        result.exports_changed,
        vec![ExportChange {
            module: target.key,
            method: "Рассчитать".into(),
            change: ExportChangeKind::ExportRemoved,
            base_line: Some(1),
            head_line: Some(1),
            compatibility: Compatibility::Incompatible,
            public: true,
            ..Default::default()
        }]
    );
}

#[test]
fn export_removed_still_blocks_a_test_only_caller_of_a_private_method() {
    for role in [ProjectRole::Production, ProjectRole::Test] {
        let mut target = module(
            "Интерфейс",
            vec![Method {
                visibility: Visibility::Private,
                ..signature(vec![])
            }],
        );
        if role == ProjectRole::Test {
            target.project = "yaxunit".into();
            target.key = ModuleKey::new("yaxunit", &target.owner, None);
            target.path = "yaxunit/Интерфейс.bsl".into();
        }
        target.role = role.clone();
        let mut caller = module("Проверка", vec![]);
        caller.role = ProjectRole::Test;
        caller.project = "yaxunit".into();
        caller.key = ModuleKey::new("yaxunit", &caller.owner, None);
        caller.path = "yaxunit/Проверка.bsl".into();
        let base = snapshot(
            vec![target.clone(), caller.clone()],
            vec![edge(&caller, &target, "Рассчитать", 10)],
        );
        let mut head = base.clone();
        head.modules[0].methods[0].export = false;
        head.modules[0].methods[0].signature_hash = "без экспорта".into();
        let result = compare(&base, &head);
        assert_eq!(
            result.exports_changed.len(),
            usize::from(role == ProjectRole::Production)
        );
        assert_eq!(
            result.removed_calls,
            vec![RemovedCall {
                kind: RemovedKind::ExportRemoved,
                module: target.name.clone(),
                target: Some(target.key.clone()),
                method: "Рассчитать".into(),
                file: caller.path,
                line: 10,
                from_module: caller.key,
                from_method: Some("Вызвать".into()),
            }]
        );
    }
}

signature_case!(
    two_optional_insertions_preserve_the_surviving_parameter,
    vec![param("Сумма", None, false), param("Валюта", Some("0"), false)],
    vec![
        param("Сумма", None, false),
        param("Скидка", Some("0"), false),
        param("Валюта", Some("0"), false),
        param("Флаг", Some("0"), false)
    ],
    Incompatible,
    vec![
        SignatureChange::ParamAdded {
            name: "Скидка".into(),
            index: 1,
            optional: true
        },
        SignatureChange::ParamAdded {
            name: "Флаг".into(),
            index: 3,
            optional: true
        }
    ]
);

#[test]
fn added_conditional_copy_cannot_hide_the_changed_first_declaration() {
    let old = signature(vec![param("А", None, false)]);
    let changed = Method {
        parameters: vec![param("А", None, false), param("Б", None, false)],
        signature_hash: "обязательный".into(),
        ..old.clone()
    };
    let copy = Method {
        line_start: 10,
        name_line: 10,
        line_end: 12,
        ..old.clone()
    };
    let result = compare(
        &snapshot(vec![module("Интерфейс", vec![old])], vec![]),
        &snapshot(vec![module("Интерфейс", vec![changed, copy])], vec![]),
    );
    assert_eq!(result.methods_changed.len(), 1);
    assert_eq!(
        result
            .exports_changed
            .iter()
            .map(|c| (c.change.clone(), c.compatibility.clone(), c.details.clone()))
            .collect::<Vec<_>>(),
        vec![(
            ExportChangeKind::SignatureChanged,
            Compatibility::Incompatible,
            vec![SignatureChange::ParamAdded {
                name: "Б".into(),
                index: 1,
                optional: false
            }]
        ),]
    );
}

#[test]
fn public_test_only_callers_and_same_line_multiplicity_are_preserved() {
    let target = module("Интерфейс", vec![signature(vec![])]);
    for test in [false, true] {
        let mut caller = module("Клиент", vec![]);
        if test {
            caller.role = ProjectRole::Test;
        }
        let first = edge(&caller, &target, "Рассчитать", 10);
        let mut second = first.clone();
        second.col += 20;
        second.method_col += 20;
        let base = snapshot(vec![target.clone(), caller.clone()], vec![first, second]);
        let mut head = base.clone();
        head.modules[0].methods[0].export = false;
        head.modules[0].methods[0].signature_hash = "закрыт".into();
        let result = compare(&base, &head);
        assert_eq!(result.removed_calls.len(), 2);
        assert_eq!(result.exports_changed.len(), 1);
        assert_eq!(
            result.exports_changed[0].callers_head,
            vec![
                SiteRef {
                    file: caller.path.clone(),
                    line: 10
                };
                2
            ]
        );
    }
}

#[test]
fn retained_exported_declaration_does_not_break_its_callers() {
    let mut server = signature(vec![]);
    server.context = MethodContext::Server;
    let mut client = server.clone();
    client.context = MethodContext::Client;
    client.name_line = 10;
    client.line_start = 10;
    client.line_end = 12;
    let target = module("Интерфейс", vec![server, client]);
    let mut caller = module(
        "Клиент",
        vec![Method {
            context: MethodContext::Client,
            ..method("Вызвать", "вызов")
        }],
    );
    caller.methods[0].line_end = 30;
    let base = snapshot(
        vec![target.clone(), caller.clone()],
        vec![edge(&caller, &target, "Рассчитать", 20)],
    );
    let mut head = base.clone();
    head.modules[0].methods[0].export = false;
    head.modules[0].methods[0].signature_hash = "закрыт сервер".into();
    assert_eq!(compare(&base, &head).removed_calls, vec![]);
    head.modules[1].methods[0].context = MethodContext::Server;
    assert_eq!(compare(&base, &head).removed_calls.len(), 1);
    // Missing context cannot establish removal of an accessible declaration.
    head.modules[1].methods[0].context = MethodContext::Unspecified;
    assert_eq!(compare(&base, &head).removed_calls, vec![]);
}

#[test]
fn public_exported_hook_is_also_an_interface_addition() {
    let hook = Method {
        extension_hook: true,
        annotations: vec![Annotation {
            name: "После".into(),
            argument: Some("Записать".into()),
        }],
        ..signature(vec![])
    };
    let result = compare(
        &snapshot(vec![], vec![]),
        &snapshot(vec![module("Интерфейс", vec![hook])], vec![]),
    );
    assert_eq!(
        result
            .exports_changed
            .iter()
            .map(|c| (&c.method, &c.change, &c.compatibility))
            .collect::<Vec<_>>(),
        vec![(
            &"Рассчитать".to_string(),
            &ExportChangeKind::Added,
            &Compatibility::Compatible
        )]
    );
    assert_eq!(result.hooks_changed.len(), 1);
    assert_eq!(result.hooks_changed[0].head.kind, HookKind::After);
}

#[test]
fn moved_public_method_does_not_mark_migrated_callers_as_broken() {
    let old = module("Старый", vec![signature(vec![])]);
    let new = module("Новый", old.methods.clone());
    let caller = module("Клиент", vec![]);
    let base = snapshot(
        vec![old.clone(), caller.clone()],
        vec![edge(&caller, &old, "Рассчитать", 10)],
    );
    let head = snapshot(
        vec![new.clone(), caller.clone()],
        vec![edge(&caller, &new, "Рассчитать", 10)],
    );
    let result = compare(&base, &head);
    assert_eq!(result.exports_changed.len(), 1);
    assert_eq!(result.exports_changed[0].change, ExportChangeKind::Moved);
    assert_eq!(result.exports_changed[0].callers_base.len(), 1);
    assert_eq!(result.exports_changed[0].callers_head, vec![]);
}

#[test]
fn moved_public_method_keeps_only_the_old_name_calls_as_affected() {
    let old = module("Старый", vec![signature(vec![])]);
    let new = module("Новый", old.methods.clone());
    let caller = module("Клиент", vec![]);
    let base = snapshot(
        vec![old.clone(), caller.clone()],
        vec![edge(&caller, &old, "Рассчитать", 10)],
    );
    let head = snapshot(
        vec![new.clone(), caller.clone()],
        vec![edge(&caller, &new, "Рассчитать", 10)],
    );
    let unbound = unbound(&caller, "Старый", "Рассчитать", true, 11);
    let result = diff(
        &base,
        &GraphMetrics::default(),
        &head,
        &GraphMetrics::default(),
        &[unbound],
    );
    assert_eq!(
        result.exports_changed[0].callers_head,
        vec![SiteRef {
            file: caller.path,
            line: 11
        }]
    );
    assert_eq!(result.removed_calls.len(), 1);
}

#[test]
fn swapping_conditional_hook_annotations_changes_the_module() {
    let first = Method {
        extension_hook: true,
        annotations: vec![Annotation {
            name: "Вместо".into(),
            argument: Some("Записать".into()),
        }],
        ..method("Обёртка", "тело")
    };
    let second = Method {
        name_line: 10,
        line_start: 10,
        line_end: 12,
        annotations: vec![Annotation {
            name: "Вместо".into(),
            argument: Some("Прочитать".into()),
        }],
        ..first.clone()
    };
    let base = snapshot(vec![module("Перехват", vec![first, second])], vec![]);
    let mut head = base.clone();
    let annotations = head.modules[0].methods[0].annotations.clone();
    head.modules[0].methods[0].annotations = head.modules[0].methods[1].annotations.clone();
    head.modules[0].methods[1].annotations = annotations;
    let result = compare(&base, &head);
    assert_eq!(result.modules_changed, vec![key("Перехват")]);
    assert_eq!(result.methods_changed.len(), 2);
    assert_eq!(
        result
            .hooks_changed
            .iter()
            .map(|c| (c.line, c.head.target.as_deref()))
            .collect::<Vec<_>>(),
        vec![(1, Some("Прочитать")), (10, Some("Записать"))]
    );
}
