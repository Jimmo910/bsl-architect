use super::*;

fn compatibility_findings(
    change: ExportChangeKind,
    compatibility: Compatibility,
    public: bool,
    callers: bool,
) -> Vec<Finding> {
    let target = module("Интерфейс");
    let head = snapshot(vec![target.clone()]);
    let graph = GraphMetrics::default();
    let mut diff = DiffResult {
        exports_changed: vec![ExportChange {
            module: target.key.clone(),
            method: "Рассчитать".into(),
            change,
            compatibility,
            public,
            callers_base: vec![site(7)],
            callers_head: if callers { vec![site(8)] } else { vec![] },
            ..Default::default()
        }],
        ..Default::default()
    };
    if matches!(
        diff.exports_changed[0].change,
        ExportChangeKind::Removed | ExportChangeKind::ExportRemoved
    ) && callers
    {
        diff.removed_calls
            .push(removed_call("Интерфейс", "Рассчитать", 8, RemovedKind::Method));
    }
    let mut settings = Settings::default();
    for (name, level) in &mut settings.rules {
        if !["removed-call", "export-changed", "api-break"].contains(&name.as_str()) {
            *level = RuleLevel::Off;
        }
    }
    run(&head, &graph, Some((&head, &graph)), Some(&diff), &settings)
}
macro_rules! row {
    ($name:ident,$kind:ident,$class:ident,$public:expr,$callers:expr,$rules:expr) => {
        #[test]
        fn $name() {
            assert_eq!(
                compatibility_findings(
                    ExportChangeKind::$kind,
                    Compatibility::$class,
                    $public,
                    $callers
                )
                .iter()
                .map(|f| f.rule.as_str())
                .collect::<Vec<_>>(),
                $rules
            );
        }
    };
}
row!(
    removed_with_callers_is_block_and_json_info,
    Removed,
    Incompatible,
    true,
    true,
    vec!["removed-call", "export-changed"]
);
row!(
    export_removed_with_callers_is_block_and_json_info,
    ExportRemoved,
    Incompatible,
    false,
    true,
    vec!["removed-call", "export-changed"]
);
row!(
    public_removed_without_callers_breaks,
    Removed,
    Incompatible,
    true,
    false,
    vec!["api-break"]
);
row!(
    public_export_removed_without_callers_breaks,
    ExportRemoved,
    Incompatible,
    true,
    false,
    vec!["api-break"]
);
row!(
    private_removed_without_head_callers_is_info,
    Removed,
    Incompatible,
    false,
    false,
    vec!["export-changed"]
);
row!(
    private_export_removed_without_head_callers_is_info,
    ExportRemoved,
    Incompatible,
    false,
    false,
    vec!["export-changed"]
);
row!(
    public_move_breaks_even_with_callers,
    Moved,
    Incompatible,
    true,
    true,
    vec!["api-break"]
);
row!(
    private_move_remains_info,
    Moved,
    NotApplicable,
    false,
    true,
    vec!["export-changed"]
);
row!(
    public_move_without_head_callers_breaks,
    Moved,
    Incompatible,
    true,
    false,
    vec!["api-break"]
);
row!(
    incompatible_signature_with_callers_breaks,
    SignatureChanged,
    Incompatible,
    false,
    true,
    vec!["api-break"]
);
row!(
    public_signature_without_callers_breaks,
    SignatureChanged,
    Incompatible,
    true,
    false,
    vec!["api-break"]
);
row!(
    private_signature_without_head_callers_is_silent,
    SignatureChanged,
    Incompatible,
    false,
    false,
    Vec::<&str>::new()
);
row!(
    compatible_signature_with_callers_is_info,
    SignatureChanged,
    Compatible,
    false,
    true,
    vec!["export-changed"]
);
row!(
    body_with_callers_is_info,
    BodyChanged,
    BodyOnly,
    false,
    true,
    vec!["export-changed"]
);
row!(
    body_without_head_callers_is_silent,
    BodyChanged,
    BodyOnly,
    true,
    false,
    Vec::<&str>::new()
);
row!(
    public_added_is_info,
    Added,
    Compatible,
    true,
    false,
    vec!["export-changed"]
);

