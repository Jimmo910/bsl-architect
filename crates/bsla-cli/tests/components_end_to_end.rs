#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]
//! Check components through parsing, diff and rule evaluation.
use bsla_core::*;
use std::collections::BTreeMap;

fn snapshot(sources: &[(&str, &str)], subsystems: &[(&str, &str, &[&str])]) -> Snapshot {
    let root = tempfile::tempdir().unwrap();
    let mut references = String::new();
    for (name, source) in sources {
        references.push_str(&format!("<commonModules>CommonModule.{name}</commonModules>"));
        fs::write_text(
            root.path().join(format!("П/src/CommonModules/{name}/{name}.mdo")),
            &format!("<CommonModule uuid=\"{name}\"><name>{name}</name></CommonModule>"),
        )
        .unwrap();
        fs::write_text(
            root.path().join(format!("П/src/CommonModules/{name}/Module.bsl")),
            source,
        )
        .unwrap();
    }
    for (path, uuid, modules) in subsystems {
        references.push_str(&format!("<subsystems>Subsystem.{path}</subsystems>"));
        let content: String = modules
            .iter()
            .map(|m| format!("<content>CommonModule.{m}</content>"))
            .collect();
        fs::write_text(
            root.path().join(format!("П/src/Subsystems/{path}/{path}.mdo")),
            &format!("<Subsystem uuid=\"{uuid}\"><name>{path}</name>{content}</Subsystem>"),
        )
        .unwrap();
    }
    fs::write_text(
        root.path().join("П/src/Configuration/Configuration.mdo"),
        &format!("<Configuration uuid=\"p\"><name>П</name>{references}</Configuration>"),
    )
    .unwrap();
    let settings = Settings::default();
    let model = bsla_model::load(root.path(), &settings);
    assert_eq!(model.unparsed, []);
    let own = bsla_bsl::extract(root.path(), &model, &settings);
    assert_eq!(own.unparsed, []);
    Snapshot {
        object_belongings: model.object_belongings(),
        projects: model.projects,
        subsystems: model.subsystems,
        modules: own.modules,
        edges: own.edges,
        ..Default::default()
    }
}

fn compare(base: Snapshot, head: Snapshot, architecture: ArchitectureSettings) -> Report {
    let mut settings = Settings {
        architecture,
        ..Default::default()
    };
    settings
        .rules
        .retain(|r, _| r == "architecture" || r == "subsystem-cycle");
    let bm = bsla_graph::metrics(&base, &settings, &BTreeMap::new());
    let hm = bsla_graph::metrics(&head, &settings, &BTreeMap::new());
    let diff = bsla_diff::diff(&base, &bm, &head, &hm, &[]);
    let evaluation = bsla_rules::evaluate(&bsla_rules::RuleInput {
        head: &head,
        head_metrics: &hm,
        base: Some((&base, &bm)),
        diff: Some(&diff),
        settings: &settings,
        history: None,
        history_changed_modules: None,
    });
    Report {
        mode: ReportMode::Diff,
        head,
        base: Some(base),
        head_metrics: hm,
        base_metrics: Some(bm),
        diff: Some(diff),
        findings: evaluation.findings,
        checks: evaluation.checks,
        ..Default::default()
    }
}

#[test]
fn reused_deleted_subsystem_path_is_a_new_mutual_dependency() {
    let a = "Процедура Пуск() Экспорт\nВторой.Пуск();\nКонецПроцедуры\n";
    let b = "Процедура Пуск() Экспорт\nПервый.Пуск();\nКонецПроцедуры\n";
    let empty = "Процедура Пуск() Экспорт\nКонецПроцедуры\n";
    let base = snapshot(
        &[("Первый", a), ("Второй", b), ("Третий", empty)],
        &[
            ("А", "old-a", &["Первый"]),
            ("Б", "b", &["Второй"]),
            ("В", "c", &["Третий"]),
        ],
    );
    let head = snapshot(
        &[
            (
                "Второй",
                "Процедура Пуск() Экспорт\nТретий.Пуск();\nКонецПроцедуры\n",
            ),
            ("Третий", a),
        ],
        &[("А", "c", &["Третий"]), ("Б", "b", &["Второй"])],
    );
    let report = compare(base, head, ArchitectureSettings::default());
    assert_eq!(
        report.diff.as_ref().unwrap().subsystems_renamed,
        [SubsystemRenamed {
            from: ComponentKey::new("П", "В"),
            to: ComponentKey::new("П", "А")
        }]
    );
    assert_eq!(
        report
            .findings
            .iter()
            .map(|f| f.rule.as_str())
            .collect::<Vec<_>>(),
        ["subsystem-cycle"]
    );
    assert_eq!(
        report.findings[0]
            .sites
            .iter()
            .map(|s| s.file.as_str())
            .collect::<Vec<_>>(),
        [
            "П/src/CommonModules/Второй/Module.bsl",
            "П/src/CommonModules/Третий/Module.bsl"
        ]
    );
    assert_eq!(
        report.checks.iter().filter(|c| c.id == "subsystem-cycle").count(),
        0
    );
}

