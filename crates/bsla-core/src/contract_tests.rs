use super::*;
use pretty_assertions::assert_eq;

fn graph() -> GraphMetrics {
    GraphMetrics {
        components: Default::default(),
        modules: vec![metrics("Я"), metrics("А")],
        cycles: vec![cycle("Б", "Я"), cycle("А", "Б")],
        sdp_violations: vec![SdpViolation {
            from: key("А"),
            to: key("Я"),
            from_instability: 0.25,
            to_instability: 0.5,
        }],

        ..Default::default()
    }
}

fn full_snapshot() -> Snapshot {
    let mut data = snapshot();
    data.revision.sha = Some("0123456789abcdef".into());
    data.projects[0].name_prefix = Some("Расш_".into());
    data.projects.push(Project {
        role: ProjectRole::Test,
        name: "Тесты".into(),
        ..data.projects[0].clone()
    });
    data.modules = [
        ModuleKind::CommonModule,
        ModuleKind::ManagerModule,
        ModuleKind::ObjectModule,
        ModuleKind::RecordSetModule,
        ModuleKind::ValueManagerModule,
        ModuleKind::FormModule,
        ModuleKind::CommandModule,
        ModuleKind::ApplicationModule,
        ModuleKind::Unknown,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, kind)| {
        let mut data = module(&format!("Модуль{index}"));
        data.kind = kind;
        data.part = Some("ManagerModule".into());
        data.belonging = if index % 2 == 0 {
            Belonging::Own
        } else {
            Belonging::Adopted
        };
        data.methods[0].kind = MethodKind::Function;
        for method in &mut data.methods {
            method.annotations[0].argument = Some("Обработчик".into());
        }
        data
    })
    .collect();
    data.edges = [
        CallForm::CommonModule,
        CallForm::Manager,
        CallForm::GlobalUnqualified,
        CallForm::Internal,
        CallForm::NameArgument,
        CallForm::NameProperty,
        CallForm::NameLiteral,
        CallForm::NotifyDescription,
        CallForm::EventSubscription,
        CallForm::ScheduledJob,
        CallForm::OtherMetadata,
        CallForm::Unrecognized,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, form)| {
        let mut data = edge("a.bsl", index as u32 + 1, 2, "А");
        data.kind = if (8..=10).contains(&index) {
            EdgeKind::Metadata
        } else if (4..=7).contains(&index) {
            EdgeKind::ByName
        } else {
            EdgeKind::Call
        };
        data.source = match index % 3 {
            0 => EdgeSource::Lsp,
            1 => EdgeSource::Own,
            _ => EdgeSource::Both,
        };
        if index == 0 {
            data.to = Target::External {
                module: "Базовый".into(),
                method: "Вызвать".into(),
            };
        }
        data.form = form;
        data.from_object = Some("EventSubscription.Событие".into());
        data
    })
    .collect();
    data.unresolved = [
        UnresolvedKind::CommonModuleAccessor,
        UnresolvedKind::Eval,
        UnresolvedKind::Execute,
    ]
    .map(|kind| UnresolvedCall {
        kind,
        module: key("А"),
        method: Some("Вызвать".into()),
        file: "a.bsl".into(),
        line: 1,
        accessor: Some("ОбщегоНазначения.ОбщийМодуль".into()),
        literal_module: Some("А".into()),
    })
    .into();
    data.discrepancies = [
        DiscrepancyKind::LspOnly,
        DiscrepancyKind::OwnOnly,
        DiscrepancyKind::SymbolLspOnly,
        DiscrepancyKind::SymbolOwnOnly,
    ]
    .map(|kind| Discrepancy {
        kind,
        explained: Some("test-collision".into()),
        ..snapshot().discrepancies[0].clone()
    })
    .into();
    data
}