fn hook(kind: HookKind, proceeds: bool, target: &str) -> HookState {
    HookState {
        kind,
        proceeds,
        target: Some(target.into()),
    }
}
fn hook_findings(base: Option<HookState>, head: HookState, settings: &Settings) -> Vec<Finding> {
    let module = module("Перехват");
    let snapshot = snapshot(vec![module.clone()]);
    let graph = GraphMetrics::default();
    let diff = DiffResult {
        hooks_changed: vec![HookChange {
            module: module.key,
            method: "Обёртка".into(),
            line: 5,
            base,
            head,
        }],
        ..Default::default()
    };
    run(
        &snapshot,
        &graph,
        Some((&snapshot, &graph)),
        Some(&diff),
        settings,
    )
}
#[test]
fn hook_replace_covers_new_transition_lost_proceed_and_target_change() {
    for base in [
        None,
        Some(hook(HookKind::After, false, "типовой")),
        Some(hook(HookKind::Around, true, "типовой")),
        Some(hook(HookKind::Around, false, "старый")),
    ] {
        let found = hook_findings(
            base,
            hook(HookKind::Around, false, "типовой"),
            &Settings::default(),
        );
        assert_eq!(
            found.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(),
            vec!["hook-replace"]
        );
        assert_eq!(found[0].level, Level::Warn);
        assert_eq!(
            found[0].sites,
            vec![SiteRef {
                file: module("Перехват").path,
                line: 5
            }]
        );
    }
}
#[test]
fn hook_modifying_covers_wrappers_change_validate_and_target_change() {
    for (base, head) in [
        (None, hook(HookKind::Around, true, "типовой")),
        (None, hook(HookKind::ChangeAndValidate, false, "типовой")),
        (
            Some(hook(HookKind::Around, true, "старый")),
            hook(HookKind::Around, true, "типовой"),
        ),
    ] {
        let found = hook_findings(base, head, &Settings::default());
        assert_eq!(
            found.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(),
            vec!["hook-modifying"]
        );
        assert_eq!(found[0].level, Level::Info);
    }
}
#[test]
fn unchanged_before_after_and_added_proceed_do_not_warn() {
    for (base, head) in [
        (None, hook(HookKind::Before, false, "типовой")),
        (None, hook(HookKind::After, false, "типовой")),
        (
            Some(hook(HookKind::Around, false, "типовой")),
            hook(HookKind::Around, false, "типовой"),
        ),
        (
            Some(hook(HookKind::Around, false, "типовой")),
            hook(HookKind::Around, true, "типовой"),
        ),
    ] {
        assert_eq!(hook_findings(base, head, &Settings::default()), vec![]);
    }
}
#[test]
fn api_break_groups_methods_caps_names_and_uses_real_signatures() {
    let old = Method {
        parameters: vec![Param {
            name: "Параметр".into(),
            ..Default::default()
        }],
        export: true,
        name_line: 1,
        ..method("Рассчитать")
    };
    let new = Method {
        kind: MethodKind::Function,
        ..old.clone()
    };
    let mut a = module("Интерфейс");
    a.methods = vec![old];
    let mut b = a.clone();
    b.methods = vec![new];
    let base = snapshot(vec![a.clone()]);
    let head = snapshot(vec![b]);
    let graph = GraphMetrics::default();
    let diff = DiffResult {
        exports_changed: (0..7)
            .map(|i| ExportChange {
                module: a.key.clone(),
                method: if i == 0 {
                    "Рассчитать".into()
                } else {
                    format!("Рассчитать{i}")
                },
                change: ExportChangeKind::SignatureChanged,
                compatibility: Compatibility::Incompatible,
                base_line: Some(1),
                head_line: Some(1),
                public: true,
                ..Default::default()
            })
            .collect(),
        methods_changed: vec![MethodChange {
            module: a.key.clone(),
            base_module: a.key.clone(),
            method: "Рассчитать".into(),
            base_method: "Рассчитать".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let findings = run(
        &head,
        &graph,
        Some((&base, &graph)),
        Some(&diff),
        &one_rule("api-break"),
    );
    assert_eq!(findings.len(), 1);
    assert!(
        findings[0]
            .message
            .contains("before: `Procedure(Параметр) Export`, after: `Function(Параметр) Export`")
    );
    assert!(
        findings[0]
            .message
            .contains("Customer extensions in other repositories")
    );
    assert!(findings[0].message.contains("and 4 more"));
    for level in [RuleLevel::Off, RuleLevel::Info, RuleLevel::Warn, RuleLevel::Block] {
        let mut settings = one_rule("api-break");
        settings.rules.insert("api-break".into(), level.clone());
        let f = run(&head, &graph, Some((&base, &graph)), Some(&diff), &settings);
        assert_eq!(f.len(), usize::from(level != RuleLevel::Off));
        assert_eq!(
            decide(&f, RunMode::Block).code,
            match level {
                RuleLevel::Off | RuleLevel::Info => 0,
                RuleLevel::Warn => 74,
                RuleLevel::Block => 1,
            }
        );
    }
    let mut settings = Settings::default();
    settings.rules.insert("api-break".into(), RuleLevel::Off);
    assert_eq!(
        run(&head, &graph, Some((&base, &graph)), Some(&diff), &settings),
        vec![]
    );
}
#[test]
fn compatibility_checks_require_complete_diff_and_enabled_clean_rules() {
    let mut head = snapshot(vec![]);
    let graph = GraphMetrics::default();
    let mut settings = Settings::default();
    let diff = DiffResult::default();
    let ids = |head: &Snapshot,
               base: Option<(&Snapshot, &GraphMetrics)>,
               diff: Option<&DiffResult>,
               settings: &Settings| {
        evaluate(&RuleInput {
            history: None,
            history_changed_modules: None,
            head,
            head_metrics: &graph,
            base,
            diff,
            settings,
        })
        .checks
        .into_iter()
        .filter(|c| ["api-break", "hook-replace"].contains(&c.id.as_str()))
        .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(&head, Some((&head, &graph)), Some(&diff), &settings),
        vec![
            Check {
                id: "api-break".into(),
                text: "No breaking public interface changes.".into()
            },
            Check {
                id: "hook-replace".into(),
                text: "No new interceptors fully replace a standard method.".into()
            }
        ]
    );
    assert_eq!(ids(&head, None, None, &settings), vec![]);
    settings.rules.insert("api-break".into(), RuleLevel::Off);
    assert_eq!(
        ids(&head, Some((&head, &graph)), Some(&diff), &settings)
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        vec!["hook-replace"]
    );
    head.unparsed.push(UnparsedFile {
        file: "ошибка.bsl".into(),
        line: None,
        reason: "error".into(),
    });
    assert_eq!(ids(&head, Some((&head, &graph)), Some(&diff), &settings), vec![]);
}
#[test]
fn new_rule_levels_load_independently_and_report_deviations() {
    for (rule, default) in [
        ("api-break", RuleLevel::Warn),
        ("hook-replace", RuleLevel::Warn),
        ("hook-modifying", RuleLevel::Info),
    ] {
        assert_eq!(Settings::default().rules[rule], default);
        let loaded = parsed(&format!("[rules]\n{rule} = \"block\"\n"));
        assert_eq!(loaded.settings.rules[rule], RuleLevel::Block);
        assert_eq!(loaded.deviations[0].key, format!("rules.{rule}"));
    }
}

#[test]
fn hook_levels_are_independent_and_analyze_does_not_report_new_rules() {
    for (rule, kind, proceeds) in [
        ("hook-replace", HookKind::Around, false),
        ("hook-modifying", HookKind::ChangeAndValidate, false),
    ] {
        for (level, expected, code) in [
            (RuleLevel::Off, None, 0),
            (RuleLevel::Info, Some(Level::Info), 0),
            (RuleLevel::Warn, Some(Level::Warn), 74),
            (RuleLevel::Block, Some(Level::Block), 1),
        ] {
            let mut settings = Settings::default();
            settings.rules.insert(rule.into(), level);
            if rule == "hook-replace" {
                settings.rules.insert("hook-modifying".into(), RuleLevel::Off);
            }
            let found = hook_findings(None, hook(kind.clone(), proceeds, "типовой"), &settings);
            assert_eq!(
                found.iter().map(|f| f.level.clone()).collect::<Vec<_>>(),
                expected.into_iter().collect::<Vec<_>>()
            );
            assert_eq!(decide(&found, RunMode::Block).code, code);
        }
    }
    let head = snapshot(vec![module("Перехват")]);
    let graph = GraphMetrics::default();
    let diff = DiffResult {
        exports_changed: vec![ExportChange {
            module: head.modules[0].key.clone(),
            method: "Интерфейс".into(),
            change: ExportChangeKind::Removed,
            compatibility: Compatibility::Incompatible,
            public: true,
            ..Default::default()
        }],
        hooks_changed: vec![HookChange {
            module: head.modules[0].key.clone(),
            method: "Подмена".into(),
            line: 7,
            base: None,
            head: hook(HookKind::Around, false, "типовой"),
        }],
        ..Default::default()
    };
    assert_eq!(
        run(&head, &graph, None, Some(&diff), &Settings::default()),
        vec![]
    );
}

#[test]
fn public_method_without_callers_keeps_external_warning_beyond_five_names() {
    let mut module = module("Интерфейс");
    module.methods = (0..6)
        .map(|i| Method {
            visibility: Visibility::Public,
            ..method(&format!("Метод{i}"))
        })
        .collect();
    let base = snapshot(vec![module.clone()]);
    for method in &mut module.methods {
        method.params.push("Обязательный".into());
        method.parameters.push(Param {
            name: "Обязательный".into(),
            ..Default::default()
        });
    }
    let head = snapshot(vec![module.clone()]);
    let graph = GraphMetrics::default();
    let diff = DiffResult {
        exports_changed: (0..6)
            .map(|i| ExportChange {
                module: module.key.clone(),
                method: format!("Метод{i}"),
                change: ExportChangeKind::SignatureChanged,
                compatibility: Compatibility::Incompatible,
                public: true,
                callers_head: if i < 5 { vec![site(8)] } else { vec![] },
                ..Default::default()
            })
            .collect(),
        methods_changed: (0..6)
            .map(|i| MethodChange {
                module: module.key.clone(),
                base_module: module.key.clone(),
                method: format!("Метод{i}"),
                base_method: format!("Метод{i}"),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let findings = run(
        &head,
        &graph,
        Some((&base, &graph)),
        Some(&diff),
        &one_rule("api-break"),
    );
    assert_eq!(findings.len(), 1);
    assert!(
        findings[0]
            .message
            .contains("Customer extensions in other repositories may call them.")
    );
    assert!(findings[0].message.contains("and 3 more"));
    assert!(!findings[0].message.contains("Интерфейс.Метод5"));
}

#[test]
fn disabled_replacement_keeps_enabled_modifying_blocking() {
    let mut settings = Settings::default();
    settings.rules.insert("hook-replace".into(), RuleLevel::Off);
    settings.rules.insert("hook-modifying".into(), RuleLevel::Block);
    let found = hook_findings(None, hook(HookKind::Around, false, "типовой"), &settings);
    assert_eq!(
        found
            .iter()
            .map(|f| (f.rule.as_str(), &f.level))
            .collect::<Vec<_>>(),
        vec![("hook-modifying", &Level::Block)]
    );
    assert_eq!(decide(&found, RunMode::Block).code, 1);
}

fn api_break_text(change: &ExportChangeKind, methods: &[(&str, bool, bool)]) -> String {
    let target = module("Интерфейс");
    let head = snapshot(vec![target.clone()]);
    let graph = GraphMetrics::default();
    let diff = DiffResult {
        exports_changed: methods
            .iter()
            .map(|(name, public, callers)| ExportChange {
                module: target.key.clone(),
                method: (*name).into(),
                change: change.clone(),
                compatibility: Compatibility::Incompatible,
                public: *public,
                callers_head: if *callers { vec![site(8)] } else { vec![] },
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let found = run(
        &head,
        &graph,
        Some((&head, &graph)),
        Some(&diff),
        &one_rule("api-break"),
    );
    assert_eq!(found.len(), 1);
    found[0].message.clone()
}

/// Choose a singular or plural pronoun by method count. Omit the phrase unless a public method has no
/// callers.
#[test]
fn clients_note_pronoun_agrees_with_the_number_of_methods() {
    assert_eq!(
        api_break_text(
            &ExportChangeKind::SignatureChanged,
            &[("Рассчитать", true, false)]
        ),
        "Breaking public interface change in `Интерфейс`: incompatible signature for 1 method: `Рассчитать`; call sites in base: 0. Customer extensions in other repositories may call it."
    );
    assert_eq!(
        api_break_text(
            &ExportChangeKind::SignatureChanged,
            &[("Первый", true, false), ("Второй", true, false)]
        ),
        "Breaking public interface change in `Интерфейс`: incompatible signature for 2 methods: `Второй`, `Первый`; call sites in base: 0. Customer extensions in other repositories may call them."
    );
    // One method with callers and one without still require a plural pronoun.
    assert!(
        api_break_text(
            &ExportChangeKind::SignatureChanged,
            &[("Первый", true, false), ("Второй", false, true)]
        )
        .ends_with(" Customer extensions in other repositories may call them.")
    );
    // A non-public method with a caller needs no client extension warning.
    assert_eq!(
        api_break_text(
            &ExportChangeKind::SignatureChanged,
            &[("Рассчитать", false, true)]
        ),
        "Breaking public interface change in `Интерфейс`: incompatible signature for 1 method: `Рассчитать`; call sites in base: 0, in head: 1, in tests: 0."
    );
}

/// For one moved method the pronoun refers to the old fully qualified names.
#[test]
fn clients_note_with_one_method_depends_on_the_form_of_the_text() {
    assert_eq!(
        api_break_text(&ExportChangeKind::Removed, &[("Рассчитать", true, false)]),
        "Breaking public interface change in `Интерфейс`: removed 1 method: `Рассчитать`; call sites in base: 0. Customer extensions in other repositories may call it."
    );
    assert_eq!(
        api_break_text(&ExportChangeKind::Moved, &[("Рассчитать", true, false)]),
        "Breaking public interface change in `Интерфейс`: moved 1 method, old qualified names are no longer available: `Рассчитать`; call sites in base: 0. Customer extensions in other repositories may call them."
    );
}
