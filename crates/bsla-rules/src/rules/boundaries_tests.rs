use super::*;

fn key(name: &str) -> ModuleKey {
    ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None)
}
fn call(line: u32) -> BoundaryCall {
    BoundaryCall {
        from: key("Печать"),
        to: key("Обмен"),
        method: "Получить".into(),
        file: "Печать.bsl".into(),
        line,
        ..Default::default()
    }
}
fn edge(c: &BoundaryCall) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Own,
        from_module: Some(c.from.clone()),
        from_method: Some("Выполнить".into()),
        from_object: None,
        to: Target::Internal {
            module: c.to.clone(),
            method: c.method.clone(),
        },
        file: c.file.clone(),
        line: c.line,
        col: 0,
        method_line: c.line,
        method_col: 5,
        method_end_col: 13,
    }
}
fn entry() -> BoundaryMethod {
    BoundaryMethod {
        module: key("Обмен"),
        method: "Получить".into(),
        file: "Обмен.bsl".into(),
        line: 2,
    }
}
fn snapshot() -> Snapshot {
    Snapshot {
        modules: vec![Module {
            key: key("Обмен"),
            name: "Обмен".into(),
            project: "Рабочий".into(),
            kind: ModuleKind::CommonModule,
            owner: "CommonModule.Обмен".into(),
            methods: vec![Method {
                name: "Получить".into(),
                export: true,
                name_line: 2,
                regions: vec!["СлужебныеПроцедурыИФункции".into()],
                visibility: Visibility::Private,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
}
fn run(
    head: &Snapshot,
    base: &Snapshot,
    report: BoundaryReport,
    diff: Option<&DiffResult>,
    rule: &str,
) -> crate::Evaluation {
    let mut settings = Settings::default();
    settings.rules.retain(|k, _| k == rule);
    let head_metrics = GraphMetrics {
        boundaries: report,
        ..Default::default()
    };
    let base_metrics = GraphMetrics::default();
    {
        let mut r = crate::evaluate(&RuleInput {
            history: None,
            history_changed_modules: None,
            head,
            head_metrics: &head_metrics,
            base: Some((base, &base_metrics)),
            diff,
            settings: &settings,
        });
        r.checks.retain(|c| c.id != "modules");
        r
    }
}

#[test]
fn api_visibility_only_new_non_exempt_production_calls_group_by_target_method() {
    let head = snapshot();
    let base = Snapshot::default();
    let mut calls = vec![call(3), call(4), call(5), call(6), call(7)];
    calls[2].test = true;
    calls[3].exempt = Some("family".into());
    calls[4].exempt = Some("component".into());
    let b = BoundaryReport {
        private_calls: calls.clone(),
        ..Default::default()
    };
    let diff = DiffResult {
        sites_added: calls.iter().filter(|c| c.line != 4).map(edge).collect(),
        ..Default::default()
    };
    let r = run(&head, &base, b.clone(), Some(&diff), "api-visibility");
    assert_eq!(r.findings.len(), 1);
    let f = &r.findings[0];
    assert_eq!(f.rule, "api-visibility");
    assert_eq!(f.level, Level::Warn);
    assert_eq!(
        f.sites,
        vec![SiteRef {
            file: "Печать.bsl".into(),
            line: 3
        }]
    );
    assert_eq!(
        f.message,
        "Internal method `Обмен.Получить` is in region `СлужебныеПроцедурыИФункции`. New calls from other modules:"
    );
    assert_eq!(
        f.advice.as_deref(),
        Some("move the method to the public interface or remove these calls.")
    );
    assert_eq!(r.checks, vec![]);
    let mut conditional = head.clone();
    let mut public = conditional.modules[0].methods[0].clone();
    public.visibility = Visibility::Public;
    public.regions = vec!["ПрограммныйИнтерфейс".into()];
    public.name_line = 1;
    conditional.modules[0].methods.insert(0, public);
    assert_eq!(
        run(&conditional, &base, b.clone(), Some(&diff), "api-visibility").findings[0].message,
        "Internal method `Обмен.Получить` is in region `СлужебныеПроцедурыИФункции`. New calls from other modules:"
    );
    let diff = DiffResult {
        sites_added: vec![edge(&call(3)), edge(&call(4))],
        ..Default::default()
    };
    assert_eq!(
        run(&head, &base, b.clone(), Some(&diff), "api-visibility").findings[0]
            .sites
            .len(),
        2
    );
    assert_eq!(
        run(&head, &base, b.clone(), None, "api-visibility"),
        crate::Evaluation::default()
    );
    let r = run(&head, &base, b, Some(&DiffResult::default()), "api-visibility");
    assert_eq!(r.findings, vec![]);
    assert_eq!(
        r.checks,
        vec![Check {
            id: "api-visibility".into(),
            text: "No new calls to internal methods of other modules.".into()
        }]
    );
}

#[test]
fn overridable_call_requires_new_incoming_site() {
    let b = BoundaryReport {
        overridable_calls: vec![call(3), call(4)],
        ..Default::default()
    };
    let diff = DiffResult {
        sites_added: vec![edge(&call(3))],
        ..Default::default()
    };
    let r = run(
        &snapshot(),
        &Snapshot::default(),
        b.clone(),
        Some(&diff),
        "overridable-call",
    );
    assert_eq!(
        r.findings
            .iter()
            .map(|f| (f.rule.as_str(), f.module.clone(), f.sites.clone()))
            .collect::<Vec<_>>(),
        vec![(
            "overridable-call",
            Some(key("Обмен")),
            vec![SiteRef {
                file: "Печать.bsl".into(),
                line: 3
            }]
        )]
    );
    // For overridable modules, library membership determines whether a call is external.
    assert_eq!(r.findings[0].title, "another library calls an overridable module");
    assert_eq!(
        r.findings[0].message,
        "Only its own library should call an overridable module. New calls to `Обмен.Получить` from other libraries:"
    );
    assert_eq!(
        run(
            &snapshot(),
            &Snapshot::default(),
            b,
            Some(&DiffResult::default()),
            "overridable-call"
        )
        .findings,
        vec![]
    );
}

#[test]
fn overridable_dependency_requires_new_outgoing_module_edge() {
    let b = BoundaryReport {
        overridable_dependencies: vec![call(3), call(4)],
        ..Default::default()
    };
    let diff = DiffResult {
        sites_added: vec![edge(&call(3)), edge(&call(4))],
        edges_added: vec![ModuleEdgeDelta {
            from: key("Печать"),
            to: key("Обмен"),
            sites: 2,
        }],
        ..Default::default()
    };
    let r = run(
        &snapshot(),
        &Snapshot::default(),
        b.clone(),
        Some(&diff),
        "overridable-dependency",
    );
    assert_eq!(r.findings.len(), 1);
    assert_eq!(r.findings[0].module, Some(key("Печать")));
    assert_eq!(
        r.findings[0].sites,
        vec![
            SiteRef {
                file: "Печать.bsl".into(),
                line: 3
            },
            SiteRef {
                file: "Печать.bsl".into(),
                line: 4
            }
        ]
    );
    let diff = DiffResult {
        sites_added: vec![edge(&call(3))],
        ..Default::default()
    };
    assert_eq!(
        run(
            &snapshot(),
            &Snapshot::default(),
            b,
            Some(&diff),
            "overridable-dependency"
        )
        .findings,
        vec![]
    );
}

#[test]
fn two_overridables_select_one_rule_by_dependency_novelty() {
    let module = |name: &str, method: &str| Module {
        key: key(name),
        project: "Рабочий".into(),
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        kind: ModuleKind::CommonModule,
        path: format!("{name}.bsl"),
        methods: vec![Method {
            name: method.into(),
            export: true,
            line_start: 1,
            line_end: 10,
            name_line: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    let caller = module("ПечораПереопределяемый", "Выполнить");
    let target = module("ОбменПереопределяемый", "Получить");
    let c = BoundaryCall {
        from: caller.key.clone(),
        to: target.key.clone(),
        file: caller.path.clone(),
        ..call(3)
    };
    let mut settings = Settings::default();
    settings
        .rules
        .retain(|rule, _| matches!(rule.as_str(), "overridable-call" | "overridable-dependency"));
    for (existing_dependency, call_enabled, dependency_enabled, expected) in [
        (false, true, true, Some("overridable-dependency")),
        (false, true, false, Some("overridable-call")),
        (false, false, true, Some("overridable-dependency")),
        (false, false, false, None),
        (true, true, true, Some("overridable-call")),
        (true, true, false, Some("overridable-call")),
        (true, false, true, None),
        (true, false, false, None),
    ] {
        for (rule, enabled) in [
            ("overridable-call", call_enabled),
            ("overridable-dependency", dependency_enabled),
        ] {
            settings.rules.insert(
                rule.into(),
                if enabled { RuleLevel::Warn } else { RuleLevel::Off },
            );
        }
        let mut head = Snapshot {
            modules: vec![caller.clone(), target.clone()],
            edges: vec![edge(&c)],
            ..Default::default()
        };
        let mut base = Snapshot {
            modules: head.modules.clone(),
            ..Default::default()
        };
        let mut calls = vec![c.clone()];
        let mut diff = DiffResult {
            sites_added: vec![edge(&c)],
            ..Default::default()
        };
        if existing_dependency {
            let old = BoundaryCall { line: 7, ..c.clone() };
            base.edges.push(edge(&old));
            head.edges.push(edge(&old));
            calls.push(old);
        } else {
            diff.edges_added.push(ModuleEdgeDelta {
                from: c.from.clone(),
                to: c.to.clone(),
                sites: 1,
            });
        }
        let graph = GraphMetrics {
            boundaries: BoundaryReport {
                overridable_modules: vec![caller.key.clone(), target.key.clone()],
                overridable_calls: calls.clone(),
                overridable_dependencies: calls,
                ..Default::default()
            },
            ..Default::default()
        };
        let base_metrics = GraphMetrics::default();
        let result = crate::evaluate(&RuleInput {
            history: None,
            history_changed_modules: None,
            head: &head,
            head_metrics: &graph,
            base: Some((&base, &base_metrics)),
            diff: Some(&diff),
            settings: &settings,
        });
        let expected = expected
            .into_iter()
            .map(|rule| {
                let module = if rule == "overridable-call" {
                    target.key.clone()
                } else {
                    caller.key.clone()
                };
                (
                    rule,
                    Some(module),
                    vec![SiteRef {
                        file: c.file.clone(),
                        line: 3,
                    }],
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            result
                .findings
                .iter()
                .map(|f| (&*f.rule, f.module.clone(), f.sites.clone()))
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn overridable_shape_uses_added_and_changed_methods_only() {
    let mut head = snapshot();
    head.modules[0].methods[0].kind = MethodKind::Function;
    let b = BoundaryReport {
        overridable_shape: vec![entry()],
        ..Default::default()
    };
    let added = DiffResult {
        methods_added: vec![MethodRef {
            module: key("Обмен"),
            method: "Получить".into(),
            line: 2,
        }],
        ..Default::default()
    };
    let r = run(&head, &snapshot(), b.clone(), Some(&added), "overridable-shape");
    assert_eq!(r.findings.len(), 1);
    assert_eq!(
        r.findings[0].message,
        "The overridable module has a new exported function `Обмен.Получить` (line 2). Only exported procedures are allowed here."
    );
    assert_eq!(
        r.findings[0].sites,
        vec![SiteRef {
            file: "Обмен.bsl".into(),
            line: 2
        }]
    );
    let changed = DiffResult {
        methods_changed: vec![MethodChange {
            module: key("Обмен"),
            method: "Получить".into(),
            base_module: key("Обмен"),
            base_method: "Получить".into(),
            line: 2,
            base_line: 2,
        }],
        ..Default::default()
    };
    assert_eq!(
        run(&head, &snapshot(), b.clone(), Some(&changed), "overridable-shape")
            .findings
            .len(),
        1
    );
    assert_eq!(
        run(&head, &head, b.clone(), Some(&changed), "overridable-shape").findings,
        vec![]
    );
    head.modules[0].methods[0].kind = MethodKind::Procedure;
    head.modules[0].methods[0].export = false;
    let r = run(&head, &snapshot(), b.clone(), Some(&changed), "overridable-shape");
    assert_eq!(
        r.findings[0].message,
        "The overridable module has a new non-exported method `Обмен.Получить` (line 2). Only exported procedures are allowed here."
    );
    assert_eq!(
        run(&head, &snapshot(), b.clone(), Some(&changed), "overridable-shape")
            .findings
            .len(),
        1
    );
    assert_eq!(
        run(
            &head,
            &snapshot(),
            b,
            Some(&DiffResult::default()),
            "overridable-shape"
        )
        .findings,
        vec![]
    );
}

/// One module with a single method on line 2, optionally exported.
fn shaped_snapshot(module: &str, method: &str, kind: MethodKind, export: bool) -> Snapshot {
    let mut s = snapshot();
    s.modules[0].key = key(module);
    s.modules[0].name = module.into();
    s.modules[0].owner = format!("CommonModule.{module}");
    s.modules[0].methods[0].name = method.into();
    s.modules[0].methods[0].kind = kind;
    s.modules[0].methods[0].export = export;
    s
}

/// Like run, with the base boundary report identifying overridable modules.
fn run_shape(
    head: &Snapshot,
    base: &Snapshot,
    base_overridable: &[ModuleKey],
    diff: &DiffResult,
) -> crate::Evaluation {
    let mut settings = Settings::default();
    settings.rules.retain(|k, _| k == "overridable-shape");
    let head_metrics = GraphMetrics {
        boundaries: BoundaryReport {
            overridable_modules: vec![key("Обмен")],
            overridable_shape: vec![entry()],
            ..Default::default()
        },
        ..Default::default()
    };
    let base_metrics = GraphMetrics {
        boundaries: BoundaryReport {
            overridable_modules: base_overridable.to_vec(),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut r = crate::evaluate(&RuleInput {
        history: None,
        history_changed_modules: None,
        head,
        head_metrics: &head_metrics,
        base: Some((base, &base_metrics)),
        diff: Some(diff),
        settings: &settings,
    });
    r.checks.retain(|c| c.id != "modules");
    r
}

fn change(base_module: &str, base_method: &str) -> MethodChange {
    MethodChange {
        module: key("Обмен"),
        method: "Получить".into(),
        base_module: key(base_module),
        base_method: base_method.into(),
        line: 2,
        base_line: 2,
    }
}

#[test]
fn overridable_shape_old_debt_needs_a_check_only_for_moves() {
    let head = shaped_snapshot("Обмен", "Получить", MethodKind::Function, true);
    // The exported function already violated the required form in base.
    let base_function = shaped_snapshot("Обмен", "Получить", MethodKind::Function, true);
    let exchange = [key("Обмен")];
    // An in-place pair with a changed body.
    let in_place = DiffResult {
        methods_changed: vec![change("Обмен", "Получить")],
        ..Default::default()
    };
    assert_eq!(
        run_shape(&head, &base_function, &exchange, &in_place).findings,
        vec![]
    );
    // A local rename with a changed body appears in both lists.
    let base_old_name = shaped_snapshot("Обмен", "Старое", MethodKind::Function, true);
    let renamed = DiffResult {
        methods_renamed: vec![change("Обмен", "Старое")],
        methods_changed: vec![change("Обмен", "Старое")],
        ..Default::default()
    };
    assert_eq!(
        run_shape(&head, &base_old_name, &exchange, &renamed).findings,
        vec![]
    );
    // A move from a base overridable module appears in both moves and changes.
    let from = key("ОбменПереопределяемый");
    let moved = DiffResult {
        methods_moved: vec![MovedMethod {
            method: "Получить".into(),
            from: from.clone(),
            to: key("Обмен"),
            to_method: "Получить".into(),
            base_line: 2,
            line: 2,
            ..Default::default()
        }],
        methods_changed: vec![change("ОбменПереопределяемый", "Получить")],
        ..Default::default()
    };
    let overridable_from = [from];
    let moved_function = shaped_snapshot("ОбменПереопределяемый", "Получить", MethodKind::Function, true);
    assert_eq!(
        run_shape(&head, &moved_function, &overridable_from, &moved).findings,
        vec![]
    );
    let moved_procedure = shaped_snapshot("ОбменПереопределяемый", "Получить", MethodKind::Procedure, true);
    let r = run_shape(&head, &moved_procedure, &overridable_from, &moved);
    assert_eq!(r.findings.len(), 1);
    assert_eq!(
        r.findings[0].message,
        "The overridable module has a new exported function `Обмен.Получить` (line 2). Only exported procedures are allowed here."
    );
}

#[test]
fn external_internal_api_new_calls_group_by_module_and_keep_allowed_out() {
    let e = ExternalBoundaryCall {
        from: key("Печать"),
        module: "ХСлужебный".into(),
        method: "Получить".into(),
        file: "Печать.bsl".into(),
        line: 3,
        ..Default::default()
    };
    let mut second = e.clone();
    second.method = "Записать".into();
    second.line = 4;
    let mut allowed = e.clone();
    allowed.line = 5;
    allowed.exempt = Some("boundaries.allowed: Х*".into());
    let mut test = e.clone();
    test.line = 6;
    test.test = true;
    let calls = vec![e, second, allowed, test];
    let diff = DiffResult {
        sites_added: calls
            .iter()
            .map(|c| {
                let mut e = edge(&call(c.line));
                e.to = Target::External {
                    module: c.module.clone(),
                    method: c.method.clone(),
                };
                e
            })
            .collect(),
        ..Default::default()
    };
    let b = BoundaryReport {
        external_internal: calls,
        ..Default::default()
    };
    let r = run(
        &snapshot(),
        &snapshot(),
        b.clone(),
        Some(&diff),
        "external-internal-api",
    );
    assert_eq!(r.findings.len(), 1);
    assert_eq!(
        r.findings[0].sites.iter().map(|s| s.line).collect::<Vec<_>>(),
        vec![3, 4, 6]
    );
    assert_eq!(
        r.findings[0].message,
        "A configuration update can change the interface of internal module `ХСлужебный` without warning. New calls to this base configuration module:"
    );
    let r = run(
        &snapshot(),
        &snapshot(),
        b,
        Some(&DiffResult::default()),
        "external-internal-api",
    );
    assert_eq!(r.findings, vec![]);
    assert_eq!(
        r.checks,
        vec![Check {
            id: "external-internal-api".into(),
            text: "No new calls to internal modules of the base configuration.".into()
        }]
    );
}

#[test]
fn export_outside_api_only_added_or_gained_export() {
    let head = snapshot();
    let mut base = head.clone();
    base.modules[0].methods[0].export = false;
    let b = BoundaryReport {
        exports_outside_api: vec![entry()],
        ..Default::default()
    };
    let changed = DiffResult {
        methods_changed: vec![MethodChange {
            module: key("Обмен"),
            method: "Получить".into(),
            base_module: key("Обмен"),
            base_method: "Получить".into(),
            line: 2,
            base_line: 2,
        }],
        ..Default::default()
    };
    let r = run(&head, &base, b.clone(), Some(&changed), "export-outside-api");
    assert_eq!(r.findings.len(), 1);
    assert_eq!(r.findings[0].level, Level::Info);
    assert_eq!(
        run(&head, &head, b.clone(), Some(&changed), "export-outside-api").findings,
        vec![]
    );
    let added = DiffResult {
        methods_added: vec![MethodRef {
            module: key("Обмен"),
            method: "Получить".into(),
            line: 2,
        }],
        ..Default::default()
    };
    assert_eq!(
        run(&head, &base, b.clone(), Some(&added), "export-outside-api")
            .findings
            .len(),
        1
    );
    assert_eq!(
        run(
            &head,
            &base,
            b,
            Some(&DiffResult::default()),
            "export-outside-api"
        )
        .findings,
        vec![]
    );
}

#[test]
fn checks_require_complete_diff_and_enabled_rules() {
    let head = snapshot();
    let graph = GraphMetrics::default();
    let diff = DiffResult::default();
    let mut settings = Settings::default();
    settings
        .rules
        .retain(|k, _| k == "api-visibility" || k == "external-internal-api");
    let evaluate = |h: &Snapshot, b: &Snapshot, settings: &Settings, diff: Option<&DiffResult>| {
        crate::evaluate(&RuleInput {
            history: None,
            history_changed_modules: None,
            head: h,
            head_metrics: &graph,
            base: Some((b, &graph)),
            diff,
            settings,
        })
    };
    assert_eq!(
        evaluate(&head, &head, &settings, Some(&diff))
            .checks
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        vec!["modules", "api-visibility", "external-internal-api"]
    );
    settings.rules.insert("api-visibility".into(), RuleLevel::Off);
    assert_eq!(evaluate(&head, &head, &settings, Some(&diff)).checks.len(), 2);
    assert_eq!(evaluate(&head, &head, &settings, None).checks, vec![]);
    let mut broken = head.clone();
    broken.unparsed.push(UnparsedFile {
        file: "Обмен.bsl".into(),
        line: None,
        reason: "error".into(),
    });
    assert_eq!(evaluate(&broken, &head, &settings, Some(&diff)).checks, vec![]);
    assert_eq!(evaluate(&head, &broken, &settings, Some(&diff)).checks, vec![]);
}

#[test]
fn analyze_produces_no_findings_or_checks_for_any_boundary_rule() {
    let head = snapshot();
    let graph = GraphMetrics {
        boundaries: BoundaryReport {
            private_calls: vec![call(3)],
            overridable_calls: vec![call(3)],
            overridable_dependencies: vec![call(3)],
            overridable_shape: vec![entry()],
            exports_outside_api: vec![entry()],
            ..Default::default()
        },
        ..Default::default()
    };
    let mut settings = Settings::default();
    settings.rules.retain(|k, _| {
        [
            "api-visibility",
            "overridable-call",
            "overridable-dependency",
            "overridable-shape",
            "external-internal-api",
            "export-outside-api",
        ]
        .contains(&k.as_str())
    });
    assert_eq!(
        crate::evaluate(&RuleInput {
            history: None,
            history_changed_modules: None,
            head: &head,
            head_metrics: &graph,
            base: None,
            diff: None,
            settings: &settings
        }),
        crate::Evaluation::default()
    );
}

#[test]
fn new_sites_preserve_diff_multiplicity_when_old_and_new_calls_share_a_line() {
    let head = snapshot();
    let base = Snapshot::default();
    for rule in ["api-visibility", "overridable-call", "external-internal-api"] {
        for count in 0..=2 {
            let c = call(3);
            let mut added = edge(&c);
            let mut b = BoundaryReport::default();
            match rule {
                "api-visibility" => b.private_calls = vec![c.clone(), c.clone()],
                "overridable-call" => b.overridable_calls = vec![c.clone(), c.clone()],
                _ => {
                    let external = ExternalBoundaryCall {
                        from: c.from.clone(),
                        module: "ХСлужебный".into(),
                        method: c.method.clone(),
                        file: c.file.clone(),
                        line: c.line,
                        ..Default::default()
                    };
                    added.to = Target::External {
                        module: external.module.clone(),
                        method: external.method.clone(),
                    };
                    b.external_internal = vec![external.clone(), external];
                }
            }
            let diff = DiffResult {
                sites_added: (0..count)
                    .map(|index| {
                        let mut e = added.clone();
                        e.col = index * 30;
                        e.method_col += index * 30;
                        e.method_end_col += index * 30;
                        e
                    })
                    .collect(),
                ..Default::default()
            };
            let r = run(&head, &base, b, Some(&diff), rule);
            let expected_sites = vec![
                SiteRef {
                    file: c.file,
                    line: c.line
                };
                count as usize
            ];
            assert_eq!(
                r.findings
                    .iter()
                    .flat_map(|f| f.sites.clone())
                    .collect::<Vec<_>>(),
                expected_sites,
                "{rule}, new sites {count}"
            );
            assert_eq!(r.findings.len(), usize::from(count > 0), "{rule}");
        }
    }
}
