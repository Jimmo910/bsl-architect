use super::*;

/// Inputs for findings on a common module or document.
struct TextCase {
    target: Module,
    head: Snapshot,
    base: Snapshot,
    graph: GraphMetrics,
    diff: DiffResult,
    history: HistoryInfo,
    changed: HistoryModules,
}

/// Use a common module or a document manager module with one method.
fn text_target(document: bool) -> Module {
    let mut target = module("Заказ");
    if document {
        target.key = ModuleKey::new("Рабочий", "Document.Заказ", Some("ManagerModule"));
        target.owner = "Document.Заказ".into();
        target.part = Some("ManagerModule".into());
        target.name = "Document.Заказ/ManagerModule".into();
        target.kind = ModuleKind::ManagerModule;
    }
    target.methods = vec![method("Заполнить")];
    target
}

/// Metrics trigger size, dependency and topic rules. Subsystems depend on each other and violate a
/// convention.
fn text_graph(target: &Module, other: &Module) -> GraphMetrics {
    let mut measured = metric(target);
    measured.ce = 7;
    measured.callees = vec![CalleeUsage {
        module: other.key.clone(),
        sites: 1,
    }];
    measured.lines = 1001;
    measured.topic_source = TopicSource::Settings;
    measured.topic_count = 2;
    measured.unused_exports = vec![UnusedExport {
        method: "Заполнить".into(),
        state: UnusedState::NoCalls,
    }];
    let mut graph = metrics(vec![measured]);
    graph.components.mutual.push((
        ComponentKey::new("Рабочий", "А"),
        ComponentKey::new("Рабочий", "Б"),
    ));
    graph.components.edges.push(ComponentEdge {
        from: ComponentKey::new("Рабочий", "А"),
        to: ComponentKey::new("Рабочий", "Б"),
        module_pairs: vec![(target.key.clone(), other.key.clone())],
        ..Default::default()
    });
    graph.components.contract_violations.push(ContractViolation {
        from_group: Some("Данные".into()),
        to_group: Some("Интерфейс".into()),
        sites: vec![SiteRef {
            file: site(9).file,
            line: 9,
        }],
        contract: "Запрет".into(),
        from: target.key.clone(),
        to: other.key.clone(),
        ..Default::default()
    });
    graph
}

/// Changes trigger cycle, removed call, export, interface and interceptor rules.
fn text_diff(target: &Module, other: &Module, document: bool) -> DiffResult {
    let mut diff = difference();
    diff.cycles_added = vec![cycle(target, other)];
    diff.sites_added.push(edge(target, other, 9));
    let mut call = removed_call("Заказ", "Заполнить", 3, RemovedKind::Method);
    call.module = if document {
        "Документы.Заказ"
    } else {
        "Заказ"
    }
    .into();
    diff.removed_calls = vec![call];
    diff.exports_changed = vec![ExportChange {
        module: target.key.clone(),
        method: "Заполнить".into(),
        change: ExportChangeKind::BodyChanged,
        callers_base: vec![site(3)],
        callers_head: vec![],

        compatibility: Compatibility::BodyOnly,
        ..Default::default()
    }];
    diff.exports_changed[0].callers_head = vec![site(3)];
    diff.exports_changed.push(ExportChange {
        module: target.key.clone(),
        method: "Изменённый".into(),
        change: ExportChangeKind::SignatureChanged,
        compatibility: Compatibility::Incompatible,
        public: true,
        ..Default::default()
    });
    diff.hooks_changed = [
        ("Подмена", HookKind::Around),
        ("Изменение", HookKind::ChangeAndValidate),
    ]
    .into_iter()
    .map(|(method, kind)| HookChange {
        module: target.key.clone(),
        method: method.into(),
        line: 10,
        base: None,
        head: HookState {
            kind,
            target: Some("типовой".into()),
            proceeds: false,
        },
    })
    .collect();
    diff.unresolved_added = vec![unresolved(target, UnresolvedKind::Eval, 9)];
    diff
}

/// History includes a hotspot, a pain zone and a pair of co-changed modules.
fn text_history(target: &Module, other: &Module, partner: &Module) -> HistoryInfo {
    HistoryInfo {
        modules: vec![
            ModuleHistory {
                module: target.key.clone(),
                commits: 40,
                tasks: 3,
                hotspot: true,
                pain: true,
                ..Default::default()
            },
            ModuleHistory {
                module: other.key.clone(),
                commits: 10,
                tasks: 2,
                pain: true,
                ..Default::default()
            },
        ],
        pairs: vec![ChangePair {
            a: target.key.clone(),
            b: partner.key.clone(),
            shared: 6,
            degree: 0.75,
            ..Default::default()
        }],
        ..Default::default()
    }
}

