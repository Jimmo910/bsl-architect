#![forbid(unsafe_code)]
use bsla_core::*;
use std::collections::BTreeMap;

fn module(project: &str, name: &str) -> Module {
    Module {
        key: ModuleKey::new(project, &format!("CommonModule.{name}"), None),
        project: project.into(),
        name: name.into(),
        owner: format!("CommonModule.{name}"),
        path: format!("{project}/{name}.bsl"),
        kind: ModuleKind::CommonModule,
        ..Default::default()
    }
}
fn declaration(line: u32, export: bool, kind: MethodKind) -> Method {
    Method {
        name: "Рассчитать".into(),
        name_line: line,
        line_start: line,
        line_end: line + 2,
        export,
        signature_hash: format!("{kind:?}:{export}"),
        body_hash: "body".into(),
        kind,
        visibility: Visibility::Private,
        ..Default::default()
    }
}
fn evaluate(base: &Snapshot, head: &Snapshot) -> (DiffResult, bsla_rules::Evaluation, GraphMetrics) {
    let mut settings = Settings::default();
    settings.rules.retain(|key, _| {
        matches!(
            &**key,
            "api-visibility"
                | "overridable-call"
                | "overridable-shape"
                | "external-internal-api"
                | "export-outside-api"
        )
    });
    let bm = bsla_graph::metrics(base, &settings, &BTreeMap::new());
    let hm = bsla_graph::metrics(head, &settings, &BTreeMap::new());
    let diff = bsla_diff::diff(base, &bm, head, &hm, &[]);
    let evaluation = bsla_rules::evaluate(&bsla_rules::RuleInput {
        history: None,
        history_changed_modules: None,
        head,
        head_metrics: &hm,
        base: Some((base, &bm)),
        diff: Some(&diff),
        settings: &settings,
    });
    (diff, evaluation, hm)
}

#[test]
fn conditional_declarations_keep_exact_added_and_changed_lines_through_rules() {
    let declarations = |text| {
        let lexed = bsla_bsl::lex(text);
        let syntax = bsla_bsl::parse_module(text, &lexed);
        assert_eq!(
            syntax.errors.iter().map(|e| &e.message).collect::<Vec<_>>(),
            Vec::<&String>::new()
        );
        syntax.methods.into_iter().map(|m| m.method).collect::<Vec<_>>()
    };
    let mut m = module("Рабочий", "РасчётыПереопределяемый");
    m.methods = declarations(
        "#Область СлужебныеПроцедурыИФункции\n#Если Сервер Тогда\nФункция Рассчитать() Экспорт\nВозврат 1;\nКонецФункции\n#КонецЕсли\n#КонецОбласти\n",
    );
    let mut base = Snapshot {
        modules: vec![m],
        ..Default::default()
    };
    let mut head = base.clone();
    head.modules[0].methods = declarations(
        "#Область СлужебныеПроцедурыИФункции\n#Если Сервер Тогда\nФункция Рассчитать() Экспорт\nВозврат 1;\nКонецФункции\n#Иначе\n\n\n\nФункция Рассчитать() Экспорт\nВозврат 2;\nКонецФункции\n#КонецЕсли\n#КонецОбласти\n",
    );
    let (diff, result, _) = evaluate(&base, &head);
    assert_eq!(
        diff.methods_added.iter().map(|m| m.line).collect::<Vec<_>>(),
        vec![10]
    );
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| (
                f.rule.as_str(),
                f.sites.iter().map(|s| s.line).collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>(),
        vec![("overridable-shape", vec![10]), ("export-outside-api", vec![10])]
    );

    base = head;
    base.modules[0].methods[0] = declaration(3, false, MethodKind::Procedure);
    base.modules[0].methods[1] = declaration(10, true, MethodKind::Procedure);
    head = base.clone();
    // Shifting lines preserves the positional match for the second declaration.
    head.modules[0].methods[1] = declaration(14, false, MethodKind::Procedure);
    let (diff, result, _) = evaluate(&base, &head);
    assert_eq!(
        diff.methods_changed
            .iter()
            .map(|c| (c.base_line, c.line))
            .collect::<Vec<_>>(),
        vec![(10, 14)]
    );
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.sites[0].line))
            .collect::<Vec<_>>(),
        vec![("overridable-shape", 14)]
    );
    std::mem::swap(&mut base, &mut head);
    base.modules[0].methods[0] = declaration(3, true, MethodKind::Procedure);
    head.modules[0].methods[0] = declaration(3, true, MethodKind::Procedure);
    let (_, result, _) = evaluate(&base, &head);
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.sites[0].line))
            .collect::<Vec<_>>(),
        vec![("export-outside-api", 10)]
    );
}

fn external_edge(from: &Module, line: u32) -> Edge {
    Edge {
        from_module: Some(from.key.clone()),
        file: from.path.clone(),
        line,
        method_line: line,
        to: Target::External {
            module: "ХСлужебный".into(),
            method: "Получить".into(),
        },
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Own,
        from_method: None,
        from_object: None,
        col: 0,
        method_col: 0,
        method_end_col: 1,
    }
}