fn report() -> Report {
    let head = full_snapshot();
    let mut head_metrics = graph();
    head_metrics.modules[0].topics = [TopicSource::Settings, TopicSource::Split, TopicSource::Lcom4]
        .into_iter()
        .enumerate()
        .map(|(index, source)| Topic {
            name: format!("Тема{index}"),
            source,
            methods: vec!["Я".into(), "А".into()],
        })
        .collect();
    head_metrics.modules[0].unused_exports = [
        UnusedState::NoCalls,
        UnusedState::TestsOnly,
        UnusedState::InternalOnly,
    ]
    .map(|state| UnusedExport {
        method: "Выполнить".into(),
        state,
    })
    .into();
    let mut diff = diff_result();
    diff.modules_added = vec![key("Я"), key("А")];
    diff.modules_removed = diff.modules_added.clone();
    diff.modules_changed = diff.modules_added.clone();
    diff.modules_renamed = ["Я", "А"]
        .map(|name| Renamed {
            from: key(name),
            to: key("Новое"),
            uuid: name.into(),
        })
        .into();
    diff.modules_split = ["Я", "А"]
        .map(|name| Split {
            from: key(name),
            into: vec![key("Я"), key("А")],
            methods: 2,
        })
        .into();
    diff.methods_moved = [MoveBasis::NameAndBody, MoveBasis::Name, MoveBasis::Similarity]
        .map(|basis| MovedMethod {
            method: "Выполнить".into(),
            from: key("А"),
            to: key("Я"),
            to_method: "Вызвать".into(),
            basis,
            base_line: 1,
            line: 1,
        })
        .into();
    diff.edges_added = ["Я", "А"]
        .map(|name| ModuleEdgeDelta {
            from: key(name),
            to: key("Цель"),
            sites: 2,
        })
        .into();
    diff.edges_removed = diff.edges_added.clone();
    diff.sites_added = head.edges.clone();
    diff.sites_removed = head.edges.clone();
    diff.cycles_added = head_metrics.cycles.clone();
    diff.cycles_removed = head_metrics.cycles.clone();
    diff.metric_deltas = [
        DeltaRelation::Added,
        DeltaRelation::Removed,
        DeltaRelation::Renamed,
        DeltaRelation::Changed,
        DeltaRelation::Neighbor,
    ]
    .map(|relation| MetricDelta {
        relation,
        base_module: Some(key("А")),
        head_module: Some(key("Я")),
        base: Some(metrics("А")),
        head: Some(metrics("Я")),
    })
    .into();
    diff.removed_calls = [RemovedKind::Module, RemovedKind::Method]
        .map(|kind| RemovedCall {
            kind,
            module: "Удалённый".into(),
            target: Some(key("Удалённый")),
            method: "Выполнить".into(),
            file: "a.bsl".into(),
            line: 5,
            from_module: key("Я"),
            from_method: Some("Вызвать".into()),
        })
        .into();
    let sites = vec![
        SiteRef {
            file: "z.bsl".into(),
            line: 2,
        },
        SiteRef {
            file: "a.bsl".into(),
            line: 1,
        },
    ];
    diff.exports_changed = [
        ExportChangeKind::Removed,
        ExportChangeKind::Moved,
        ExportChangeKind::SignatureChanged,
        ExportChangeKind::BodyChanged,
    ]
    .map(|change| ExportChange {
        module: key("А"),
        method: "Выполнить".into(),
        change,
        callers_base: sites.clone(),
        callers_head: sites.clone(),
        base_line: Some(1),
        head_line: Some(2),

        compatibility: Compatibility::NotApplicable,
        ..Default::default()
    })
    .into();
    diff.unresolved_added = head.unresolved.clone();
    let mut effective = Settings::default();
    effective.thresholds_test.ce = Some(20);
    effective.thresholds_test.topics = Some(1);
    effective.rules.insert("disabled".into(), RuleLevel::Off);
    effective.public_api = vec!["Я.*".into(), "А.*".into()];
    effective.projects.exclude = vec!["z/*".into(), "a/*".into()];
    effective.external.modules = vec!["Я*".into(), "А*".into()];
    effective.topics = ["Я", "А"]
        .map(|name| TopicRule {
            name: name.into(),
            modules: vec!["Я*".into(), "А*".into()],
            methods: vec!["Я*".into(), "А*".into()],
        })
        .into();
    effective.lsp.jvm_args = vec!["-Dпорядок=я".into(), "-Dпорядок=а".into()];
    Report {
        history: Some(HistoryInfo {
            head: "a".repeat(40),
            since: "2024-01-01".into(),
            until: "2025-01-01".into(),
            commits_total: 2,
            commits_used: 2,
            commits_with_task: 2,
            modules: vec![ModuleHistory {
                module: ModuleKey::new("Проект", "CommonModule.Сервис", None),
                commits: 2,
                tasks: 1,
                ..Default::default()
            }],
            ..Default::default()
        }),
        history_note: Some("History note round trip".into()),
        schema_version: SCHEMA_VERSION.into(),
        tool: ToolInfo {
            analyzer_version: "0.2.0".into(),
            bsl_ls_version: "1.1.0-rc.10".into(),
            java_version: "21".into(),
        },
        mode: ReportMode::Diff,
        run_mode: RunMode::Block,
        settings: SettingsBlock {
            file: Some("bsl-architect.toml".into()),
            effective,
            deviations: ["thresholds.topics", "thresholds.ce"]
                .map(|key| Deviation {
                    key: key.into(),
                    default: "1".into(),
                    value: "2".into(),
                })
                .into(),
        },
        base: Some(head.clone()),
        head,
        base_metrics: Some(head_metrics.clone()),
        head_metrics,
        diff: Some(diff),
        query: Some(QueryResult {
            reference: vec![],
            masks: vec!["Я.*".into(), "А.*".into()],
            direction: Direction::Both,
            depth: 2,
            roots: ["Я", "А"]
                .map(|name| QueryNode {
                    module: key(name),
                    method: Some("Выполнить".into()),
                    depth: 0,
                })
                .into(),
            nodes: ["Я", "А"]
                .map(|name| QueryNode {
                    module: key(name),
                    method: Some("Выполнить".into()),
                    depth: 1,
                })
                .into(),
            sites: full_snapshot().edges,
        }),
        findings: [Level::Info, Level::Warn, Level::Block]
            .map(|level| Finding {
                cause: Some(FindingCause::ModuleSplit {
                    donor: key("А"),
                    parts: 2,
                }),
                rule: "ce".into(),
                level,
                module: Some(key("А")),
                advice: Some("check calls.".into()),
                message: "Threshold exceeded".into(),
                sites: sites.clone(),
                value: Some(3),
                base_value: Some(1),
                threshold: Some(2),
                ..Default::default()
            })
            .into(),
        checks: vec![],
        summary: Summary {
            modules: 9,
            methods: 18,
            edges: 12,
            cycles: 2,
            unresolved: 3,
            unparsed: 1,
            discrepancies_unexplained: 0,
            findings_info: 1,
            findings_warn: 1,
            findings_block: 1,
            exit_code: 1,
            exit_reason: "Blocking rule violated".into(),
        },
    }
}