impl TextCase {
    /// Trigger all rule families together.
    fn new(document: bool) -> Self {
        let target = text_target(document);
        let other = module("Сосед");
        let mut head = snapshot(vec![target.clone(), other.clone()]);
        head.unparsed = vec![UnparsedFile {
            file: target.path.clone(),
            line: Some(7),
            reason: "error".into(),
        }];
        head.discrepancies = vec![Discrepancy {
            kind: DiscrepancyKind::OwnOnly,
            file: target.path.clone(),
            line: 8,
            col: 0,
            target_module: None,
            target_method: None,
            explained: None,
            detail: "difference".into(),
        }];
        let mut graph = text_graph(&target, &other);
        let mut diff = text_diff(&target, &other, document);
        add_boundary_rule_inputs(&target, &mut graph, &mut diff);
        add_signal_rule_inputs(&target, &mut head, &mut graph, &mut diff);
        let mut base_target = target.clone();
        base_target.methods.clear();
        let partner = module("Связанный");
        head.modules.push(partner.clone());
        let mut base = snapshot(vec![base_target, other.clone(), partner.clone()]);
        add_reference_rule_inputs(&target, &mut head, &mut base, &mut graph, &mut diff);
        let history = text_history(&target, &other, &partner);
        let changed = HistoryModules::from(BTreeSet::from([target.key.clone(), other.key]));
        Self {
            target,
            head,
            base,
            graph,
            diff,
            history,
            changed,
        }
    }

    /// Findings for a comparison against base.
    fn compared_findings(&self, settings: &Settings) -> Vec<Finding> {
        evaluate(&RuleInput {
            head: &self.head,
            head_metrics: &self.graph,
            base: Some((&self.base, &metrics(vec![]))),
            diff: Some(&self.diff),
            settings,
            history: Some(&self.history),
            history_changed_modules: Some(&self.changed),
        })
        .findings
    }

    /// Project mode uses only the head snapshot and project-specific wording.
    fn assert_project_findings(&self, settings: &Settings) {
        let mut project_head = self.head.clone();
        project_head.unresolved = self.diff.unresolved_added.clone();
        let mut project_graph = self.graph.clone();
        project_graph.cycles = self.diff.cycles_added.clone();
        for state in [UnusedState::NoCalls, UnusedState::TestsOnly] {
            project_graph.modules[0].unused_exports[0].state = state;
            let project = evaluate(&RuleInput {
                head: &project_head,
                head_metrics: &project_graph,
                base: None,
                diff: None,
                settings,
                history: None,
                history_changed_modules: None,
            });
            assert_eq!(
                project
                    .findings
                    .iter()
                    .map(|f| f.rule.as_str())
                    .collect::<BTreeSet<_>>(),
                BTreeSet::from([
                    "new-cycle",
                    "ce",
                    "module-size",
                    "unused-export",
                    "topics",
                    "unparsed-file",
                    "source-discrepancy"
                ])
            );
            let unused = project
                .findings
                .iter()
                .find(|f| f.rule == "unused-export")
                .unwrap();
            assert_eq!(unused.title, "exported method without production calls");
            for finding in &project.findings {
                comment_text_guard::assert_finding(finding, true);
            }
        }
    }