#[test]
fn external_target_has_no_extension_owner_and_comment_lists_places_once_with_cap() {
    let a = module("Продажи", "Клиент");
    let b = module("Склад", "Клиент");
    let mut head = Snapshot {
        modules: vec![a.clone(), b.clone()],
        projects: vec![
            Project {
                name: "Продажи".into(),
                role: ProjectRole::Production,
                configuration_name: "Продажи".into(),
                uuid: "Продажи".into(),
                is_extension: true,
                name_prefix: None,
            },
            Project {
                name: "Склад".into(),
                role: ProjectRole::Production,
                configuration_name: "Склад".into(),
                uuid: "Склад".into(),
                is_extension: true,
                name_prefix: None,
            },
        ],
        ..Default::default()
    };
    head.edges = (1..=10)
        .map(|line| external_edge(&a, line))
        .chain([external_edge(&b, 20)])
        .collect();
    let base = Snapshot::default();
    let (diff, result, hm) = evaluate(&base, &head);
    assert_eq!(result.findings.len(), 1);
    assert_eq!(
        result.findings[0].message,
        "A configuration update can change the interface of internal module `ХСлужебный` without warning. New calls to this base configuration module:"
    );
    assert_eq!(result.findings[0].sites.len(), 11);
    let report = Report {
        mode: ReportMode::Diff,
        head,
        base: Some(base),
        diff: Some(diff),
        head_metrics: hm,
        findings: result.findings,
        ..Default::default()
    };
    let text = bsla_report::render_comment(
        &report,
        &bsla_report::CommentOptions {
            max_chars: 60_000,
            artifacts_url: None,
        },
    );
    assert_eq!(text.matches("`Продажи: Клиент`, line 1;").count(), 1);
    assert!(text.contains("and 1 more - see the full architecture map"));
    assert!(!text.contains("line 20"));
    let mut small = report.clone();
    small.findings[0].sites = vec![
        SiteRef {
            file: a.path.clone(),
            line: 1,
        },
        SiteRef {
            file: b.path.clone(),
            line: 20,
        },
    ];
    let text = bsla_report::render_comment(
        &small,
        &bsla_report::CommentOptions {
            max_chars: 60_000,
            artifacts_url: None,
        },
    );
    assert!(text.contains("`Продажи: Клиент`, line 1"));
    assert!(text.contains("`Склад: Клиент`, line 20"));
    assert_eq!(text.matches("module `ХСлужебный`").count(), 1);
    let (_, result, _) = evaluate(
        &Snapshot::default(),
        &Snapshot {
            edges: vec![external_edge(&b, 20)],
            modules: vec![a, b],
            ..Default::default()
        },
    );
    assert_eq!(result.findings.len(), 1);
    assert!(!result.findings[0].message.contains("Склад:"));
}

#[test]
fn new_external_test_and_overridable_test_calls_are_not_green() {
    let mut caller = module("yaxunit", "ПроверкиПечати");
    caller.role = ProjectRole::Test;
    let mut target = module("Рабочий", "ОбменПереопределяемый");
    target.methods = vec![declaration(2, true, MethodKind::Procedure)];
    let mut internal = external_edge(&caller, 7);
    internal.to = Target::Internal {
        module: target.key.clone(),
        method: "Рассчитать".into(),
    };
    let head = Snapshot {
        modules: vec![caller.clone(), target],
        edges: vec![external_edge(&caller, 6), internal],
        ..Default::default()
    };
    let mut base = head.clone();
    base.edges.clear();
    let (_, result, hm) = evaluate(&base, &head);
    assert!(hm.boundaries.overridable_calls[0].test);
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.sites[0].line))
            .collect::<Vec<_>>(),
        vec![("external-internal-api", 6), ("overridable-call", 7)]
    );
    assert!(!result.checks.iter().any(|c| c.id == "external-internal-api"));
    let report = Report {
        mode: ReportMode::Diff,
        head,
        findings: result.findings,
        ..Default::default()
    };
    let text = bsla_report::render_comment(
        &report,
        &bsla_report::CommentOptions {
            max_chars: 60_000,
            artifacts_url: None,
        },
    );
    assert_eq!(text.matches("tests `ПроверкиПечати`").count(), 2);
}

#[test]
fn private_call_comment_lists_eleven_places_only_once_and_preserves_json() {
    let caller = module("Рабочий", "Клиент");
    let mut target = module("Рабочий", "Интерфейс");
    target.methods = vec![declaration(2, true, MethodKind::Procedure)];
    let mut head = Snapshot {
        modules: vec![caller.clone(), target.clone()],
        ..Default::default()
    };
    head.edges = (1..=11)
        .map(|line| {
            let mut edge = external_edge(&caller, line);
            edge.to = Target::Internal {
                module: target.key.clone(),
                method: "Рассчитать".into(),
            };
            edge
        })
        .collect();
    let mut base = head.clone();
    base.edges.clear();
    let (_, result, _) = evaluate(&base, &head);
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].sites.len(), 11);
    let report = Report {
        mode: ReportMode::Diff,
        head,
        findings: result.findings,
        ..Default::default()
    };
    let text = bsla_report::render_comment(
        &report,
        &bsla_report::CommentOptions {
            max_chars: 60_000,
            artifacts_url: None,
        },
    );
    assert_eq!(text.matches("`Клиент`, line 1;").count(), 1);
    assert!(text.contains("and 1 more - see the full architecture map"));
    assert!(!text.contains("line 11"));
    assert_eq!(report.findings[0].sites.len(), 11);
}