#[test]
fn report_roundtrip_fills_all_options_and_covers_modes() {
    fn assert_no_null(value: &Value) {
        match value {
            Value::Null => panic!("Every optional field in this sample must be set"),
            Value::Array(values) => values.iter().for_each(assert_no_null),
            Value::Object(values) => values.values().for_each(assert_no_null),
            _ => {}
        }
    }
    for mode in [ReportMode::Project, ReportMode::Diff, ReportMode::Query] {
        for run_mode in [RunMode::Warn, RunMode::Block] {
            for direction in [Direction::Callers, Direction::Callees, Direction::Both] {
                let mut data = report();
                data.history.as_mut().unwrap().ccp_inside_share = Some(0.5);
                data.mode = mode.clone();
                data.run_mode = run_mode.clone();
                data.query.as_mut().unwrap().direction = direction;
                let value = serde_json::to_value(&data).unwrap();
                assert_no_null(&value);
                assert_eq!(value["schema_version"], SCHEMA_VERSION);
                assert_eq!(value["head"]["edges"][11]["form"], "unrecognized");
                assert_eq!(value["head"]["edges"][0]["method_end_col"], 11);
                assert_eq!(value["head"]["modules"][0]["methods"][0]["signature_hash"], "def");
                assert_eq!(
                    value["head"]["modules"][0]["methods"][0]["body_sketch"],
                    json!([1, 2, 3])
                );
                assert_eq!(value["diff"]["methods_moved"][2]["basis"], "similarity");
                assert_eq!(value["history"]["commits_used"], 2);
                assert_eq!(value["history"]["modules"][0]["tasks"], 1);
                assert_eq!(value["history_note"], "History note round trip");
                assert_eq!(serde_json::from_value::<Report>(value).unwrap(), data);
            }
        }
    }
}