#[test]
fn uuid_case_change_and_subsystem_rename_preserve_inherited_cycle() {
    let sources = [
        (
            "Первый",
            "Процедура Пуск() Экспорт\nВторой.Пуск();\nКонецПроцедуры\n",
        ),
        (
            "Второй",
            "Процедура Пуск() Экспорт\nПервый.Пуск();\nКонецПроцедуры\n",
        ),
    ];
    let base = snapshot(
        &sources,
        &[
            ("Обмен", "abcdef00-1234-4321-8765-abcdefabcdef", &["Первый"]),
            ("Б", "b", &["Второй"]),
        ],
    );
    let head = snapshot(
        &sources,
        &[
            (
                "ОбменДанными",
                "ABCDEF00-1234-4321-8765-ABCDEFABCDEF",
                &["Первый"],
            ),
            ("Б", "b", &["Второй"]),
        ],
    );
    let report = compare(base, head, ArchitectureSettings::default());
    assert_eq!(
        report.diff.as_ref().unwrap().subsystems_renamed,
        [SubsystemRenamed {
            from: ComponentKey::new("П", "Обмен"),
            to: ComponentKey::new("П", "ОбменДанными")
        }]
    );
    assert_eq!(report.findings, []);
}

#[test]
fn duplicate_subsystem_uuid_warns_and_falls_back_to_keys() {
    const CHILD: &str = "BSLA_TEST_DUPLICATE_SUBSYSTEM_CHILD";
    if let Some(format) = std::env::var_os(CHILD) {
        let sources = [("Первый", "Процедура Пуск() Экспорт\nКонецПроцедуры\n")];
        let root = tempfile::tempdir().unwrap();
        fs::write_text(root.path().join("П/src/Configuration/Configuration.mdo"),
            "<Configuration uuid=\"p\"><name>П</name><subsystems>Subsystem.А</subsystems><subsystems>Subsystem.Б</subsystems></Configuration>").unwrap();
        for (name, uuid) in [("А", "same"), ("Б", "SAME")] {
            let (path, content) = if format == "edt" {
                (
                    format!("П/src/Subsystems/{name}/{name}.mdo"),
                    format!("<Subsystem uuid=\"{uuid}\"><name>{name}</name></Subsystem>"),
                )
            } else {
                (
                    format!("П/src/Subsystems/{name}.xml"),
                    format!(
                        "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\"><Subsystem uuid=\"{uuid}\"><Properties><Name>{name}</Name></Properties></Subsystem></MetaDataObject>"
                    ),
                )
            };
            fs::write_text(root.path().join(path), &content).unwrap();
        }
        let model = bsla_model::load(root.path(), &Settings::default());
        assert_eq!(model.unparsed, []);
        let mut selected = Settings::default();
        selected.projects.exclude.push("несуществующий_путь".into());
        // Reading again during project selection must not duplicate the warning.
        let reloaded = bsla_model::load(root.path(), &selected);
        assert_eq!(reloaded.unparsed, []);
        assert_eq!(reloaded.subsystems, model.subsystems);
        let base = Snapshot {
            subsystems: model.subsystems,
            ..Default::default()
        };
        // Unique UUIDs and a UUID shared across projects produce no warnings.
        snapshot(&sources, &[("А", "a", &["Первый"]), ("Б", "b", &[])]);
        let root = tempfile::tempdir().unwrap();
        for project in ["П", "Другой"] {
            fs::write_text(root.path().join(format!("{project}/src/Configuration/Configuration.mdo")),
                "<Configuration uuid=\"p\"><name>П</name><subsystems>Subsystem.А</subsystems></Configuration>").unwrap();
            fs::write_text(
                root.path().join(format!("{project}/src/Subsystems/А/А.mdo")),
                "<Subsystem uuid=\"same\"><name>А</name></Subsystem>",
            )
            .unwrap();
        }
        let model = bsla_model::load(root.path(), &Settings::default());
        assert_eq!(model.unparsed, []);
        assert_eq!(
            model
                .subsystems
                .iter()
                .map(|s| s.project.as_str())
                .collect::<Vec<_>>(),
            ["Другой", "П"]
        );
        let head = Snapshot {
            subsystems: vec![
                Subsystem {
                    path: "НовоеИмя".into(),
                    uuid: "same".into(),
                    project: "П".into(),
                    ..Default::default()
                },
                Subsystem {
                    path: "Б".into(),
                    uuid: "SAME".into(),
                    project: "П".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            bsla_core::component_match::matching(&base, &head),
            BTreeMap::from([(ComponentKey::new("П", "Б"), ComponentKey::new("П", "Б"))])
        );
        return;
    }
    for format in ["edt", "xml"] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "duplicate_subsystem_uuid_warns_and_falls_back_to_keys",
                "--nocapture",
            ])
            .env(CHILD, format)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let (a, b) = if format == "edt" {
            ("А/А.mdo", "Б/Б.mdo")
        } else {
            ("А.xml", "Б.xml")
        };
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            format!(
                "Warning: duplicate subsystem UUID in files \"П/src/Subsystems/{a}\" and \"П/src/Subsystems/{b}\". Matching by key only.\n"
            )
        );
    }
}