    /// Findings use display labels and omit internal metadata keys.
    fn assert_finding_text(&self, f: Finding, document: bool) {
        assert!(f.message.chars().count() <= 600, "{}: {}", f.rule, f.message);
        assert!(
            f.advice.as_deref().unwrap_or("").chars().count() <= 600,
            "{}",
            f.rule
        );
        assert!(!f.message.contains("change class"), "{}", f.rule);
        let text = format!("{} {} {}", f.title, f.message, f.advice.unwrap_or_default());
        assert_display_labels(&text, if document { &["Заказ/Manager"] } else { &[] });
        if f.rule == "subsystem-cycle" {
            assert!(text.contains("`А`, `Б`"));
            assert!(!text.contains("Рабочий:А"));
        }
        if f.rule == "unparsed-file" {
            assert_eq!(
                f.message,
                format!("Could not parse file `{}`, line 7: error.", self.target.path)
            );
        } else if f.rule == "source-discrepancy" {
            assert_eq!(
                f.message,
                format!(
                    "File `{}`: unexplained discrepancies between sources: 1.",
                    self.target.path
                )
            );
        } else if f.rule == "server-api" {
            assert!(f.message.contains("`СерверныйИнтерфейс.НоваяТочка`"), "{text}");
        } else if ["hotspot", "pain-zone", "change-coupling"].contains(&f.rule.as_str()) {
            let labels = bsla_core::label::LabelContext::new(&self.head, Some(&self.base));
            assert!(
                f.message.contains(&bsla_core::label::inline_code(
                    &labels.module(f.module.as_ref().unwrap())
                )),
                "{text}"
            );
        } else if f.rule == "external-internal-api" {
            assert_eq!(
                f.message,
                "A configuration update can change the interface of internal module `БазаСлужебный` without warning. New calls to this base configuration module:"
            );
        } else if f.rule == "subsystem-cycle" {
            assert_eq!(
                f.message,
                "New mutual dependency between subsystems `А`, `Б`. New calls created a reverse dependency:"
            );
        } else {
            assert!(
                f.message.contains(if document {
                    "`Document.Заказ/Manager"
                } else {
                    "`Заказ"
                }),
                "{}: {text}",
                f.rule
            );
        }
    }
}

#[test]
fn rule_texts_use_shared_labels_for_documents_and_common_modules() {
    for document in [false, true] {
        let case = TextCase::new(document);
        // Enable change-coupling explicitly at info severity to check its wording.
        let mut settings = Settings::default();
        settings.rules.insert("change-coupling".into(), RuleLevel::Info);
        let findings = case.compared_findings(&settings);
        assert_eq!(
            findings.iter().map(|f| f.rule.as_str()).collect::<BTreeSet<_>>(),
            BTreeSet::from([
                "architecture",
                "subsystem-cycle",
                "removed-call",
                "new-cycle",
                "ce",
                "module-size",
                "unused-export",
                "topics",
                "export-changed",
                "dynamic-call",
                "unparsed-file",
                "source-discrepancy",
                "api-visibility",
                "overridable-call",
                "overridable-shape",
                "overridable-dependency",
                "external-internal-api",
                "export-outside-api",
                "api-break",
                "hook-replace",
                "hook-modifying",
                "sdp",
                "god-module",
                "export-usage",
                "server-api",
                "server-calls",
                "complexity-growth",
                "hotspot",
                "pain-zone",
                "change-coupling"
            ])
        );
        assert_eq!(findings.len(), 30);
        for finding in &findings {
            comment_text_guard::assert_finding(finding, false);
        }
        case.assert_project_findings(&settings);
        for f in findings {
            case.assert_finding_text(f, document);
        }
    }
}

#[test]
fn split_cause_explains_one_part_with_retained_donor() {
    let caller = module("Клиент");
    let donor = module("Донор");
    let a = module("ЧастьА");
    let b = module("ЧастьБ");
    let base = snapshot(vec![caller.clone(), donor.clone()]);
    let head = snapshot(vec![caller.clone(), donor.clone(), a.clone(), b.clone()]);
    let mut old = metric(&caller);
    old.ce = 1;
    old.callees = vec![CalleeUsage {
        module: donor.key.clone(),
        sites: 1,
    }];
    let mut new = old.clone();
    new.ce = 2;
    new.callees.push(CalleeUsage {
        module: a.key.clone(),
        sites: 1,
    });
    let mut diff = difference();
    diff.modules_split.push(Split {
        from: donor.key.clone(),
        into: vec![a.key.clone(), b.key],
        methods: 2,
    });
    diff.edges_added.push(ModuleEdgeDelta {
        from: caller.key.clone(),
        to: a.key.clone(),
        sites: 1,
    });
    diff.sites_added.push(edge(&caller, &a, 20));
    let findings = run(
        &head,
        &metrics(vec![new]),
        Some((&base, &metrics(vec![old]))),
        Some(&diff),
        &one_rule("ce"),
    );
    assert_eq!(findings.len(), 1);
    assert_eq!(
        findings[0].cause,
        Some(FindingCause::ModuleSplit {
            donor: donor.key,
            parts: 2
        })
    );
    assert_eq!(
        findings[0].message,
        "`Клиент` now depends on one more module (`ЧастьА`, line 20). Outgoing coupling 1 → 2. Module `Донор` split and 1 part is used, calls to the donor module remain."
    );
}