#[test]
fn report_optional_blocks_serialize_as_null() {
    let mut data = report();
    data.base = None;
    data.base_metrics = None;
    data.diff = None;
    data.query = None;
    data.history = None;
    data.history_note = None;
    data.settings.file = None;
    let value = serde_json::to_value(&data).unwrap();
    for field in ["base", "base_metrics", "diff", "query", "history", "history_note"] {
        assert_eq!(value.as_object().unwrap().get(field), Some(&Value::Null));
    }
    assert_eq!(
        value["settings"].as_object().unwrap().get("file"),
        Some(&Value::Null)
    );
    assert_eq!(serde_json::from_value::<Report>(value).unwrap(), data);
    let original = data.clone();
    data.normalize();
    data.normalize();
    assert_eq!(data.base, original.base);
    assert_eq!(data.query, original.query);
}

#[test]
fn sketch_build_truncates_after_projection_and_deduplicates() {
    assert_eq!(sketch::build(&[]), Vec::<u32>::new());
    assert_eq!(
        sketch::build(&[9, 3, 1, 3, (1_u64 << 32) | 1, u64::MAX]),
        vec![1, 3, 9, u32::MAX]
    );
    let hashes: Vec<u64> = (0..80).rev().map(|value| (1_u64 << 40) | value).collect();
    assert_eq!(sketch::build(&hashes), (0..32).collect::<Vec<u32>>());
    // Sampling before truncation would lose the lowest bits of these large u64 values.
    let hashes: Vec<u64> = (100..140).chain([1_u64 << 32, (1_u64 << 32) | 1]).collect();
    assert_eq!(
        sketch::build(&hashes),
        [vec![0, 1], (100..130).collect()].concat()
    );
}

#[test]
fn sketch_similarity_uses_bottom_union_sample() {
    assert_eq!(sketch::similarity(&[], &[]), 0.0);
    assert_eq!(sketch::similarity(&[], &[1, 2]), 0.0);
    assert_eq!(sketch::similarity(&[1, 2], &[]), 0.0);
    assert_eq!(sketch::similarity(&[1, 2, 3], &[3, 2, 1]), 1.0);
    assert_eq!(sketch::similarity(&[1, 2], &[3, 4]), 0.0);
    // Two shared values out of four in the union.
    assert_eq!(sketch::similarity(&[1, 2, 3], &[2, 3, 4]), 0.5);
    // Two shared entries in sketches of length four give 2 / (4 + 4 - 2) = 1/3.
    assert_eq!(sketch::similarity(&[1, 2, 3, 4], &[3, 4, 5, 6]), 1.0 / 3.0);
    assert_eq!(sketch::similarity(&[2, 1, 1], &[1, 2, 2]), 1.0);
    let left: Vec<u32> = (0..32).collect();
    let right: Vec<u32> = (16..48).collect();
    // Union 0..48, sample 0..32, intersection 16..32, giving 16 / 32.
    assert_eq!(sketch::similarity(&left, &right), 0.5);
    assert_eq!(sketch::similarity(&right, &left), 0.5);
    let right: Vec<u32> = (32..64).collect();
    assert_eq!(sketch::similarity(&left, &right), 0.0);
}