#[test]
fn contract_groups_and_entries_are_required_in_schema_and_typed_reader() {
    let schema: serde_json::Value = serde_json::from_str(bsla_report::schema()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for (from, to) in [
        (None, None),
        (None, Some("Интерфейс".to_owned())),
        (Some("Данные".to_owned()), Some("Интерфейс".to_owned())),
    ] {
        let mut report = Report {
            schema_version: SCHEMA_VERSION.into(),
            ..Default::default()
        };
        report
            .head_metrics
            .components
            .contract_violations
            .push(ContractViolation {
                contract: "Слои".into(),
                from: ModuleKey::new("П", "CommonModule.Пакеты", None),
                to: ModuleKey::new("П", "CommonModule.Формы", None),
                from_group: from.clone(),
                to_group: to.clone(),
                ..Default::default()
            });
        let value = serde_json::to_value(report).unwrap();
        assert!(
            validator.is_valid(&value),
            "{:?}",
            validator.iter_errors(&value).collect::<Vec<_>>()
        );
        let decoded = bsla_report::parse_report(&value.to_string()).unwrap();
        let violation = &decoded.head_metrics.components.contract_violations[0];
        assert_eq!((&violation.from_group, &violation.to_group), (&from, &to));
        for field in ["from_group", "to_group", "entry_modules"] {
            let mut missing = value.clone();
            missing["head_metrics"]["components"]["contract_violations"][0]
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert!(!validator.is_valid(&missing), "{field}");
            let error = bsla_report::parse_report(&missing.to_string()).unwrap_err();
            assert!(error.contains(&format!("missing field `{field}`")), "{error}");
        }
        for field in ["from_group", "to_group"] {
            let mut invalid = value.clone();
            invalid["head_metrics"]["components"]["contract_violations"][0][field] = serde_json::json!(7);
            assert!(!validator.is_valid(&invalid), "{field}");
            assert!(
                bsla_report::parse_report(&invalid.to_string()).is_err(),
                "{field}"
            );
        }
    }
}

#[test]
fn three_layer_violation_names_actual_endpoint_groups_after_extraction() {
    let empty = "Процедура Пуск() Экспорт\nКонецПроцедуры\n";
    let sources = [("Пакеты", empty), ("Логика", empty), ("Формы", empty)];
    let base = snapshot(&sources, &[]);
    let head = snapshot(
        &[
            (
                "Пакеты",
                "Процедура Пуск() Экспорт\nФормы.Пуск();\nКонецПроцедуры\n",
            ),
            ("Логика", empty),
            ("Формы", empty),
        ],
        &[],
    );
    let architecture = ArchitectureSettings {
        groups: [("Данные", "Пакеты"), ("Логика", "Логика"), ("Интерфейс", "Формы")]
            .into_iter()
            .map(|(name, module)| ArchitectureGroup {
                name: name.into(),
                modules: vec![module.into()],
                ..Default::default()
            })
            .collect(),
        layers: vec![ArchitectureLayers {
            name: "Слои".into(),
            order: vec!["Интерфейс".into(), "Логика".into(), "Данные".into()],
        }],
        ..Default::default()
    };
    let report = compare(base, head, architecture);
    assert_eq!(report.findings.len(), 1);
    let violation = &report.head_metrics.components.contract_violations[0];
    assert_eq!(
        (violation.from_group.as_deref(), violation.to_group.as_deref()),
        (Some("Данные"), Some("Интерфейс"))
    );
    assert_eq!(
        report.findings[0].message,
        "Contract `Слои` violated: layers: `Данные` must not call `Интерфейс` (call from `Пакеты` to `Формы`)."
    );
    assert_eq!(
        report.findings[0].advice.as_deref(),
        Some("remove the upward call from `Данные` to `Интерфейс` or move shared logic to a lower layer.")
    );
    assert_eq!(
        report.findings[0].sites,
        [SiteRef {
            file: "П/src/CommonModules/Пакеты/Module.bsl".into(),
            line: 2
        }]
    );
}

#[test]
fn subsystem_identity_edge_cases_follow_uuid_then_key() {
    let sources = [("Первый", "Процедура Пуск() Экспорт\nКонецПроцедуры\n")];
    let base = snapshot(&sources, &[("А", "a", &["Первый"]), ("Б", "b", &[])]);
    for (subsystems, pairs) in [
        (
            vec![("А", "new", vec!["Первый"]), ("Б", "b", vec![])],
            vec![("А", "А"), ("Б", "Б")],
        ),
        (
            vec![("А", "b", vec![]), ("Б", "a", vec!["Первый"])],
            vec![("А", "Б"), ("Б", "А")],
        ),
        (
            vec![("НовоеИмя", "a", vec![]), ("Б", "b", vec!["Первый"])],
            vec![("А", "НовоеИмя"), ("Б", "Б")],
        ),
    ] {
        let subsystems: Vec<_> = subsystems
            .iter()
            .map(|(path, uuid, modules)| (*path, *uuid, modules.as_slice()))
            .collect();
        let head = snapshot(&sources, &subsystems);
        assert_eq!(
            bsla_core::component_match::matching(&base, &head),
            pairs
                .into_iter()
                .map(|(a, b)| (ComponentKey::new("П", a), ComponentKey::new("П", b)))
                .collect()
        );
    }
}

#[test]
fn real_method_rename_move_and_split_preserve_architecture_debt_without_new_sites() {
    let target = "Процедура Пуск() Экспорт\nКонецПроцедуры\n";
    let first = "Процедура РассчитатьСумму() Экспорт\nЦель.Пуск();\nКонецПроцедуры\n";
    let second = "Процедура Печать() Экспорт\nСообщить(2);\nКонецПроцедуры\n";
    let original = format!("{first}{second}");
    for kind in ["rename", "move", "split"] {
        let base = snapshot(&[("Клиент", &original), ("Цель", target)], &[]);
        let renamed = original.replace("РассчитатьСумму", "РассчитатьСуммы");
        let head_sources = match kind {
            "rename" => vec![("Клиент", renamed.as_str()), ("Цель", target)],
            "move" => vec![("КлиентПеренесённый", original.as_str()), ("Цель", target)],
            _ => vec![
                ("КлиентПерваяЧасть", first),
                ("КлиентВтораяЧасть", second),
                ("Цель", target),
            ],
        };
        let head = snapshot(&head_sources, &[]);
        let report = compare(
            base,
            head,
            ArchitectureSettings {
                groups: vec![
                    ArchitectureGroup {
                        name: "Клиенты".into(),
                        modules: vec!["Клиент*".into()],
                        ..Default::default()
                    },
                    ArchitectureGroup {
                        name: "Цели".into(),
                        modules: vec!["Цель".into()],
                        ..Default::default()
                    },
                ],
                forbidden: vec![ArchitectureForbidden {
                    name: "Запрет".into(),
                    from: "Клиенты".into(),
                    to: "Цели".into(),
                }],
                ..Default::default()
            },
        );
        let diff = report.diff.as_ref().unwrap();
        assert_eq!(diff.methods_renamed.len(), usize::from(kind == "rename"));
        assert_eq!(diff.methods_moved.len(), if kind == "rename" { 0 } else { 2 });
        assert_eq!(diff.modules_split.len(), usize::from(kind == "split"));
        assert_eq!(
            report.head_metrics.components.contract_violations.len(),
            1,
            "{kind}"
        );
        assert_eq!(
            report.head_metrics.components.contract_violations[0].sites,
            [SiteRef {
                file: format!("П/src/CommonModules/{}/Module.bsl", head_sources[0].0),
                line: 2
            }]
        );
        assert_eq!(diff.sites_added, [], "{kind}");
        assert_eq!(report.findings, [], "{kind}");
        assert_eq!(report.checks.iter().filter(|c| c.id == "architecture").count(), 1);
    }
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn cli_method_rename_move_and_split_preserve_architecture_debt() {
    let Some(jar) = std::env::var_os("BSL_LS_JAR") else {
        eprintln!("Skipped: BSL_LS_JAR is not set");
        return;
    };
    fn write_revision(root: &std::path::Path, sources: &[(&str, &str)]) {
        let mut config =
            String::from("<Configuration uuid=\"00000000-0000-0000-0000-000000000001\"><name>П</name>");
        for (index, (name, source)) in sources.iter().enumerate() {
            config.push_str(&format!("<commonModules>CommonModule.{name}</commonModules>"));
            fs::write_text(root.join(format!("П/src/CommonModules/{name}/{name}.mdo")), &format!("<CommonModule uuid=\"00000000-0000-0000-0000-{:012}\"><name>{name}</name></CommonModule>", index + 2)).unwrap();
            fs::write_text(
                root.join(format!("П/src/CommonModules/{name}/Module.bsl")),
                source,
            )
            .unwrap();
        }
        config.push_str("</Configuration>");
        fs::write_text(root.join("П/src/Configuration/Configuration.mdo"), &config).unwrap();
        fs::write_text(root.join("bsl-architect.toml"), "[[architecture.groups]]\nname='Клиенты'\nmodules=['Клиент*']\n[[architecture.groups]]\nname='Цели'\nmodules=['Цель']\n[[architecture.forbidden]]\nname='Запрет'\nfrom='Клиенты'\nto='Цели'\n").unwrap();
    }
    let target = "Процедура Пуск() Экспорт\nКонецПроцедуры\n";
    let first = "Процедура РассчитатьСумму() Экспорт\nЦель.Пуск();\nКонецПроцедуры\n";
    let second = "Процедура Печать() Экспорт\nСообщить(2);\nКонецПроцедуры\n";
    let original = format!("{first}{second}");
    for kind in ["rename", "move", "split"] {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("base");
        let head = dir.path().join("head");
        write_revision(&base, &[("Клиент", &original), ("Цель", target)]);
        let renamed = original.replace("РассчитатьСумму", "РассчитатьСуммы");
        let sources = match kind {
            "rename" => vec![("Клиент", renamed.as_str()), ("Цель", target)],
            "move" => vec![("КлиентПеренесённый", original.as_str()), ("Цель", target)],
            _ => vec![
                ("КлиентПерваяЧасть", first),
                ("КлиентВтораяЧасть", second),
                ("Цель", target),
            ],
        };
        write_revision(&head, &sources);
        // Each part has its own UUID. These are method moves, not donor renames.
        for (name, _) in sources
            .iter()
            .filter(|(name, _)| name.starts_with("Клиент") && *name != "Клиент")
        {
            fs::write_text(
                head.join(format!("П/src/CommonModules/{name}/{name}.mdo")),
                &format!("<CommonModule uuid=\"{name}\"><name>{name}</name></CommonModule>"),
            )
            .unwrap();
        }
        // Changing the number of parts preserves target identity.
        fs::write_text(
            head.join("П/src/CommonModules/Цель/Цель.mdo"),
            "<CommonModule uuid=\"00000000-0000-0000-0000-000000000003\"><name>Цель</name></CommonModule>",
        )
        .unwrap();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .args(["diff", "--no-history", "--no-cache", "--lsp-jobs", "1"])
            .arg("--repo")
            .arg(&head)
            .arg("--base-dir")
            .arg(&base)
            .arg("--out")
            .arg(dir.path().join("out"))
            .arg("--cache-dir")
            .arg(dir.path().join("cache"))
            .arg("--bsl-ls-jar")
            .arg(&jar)
            .output()
            .unwrap();
        assert!(
            matches!(output.status.code(), Some(0 | 74)),
            "{kind}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report =
            bsla_report::parse_report(&fs::read_text(dir.path().join("out/architecture.json")).unwrap())
                .unwrap();
        assert_eq!(report.head.unparsed, []);
        let diff = report.diff.as_ref().unwrap();
        assert_eq!(diff.methods_renamed.len(), usize::from(kind == "rename"));
        assert_eq!(diff.methods_moved.len(), if kind == "rename" { 0 } else { 2 });
        assert_eq!(diff.modules_split.len(), usize::from(kind == "split"));
        assert_eq!(diff.sites_added, [], "{kind}");
        assert_eq!(
            report
                .findings
                .iter()
                .filter(|f| f.rule == "architecture")
                .count(),
            0
        );
        assert_eq!(report.head_metrics.components.contract_violations.len(), 1);
        assert_eq!(
            report.head_metrics.components.contract_violations[0].sites,
            [SiteRef {
                file: format!("П/src/CommonModules/{}/Module.bsl", sources[0].0),
                line: 2
            }]
        );
    }
}