#[test]
fn sha256_uses_lf_between_utf8_parts_without_trailing_lf() {
    assert_eq!(
        hash::sha256_hex(&[]),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(hash::sha256_hex(&[""]), hash::sha256_hex(&[]));
    assert_eq!(
        hash::sha256_hex(&["abc"]),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hash::sha256_hex(&["a", "b"]),
        "7e18f737311b2dc3b2f269dd78396b0351f14fb66efa879f768cb23181883c78"
    );
    assert_eq!(hash::sha256_hex(&["а", "б"]), hash::sha256_hex(&["а\nб"]));
    assert_ne!(hash::sha256_hex(&["a", "b"]), hash::sha256_hex(&["ab"]));
    assert_ne!(hash::sha256_hex(&["a", ""]), hash::sha256_hex(&["a"]));
}

#[test]
fn report_normalization_canonicalizes_every_unordered_array() {
    let mut ordered = report();
    // Findings with equal severity exercise rule and module ordering.
    let template = ordered.findings[2].clone();
    ordered.findings.extend([
        Finding {
            rule: "а".into(),
            module: Some(key("Я")),
            ..template.clone()
        },
        Finding {
            rule: "а".into(),
            module: Some(key("А")),
            ..template.clone()
        },
        Finding {
            rule: "я".into(),
            module: Some(key("А")),
            ..template
        },
    ]);
    ordered.normalize();
    assert_eq!(
        ordered
            .findings
            .iter()
            .map(|f| (&f.level, f.rule.as_str(), f.module.clone()))
            .collect::<Vec<_>>(),
        vec![
            (&Level::Block, "ce", Some(key("А"))),
            (&Level::Block, "а", Some(key("А"))),
            (&Level::Block, "а", Some(key("Я"))),
            (&Level::Block, "я", Some(key("А"))),
            (&Level::Warn, "ce", Some(key("А"))),
            (&Level::Info, "ce", Some(key("А"))),
        ]
    );
    assert_eq!(ordered.settings.effective.public_api, ["А.*", "Я.*"]);
    assert_eq!(ordered.settings.effective.projects.exclude, ["a/*", "z/*"]);
    assert_eq!(ordered.settings.effective.external.modules, ["А*", "Я*"]);
    assert_eq!(ordered.settings.effective.topics[0].name, "А");
    assert_eq!(ordered.settings.effective.topics[0].modules, ["А*", "Я*"]);
    assert_eq!(ordered.settings.effective.topics[0].methods, ["А*", "Я*"]);
    assert_eq!(
        ordered
            .settings
            .deviations
            .iter()
            .map(|d| d.key.as_str())
            .collect::<Vec<_>>(),
        ["thresholds.ce", "thresholds.topics"]
    );
    assert_eq!(ordered.query.as_ref().unwrap().masks, ["А.*", "Я.*"]);
    assert_eq!(ordered.query.as_ref().unwrap().roots[0].module, key("А"));
    assert_eq!(ordered.query.as_ref().unwrap().nodes[0].module, key("А"));
    assert_eq!(
        ordered.findings[0].sites,
        [
            SiteRef {
                file: "a.bsl".into(),
                line: 1
            },
            SiteRef {
                file: "z.bsl".into(),
                line: 2
            }
        ]
    );
    let diff = ordered.diff.as_ref().unwrap();
    assert_eq!(diff.sites_added, ordered.head.edges);
    assert_eq!(diff.sites_removed, ordered.head.edges);
    assert_eq!(diff.exports_changed[0].callers_head, ordered.findings[0].sites);
    assert_eq!(diff.exports_changed[0].callers_base, ordered.findings[0].sites);
    let expected_json = serde_json::to_string(&ordered).unwrap();
    // Shuffle lists at every depth, including snapshots and deltas. Parameters are positional and later JVM
    // arguments can override earlier ones.
    fn permute(value: &mut Value, field: &str) {
        match value {
            Value::Array(values) => {
                for value in values.iter_mut() {
                    permute(value, "");
                }
                if !matches!(field, "params" | "parameters" | "regions" | "chain" | "jvm_args") {
                    values.reverse();
                }
            }
            Value::Object(values) => {
                for (field, value) in values {
                    permute(value, field);
                }
            }
            _ => {}
        }
    }
    let mut value = serde_json::to_value(&ordered).unwrap();
    permute(&mut value, "");
    let mut shuffled: Report = serde_json::from_value(value).unwrap();
    assert_ne!(serde_json::to_string(&shuffled).unwrap(), expected_json);
    shuffled.normalize();
    assert_eq!(serde_json::to_string(&shuffled).unwrap(), expected_json);
    shuffled.normalize();
    assert_eq!(shuffled, ordered);
    assert_eq!(shuffled.head.modules[0].methods[0].params, ["Я", "А"]);
    assert_eq!(
        shuffled.settings.effective.lsp.jvm_args,
        ["-Dпорядок=я", "-Dпорядок=а"]
    );
}

#[test]
fn own_extraction_normalization_sorts_new_sites_and_preserves_multiplicity() {
    let mut own = OwnExtraction {
        modules: vec![module("Я"), module("А")],
        edges: vec![edge("z.bsl", 1, 0, "Я"), edge("a.bsl", 1, 0, "А")],
        unresolved: full_snapshot().unresolved,
        unparsed: vec![
            UnparsedFile {
                file: "z.bsl".into(),
                line: None,
                reason: "Error".into(),
            },
            snapshot().unparsed[0].clone(),
        ],
        rejected: [
            RejectReason::LocalName,
            RejectReason::ModuleVar,
            RejectReason::DeletedBlock,
            RejectReason::DynamicAccessor,
        ]
        .map(|reason| RejectedCandidate {
            file: "a.bsl".into(),
            method_line: 1,
            method_col: 2,
            receiver: "Получатель".into(),
            method: "Метод".into(),
            reason,
        })
        .into(),
        unbound_calls: vec![
            UnboundCall {
                from_module: key("А"),
                from_method: Some("Вызов".into()),
                receiver: "Внешний".into(),
                method: "Метод".into(),
                file: "z.bsl".into(),
                line: 1,
                col: 0,
                missing_method: false,
            },
            UnboundCall {
                from_module: key("Я"),
                from_method: None,
                receiver: "Документы.Заказ".into(),
                method: "Метод".into(),
                file: "a.bsl".into(),
                line: 2,
                col: 3,
                missing_method: true,
            },
        ],
        literal_sites: vec![
            LiteralSite {
                file: "z.bsl".into(),
                line: 1,
                col: 3,
                end_col: 12,
                text: "Модуль.Метод".into(),
            },
            LiteralSite {
                file: "a.bsl".into(),
                line: 2,
                col: 0,
                end_col: 8,
                text: "Модуль.Метод".into(),
            },
        ],
        unclassified_receivers: 1,
        ..Default::default()
    };
    own.modules[0].methods[0].body_sketch = vec![3, 1, 2];
    own.modules[0].methods[0].annotations.push(Annotation {
        name: "А".into(),
        argument: Some("Метод".into()),
    });
    own.modules[0].module_vars.push(ModuleVar {
        name: "Ранее".into(),
        export: true,
        line: 0,
    });
    own.modules[0].methods.reverse();
    own.unbound_calls.push(own.unbound_calls[0].clone());
    own.normalize();
    assert_eq!(
        own.modules.iter().map(|m| m.key.clone()).collect::<Vec<_>>(),
        [key("А"), key("Я")]
    );
    assert_eq!(own.modules[1].methods[0].name, "Я");
    assert_eq!(own.modules[1].methods[0].body_sketch, [1, 2, 3]);
    assert_eq!(own.modules[1].methods[0].annotations[0].name, "А");
    assert_eq!(own.modules[1].module_vars[0].name, "Ранее");
    assert_eq!(
        own.unbound_calls
            .iter()
            .map(|c| (c.file.as_str(), c.missing_method, c.from_method.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("a.bsl", true, None),
            ("z.bsl", false, Some("Вызов")),
            ("z.bsl", false, Some("Вызов"))
        ]
    );
    assert_eq!(
        own.literal_sites,
        [
            LiteralSite {
                file: "a.bsl".into(),
                line: 2,
                col: 0,
                end_col: 8,
                text: "Модуль.Метод".into(),
            },
            LiteralSite {
                file: "z.bsl".into(),
                line: 1,
                col: 3,
                end_col: 12,
                text: "Модуль.Метод".into(),
            }
        ]
    );
    assert_eq!(own.edges, [edge("a.bsl", 1, 0, "А"), edge("z.bsl", 1, 0, "Я")]);
    assert_eq!(
        own.rejected.iter().map(|r| &r.reason).collect::<Vec<_>>(),
        [
            &RejectReason::LocalName,
            &RejectReason::ModuleVar,
            &RejectReason::DeletedBlock,
            &RejectReason::DynamicAccessor
        ]
    );
    assert_eq!(
        own.unparsed.iter().map(|f| f.file.as_str()).collect::<Vec<_>>(),
        ["bad.bsl", "z.bsl"]
    );
    let expected = own.clone();
    own.modules.reverse();
    own.edges.reverse();
    own.unresolved.reverse();
    own.unparsed.reverse();
    own.rejected.reverse();
    own.unbound_calls.reverse();
    own.literal_sites.reverse();
    own.normalize();
    assert_eq!(own, expected);
    assert_eq!(
        serde_json::from_str::<OwnExtraction>(&serde_json::to_string(&own).unwrap()).unwrap(),
        own
    );
}

#[test]
fn empty_new_source_and_query_lists_stay_empty() {
    let mut own = OwnExtraction {
        modules: vec![],
        edges: vec![],
        unresolved: vec![],
        unparsed: vec![],
        rejected: vec![],
        unbound_calls: vec![],
        literal_sites: vec![],
        unclassified_receivers: 0,
        ..Default::default()
    };
    let expected = own.clone();
    own.normalize();
    assert_eq!(own, expected);
    let mut query = QueryResult {
        reference: vec![],
        masks: vec![],
        direction: Direction::Both,
        depth: 0,
        roots: vec![],
        nodes: vec![],
        sites: vec![],
    };
    let expected = query.clone();
    query.normalize();
    assert_eq!(query, expected);
}

#[test]
fn normalization_resolves_equal_metric_keys_without_depending_on_input_order() {
    let mut data = graph();
    data.normalize();
    let mut low = data.modules[0].clone();
    low.instability = Some(0.25);
    let mut high = low.clone();
    high.instability = Some(0.5);
    let mut later = high.clone();
    later.lines += 1;
    data.modules = vec![later.clone(), high.clone(), low.clone()];
    data.normalize();
    assert_eq!(data.modules, [low.clone(), high.clone(), later]);
    let delta = |value| MetricDelta {
        relation: DeltaRelation::Changed,
        base_module: Some(key("А")),
        head_module: Some(key("А")),
        base: Some(value),
        head: None,
    };
    let mut diff = diff_result();
    diff.metric_deltas = vec![delta(high), delta(low)];
    diff.normalize();
    assert_eq!(
        diff.metric_deltas
            .iter()
            .map(|d| d.base.as_ref().unwrap().instability)
            .collect::<Vec<_>>(),
        [Some(0.25), Some(0.5)]
    );
}
