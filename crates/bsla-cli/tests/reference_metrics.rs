#![allow(clippy::needless_update)]
#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Exercise reference metrics through EDT parsing, unified diff and rendering.
use bsla_core::*;
use std::{collections::BTreeMap, path::Path};

fn loop_repeated_fixture(side: &str) -> (Snapshot, Vec<UnboundCall>, Settings) {
    extract_root(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/diff-loop-repeated-part")
            .join(side),
    )
}

#[test]
fn seven_loop_positions_have_exact_counts_from_real_form_bsl() {
    let (snapshot, _, settings) = loop_repeated_fixture("head");
    let metrics = bsla_graph::metrics(&snapshot, &settings, &BTreeMap::new());
    let form = snapshot
        .modules
        .iter()
        .find(|m| m.kind == ModuleKind::FormModule)
        .unwrap();
    let metric = metrics.modules.iter().find(|m| m.module == form.key).unwrap();
    // The loop body and while condition repeat. The outer loop repeats the inner header, but its own for
    // header and subsequent code run only once.
    let expected: Vec<_> = [
        ("Коллекция", 2, 0),
        ("Граница", 7, 0),
        ("Начало", 12, 0),
        ("Тело", 17, 1),
        ("Условие", 22, 1),
        ("Вложенный", 27, 1),
        ("После", 32, 0),
    ]
    .into_iter()
    .map(|(method, line, in_loop)| ServerCalls {
        method: method.into(),
        line,
        sites: 1,
        in_loop,
        ..Default::default()
    })
    .collect();
    let mut expected = expected;
    expected.sort_by(|a, b| a.method.cmp(&b.method));
    assert_eq!(metric.server_calls, expected);
    assert_eq!(
        form.methods.iter().map(|m| m.loops.len()).collect::<Vec<_>>(),
        [1, 1, 1, 1, 1, 2, 1, 0]
    );
}

#[test]
fn server_rule_excludes_for_headers_but_reports_repeated_form_calls() {
    let (base, _, settings) = loop_repeated_fixture("base");
    let (head, unbound, _) = loop_repeated_fixture("head");
    let report = compare(base, head, &unbound, settings);
    let changed = &report.diff.as_ref().unwrap().methods_changed;
    assert_eq!(changed.len(), 7);
    let found = findings(&report);
    assert_eq!(found.len(), 3);
    let mut actual = found
        .iter()
        .map(|f| {
            assert_eq!(f.rule, "server-calls");
            assert_eq!((f.value, f.threshold), (Some(1), Some(10)));
            assert_eq!(f.sites.len(), 1);
            assert!(f.message.contains("in loops 1."));
            f.sites[0].line
        })
        .collect::<Vec<_>>();
    actual.sort();
    assert_eq!(actual, [18, 23, 28]);
}

#[test]
fn adopted_server_call_extension_method_and_external_method_are_both_counted() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reference-form-calls/head");
    let temporary = tempfile::tempdir().unwrap();
    copy_edt(&source, temporary.path());
    let common = temporary
        .path()
        .join("Рабочий/src/CommonModules/ВходВызовСервера/ВходВызовСервера.mdo");
    let metadata = fs::read_text(&common)
        .unwrap()
        .replace("<name>", "<objectBelonging>Adopted</objectBelonging><name>");
    fs::write_text(&common, &metadata).unwrap();
    let form = temporary
        .path()
        .join("Рабочий/src/DataProcessors/Экран/Forms/Форма/Module.bsl");
    fs::write_text(&form, "&НаКлиенте\nПроцедура Записать()\nВходВызовСервера.Передать();\nВходВызовСервера.ТекущаяДата();\nКонецПроцедуры\n").unwrap();
    for (enabled, expected) in [(true, 2), (false, 1)] {
        fs::write_text(
            &common,
            &metadata.replace(
                "<serverCall>true</serverCall>",
                &format!("<serverCall>{enabled}</serverCall>"),
            ),
        )
        .unwrap();
        let (snapshot, _, settings) = extract_root(temporary.path());
        assert_eq!(
            snapshot
                .modules
                .iter()
                .find(|m| m.name == "ВходВызовСервера")
                .unwrap()
                .belonging,
            Belonging::Adopted
        );
        let metrics = bsla_graph::metrics(&snapshot, &settings, &BTreeMap::new());
        let calls = &metrics
            .modules
            .iter()
            .find(|m| m.module.part() == Some("Form.Форма"))
            .unwrap()
            .server_calls;
        assert_eq!(
            calls,
            &vec![ServerCalls {
                method: "Записать".into(),
                line: 2,
                sites: expected,
                in_loop: 0
            }]
        );
    }
}

#[test]
fn implicit_form_server_method_counts_four_exchanges_and_exact_finding_sites() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reference-form-calls/head");
    let temporary = tempfile::tempdir().unwrap();
    copy_edt(&source, temporary.path());
    let form = temporary
        .path()
        .join("Рабочий/src/DataProcessors/Экран/Forms/Форма/Module.bsl");
    fs::write_text(&form, "&НаКлиенте\nПроцедура Кнопка()\nПересчитать(); Пересчитать(); Пересчитать(); Пересчитать();\nКонецПроцедуры\nПроцедура Пересчитать()\nКонецПроцедуры\n").unwrap();
    let (snapshot, unbound, settings) = extract_root(temporary.path());
    let report = compare(Snapshot::default(), snapshot, &unbound, settings);
    let form = report
        .head
        .modules
        .iter()
        .find(|m| m.kind == ModuleKind::FormModule)
        .unwrap();
    assert_eq!(form.methods[1].context, MethodContext::Unspecified);
    assert_eq!(
        report
            .head_metrics
            .modules
            .iter()
            .find(|m| m.module == form.key)
            .unwrap()
            .server_calls,
        vec![ServerCalls {
            method: "Кнопка".into(),
            line: 2,
            sites: 4,
            in_loop: 0
        }]
    );
    let found = findings(&report);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].rule, "server-calls");
    assert_eq!(
        found[0].sites,
        vec![
            SiteRef {
                file: form.path.clone(),
                line: 3
            };
            4
        ]
    );
}

#[test]
fn pass_through_summary_uses_export_names_across_compilation_branches() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reference-metrics/head");
    let temporary = tempfile::tempdir().unwrap();
    copy_edt(&source, temporary.path());
    let wrapper = temporary
        .path()
        .join("Рабочий/src/CommonModules/ПередачаВызовСервера/Module.bsl");
    for (branch_body, expected) in [
        ("Данные.ВыполнитьДействие();", 1),
        ("Если Истина Тогда Данные.ВыполнитьДействие(); КонецЕсли;", 0),
    ] {
        fs::write_text(&wrapper, &format!("#Если Сервер Тогда\nПроцедура Передать() Экспорт\nДанные.ВыполнитьДействие();\nКонецПроцедуры\n#Иначе\nПроцедура Передать() Экспорт\n{branch_body}\nКонецПроцедуры\n#КонецЕсли\nПроцедура Помощник()\nДанные.ВыполнитьДействие();\nКонецПроцедуры\n")).unwrap();
        let (snapshot, _, settings) = extract_root(temporary.path());
        let metrics = bsla_graph::metrics(&snapshot, &settings, &BTreeMap::new());
        let metric = metrics
            .modules
            .iter()
            .find(|m| m.module.owner() == "CommonModule.ПередачаВызовСервера")
            .unwrap();
        assert_eq!((metric.pass_through, metric.exports), (expected, 1));
        // Check the individual ranking denominator on the computed module entry because the family
        // budget can hide this ranking.
        let report = Report {
            head: Snapshot {
                modules: snapshot
                    .modules
                    .iter()
                    .filter(|m| m.key == metric.module)
                    .cloned()
                    .collect(),
                ..Default::default()
            },
            head_metrics: GraphMetrics {
                modules: vec![metric.clone()],
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(
            render(&report).contains(&format!("server entry points forwarding calls {expected}/1.")),
            "{}",
            render(&report)
        );
    }
}

fn fixture(side: &str) -> (Snapshot, Vec<UnboundCall>, Settings) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/diff-reference-metrics")
        .join(side);
    extract_root(&root)
}

fn extract_root(root: &Path) -> (Snapshot, Vec<UnboundCall>, Settings) {
    let settings = bsla_rules::load(root, None).unwrap().settings;
    let model = bsla_model::load(root, &settings);
    assert_eq!(model.unparsed, vec![]);
    let own = bsla_bsl::extract(root, &model, &settings);
    assert_eq!(own.unparsed, vec![]);
    (
        Snapshot {
            modules: own.modules,
            edges: own.edges,
            projects: model.projects,
            ..Default::default()
        },
        own.unbound_calls,
        settings,
    )
}
fn compare(base: Snapshot, head: Snapshot, unbound: &[UnboundCall], settings: Settings) -> Report {
    let bm = bsla_graph::metrics(&base, &settings, &BTreeMap::new());
    let hm = bsla_graph::metrics(&head, &settings, &BTreeMap::new());
    let diff = bsla_diff::diff(&base, &bm, &head, &hm, unbound);
    let e = bsla_rules::evaluate(&bsla_rules::RuleInput {
        head: &head,
        head_metrics: &hm,
        base: Some((&base, &bm)),
        diff: Some(&diff),
        settings: &settings,
        history: None,
        history_changed_modules: None,
    });
    let decision = bsla_rules::decide(&e.findings, RunMode::Warn);
    Report {
        schema_version: SCHEMA_VERSION.into(),
        mode: ReportMode::Diff,
        head,
        base: Some(base),
        head_metrics: hm,
        base_metrics: Some(bm),
        diff: Some(diff),
        findings: e.findings,
        checks: e.checks,
        settings: SettingsBlock {
            effective: settings,
            ..Default::default()
        },
        summary: Summary {
            exit_code: decision.code,
            exit_reason: decision.reason,
            ..Default::default()
        },
        ..Default::default()
    }
}
fn findings(r: &Report) -> Vec<&Finding> {
    r.findings
        .iter()
        .filter(|f| ["server-calls", "complexity-growth"].contains(&f.rule.as_str()))
        .collect()
}
fn render(r: &Report) -> String {
    bsla_report::render_comment(
        r,
        &bsla_report::CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    )
}
#[test]
fn conditional_second_declaration_drives_counts_growth_and_eleven_places_once() {
    let (base, _, settings) = fixture("base");
    let (head, unbound, _) = fixture("head");
    let mut report = compare(base, head, &unbound, settings);
    let diff = report.diff.as_ref().unwrap();
    assert_eq!(diff.methods_added, vec![]);
    assert_eq!(
        diff.methods_changed,
        vec![MethodChange {
            module: ModuleKey::new("Рабочий", "CommonModule.Обработчики", None),
            method: "Обработать".into(),
            base_module: ModuleKey::new("Рабочий", "CommonModule.Обработчики", None),
            base_method: "Обработать".into(),
            line: 7,
            base_line: 7,
            ..Default::default()
        }]
    );
    let metric = report
        .head_metrics
        .modules
        .iter()
        .find(|m| m.module.owner() == "CommonModule.Обработчики")
        .unwrap();
    assert_eq!(
        metric.server_calls,
        vec![
            ServerCalls {
                method: "Обработать".into(),
                line: 3,
                sites: 0,
                in_loop: 0,
                ..Default::default()
            },
            ServerCalls {
                method: "Обработать".into(),
                line: 7,
                sites: 11,
                in_loop: 0,
                ..Default::default()
            }
        ]
    );
    let calls = report.findings.iter().find(|f| f.rule == "server-calls").unwrap();
    assert_eq!(calls.sites.len(), 11);
    assert_eq!(calls.sites[0], calls.sites[1]);
    let growth = report
        .findings
        .iter()
        .find(|f| f.rule == "complexity-growth")
        .unwrap();
    assert_eq!((growth.base_value, growth.value), (Some(21), Some(22)));
    assert!(growth.message.contains("(line 7)"));
    assert_eq!(
        report
            .checks
            .iter()
            .filter(|c| ["server-calls", "complexity-growth"].contains(&c.id.as_str()))
            .count(),
        0
    );
    let json: serde_json::Value = serde_json::from_str(&bsla_report::render_json(&report)).unwrap();
    assert_eq!(
        json["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["rule"] == "server-calls")
            .unwrap()["sites"]
            .as_array()
            .unwrap()
            .len(),
        11
    );
    for level in [Level::Warn, Level::Block] {
        report
            .findings
            .iter_mut()
            .find(|f| f.rule == "server-calls")
            .unwrap()
            .level = level;
        let text = render(&report);
        assert!(!text.to_ascii_lowercase().contains("feature envy"));
        assert!(!text.to_ascii_lowercase().contains("depth"));
        let visible = text
            .lines()
            .filter(|l| {
                l.contains("line 71")
                    || l.contains("line 72")
                    || l.contains("line 73")
                    || l.contains("line 74")
                    || l.contains("line 75")
                    || l.contains("line 76")
                    || l.contains("line 77")
                    || l.contains("line 78")
                    || l.contains("line 79")
                    || l.contains("line 80")
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(visible.matches("`Обработчики`, line ").count(), 10, "{text}");
        assert_eq!(
            text.matches("and 1 more - see the full architecture map").count(),
            1,
            "{text}"
        );
    }
}
#[test]
fn added_second_conditional_declaration_does_not_accuse_first_or_new_complexity() {
    let (mut base, _, settings) = fixture("base");
    let (head, unbound, _) = fixture("head");
    let key = base
        .modules
        .iter()
        .find(|m| m.name == "Обработчики")
        .unwrap()
        .key
        .clone();
    base.modules
        .iter_mut()
        .find(|m| m.key == key)
        .unwrap()
        .methods
        .truncate(1);
    base.edges
        .retain(|e| e.from_module.as_ref() != Some(&key) || e.line < 7);
    let r = compare(base, head, &unbound, settings);
    assert_eq!(
        r.diff.as_ref().unwrap().methods_added,
        vec![MethodRef {
            module: key,
            method: "Обработать".into(),
            line: 7,
            ..Default::default()
        }]
    );
    assert_eq!(
        findings(&r).iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(),
        vec!["server-calls"]
    );
    assert!(findings(&r)[0].message.contains("(line 7)"));
}
#[test]
fn unchanged_old_debt_survives_module_rename_or_method_move_without_findings() {
    let (mut base, _, settings) = fixture("head");
    base.modules
        .iter_mut()
        .find(|m| m.name == "Обработчики")
        .unwrap()
        .methods
        .remove(0);
    let old = base.modules.iter().find(|m| m.name == "Обработчики").unwrap();
    for moved in [false, true] {
        let mut head = base.clone();
        let index = head.modules.iter().position(|m| m.key == old.key).unwrap();
        let mut target = old.clone();
        target.key = ModuleKey::new("Рабочий", "CommonModule.Перенесённый", None);
        target.owner = "CommonModule.Перенесённый".into();
        target.name = "Перенесённый".into();
        target.path = "Рабочий/src/CommonModules/Перенесённый/Module.bsl".into();
        if moved {
            target.uuid = None;
            target.methods = vec![head.modules[index].methods.remove(0)];
            head.modules.push(target.clone());
        } else {
            head.modules[index] = target.clone();
        }
        for e in &mut head.edges {
            if e.from_module.as_ref() == Some(&old.key) && (!moved || e.line >= 7) {
                e.from_module = Some(target.key.clone());
                e.file = target.path.clone();
            }
        }
        let r = compare(base.clone(), head, &[], settings.clone());
        if moved {
            assert_eq!(r.diff.as_ref().unwrap().methods_moved.len(), 1);
        } else {
            assert_eq!(r.diff.as_ref().unwrap().modules_renamed.len(), 1);
        }
        assert_eq!(findings(&r).len(), 0, "{moved}");
    }
}
#[test]
fn russian_loops_and_english_directives_have_exact_server_counts_from_lexer() {
    let (head, _, _) = fixture("head");
    let english = head.modules.iter().find(|m| m.name == "EnglishCaller").unwrap();
    assert_eq!(
        english
            .methods
            .iter()
            .map(|m| (&*m.name, m.context.clone()))
            .collect::<Vec<_>>(),
        vec![
            ("Run", MethodContext::Client),
            ("ServerStep", MethodContext::ServerNoContext),
            ("ClientStep", MethodContext::Client),
            ("ЦиклСОбращением", MethodContext::Client)
        ]
    );
    let key = english.key.clone();
    let mut report = compare(head.clone(), head, &[], Settings::default());
    let m = report
        .head_metrics
        .modules
        .iter_mut()
        .find(|m| m.module == key)
        .unwrap();
    assert_eq!(
        m.server_calls,
        vec![
            ServerCalls {
                method: "ClientStep".into(),
                line: 11,
                sites: 0,
                in_loop: 0,
                ..Default::default()
            },
            ServerCalls {
                method: "Run".into(),
                line: 2,
                sites: 1,
                in_loop: 0,
                ..Default::default()
            },
            ServerCalls {
                method: "ЦиклСОбращением".into(),
                line: 14,
                sites: 2,
                in_loop: 1,
                ..Default::default()
            }
        ]
    );
}

#[test]
#[ignore = "Requires a live BSL LS"]
fn live_query_reference_text_and_json() {
    let Some(jar) = std::env::var_os("BSL_LS_JAR") else {
        eprintln!("Skipped reference metrics query: BSL_LS_JAR is not set");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reference-metrics/head");
    for format in ["text", "json"] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .args([
                "query",
                "Обработчики.Обработать",
                "--depth",
                "0",
                "--format",
                format,
                "--no-history",
                "--lsp-jobs",
                "1",
                "--repo",
            ])
            .arg(&root)
            .arg("--cache-dir")
            .arg(dir.path().join("cache"))
            .arg("--out")
            .arg(dir.path().join(format))
            .arg("--bsl-ls-jar")
            .arg(&jar)
            .arg("--java")
            .arg(std::env::var_os("BSLA_TEST_JAVA").unwrap_or_else(|| "java".into()))
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        if format == "text" {
            assert!(
                stdout.contains("Depth (hops): 2. Chain: `Обработчики` → `ПередачаВызовСервера` → `Данные`."),
                "{stdout}"
            );
            assert!(stdout.contains("Share of wide commits: unavailable."));
            assert!(!stdout.contains("CommonModule."));
        } else {
            let value: serde_json::Value = serde_json::from_str(&stdout).unwrap();
            assert_eq!(value["query"]["roots"][0]["depth"], 0);
            assert_eq!(value["query"]["reference"][0]["depth"], 2);
            assert_eq!(value["query"]["reference"][0]["envy"][0]["sites"], 11);
            assert_eq!(
                value["query"]["reference"][0]["wide_commit_share"],
                serde_json::Value::Null
            );
        }
    }
    let form_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reference-form-calls/head");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
        .args(["analyze", "--no-history", "--lsp-jobs", "1", "--repo"])
        .arg(form_root)
        .arg("--cache-dir")
        .arg(dir.path().join("form-cache"))
        .arg("--out")
        .arg(dir.path().join("form"))
        .arg("--bsl-ls-jar")
        .arg(jar)
        .arg("--java")
        .arg(std::env::var_os("BSLA_TEST_JAVA").unwrap_or_else(|| "java".into()))
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report =
        bsla_report::parse_report(&fs::read_text(dir.path().join("form/architecture.json")).unwrap())
            .unwrap();
    let form = report
        .head_metrics
        .modules
        .iter()
        .find(|m| m.module == ModuleKey::new("Рабочий", "DataProcessor.Экран", Some("Form.Форма")))
        .unwrap();
    assert_eq!(
        form.server_calls,
        vec![
            ServerCalls {
                method: "Клиентский".into(),
                line: 17,
                sites: 0,
                in_loop: 0,
                ..Default::default()
            },
            ServerCalls {
                method: "Открыть".into(),
                line: 2,
                sites: 4,
                in_loop: 0,
                ..Default::default()
            },
            ServerCalls {
                method: "Повторить".into(),
                line: 20,
                sites: 2,
                in_loop: 1,
                ..Default::default()
            },
        ]
    );
}

fn reference_fixture() -> (Snapshot, Settings) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reference-metrics/head");
    let settings = bsla_rules::load(&root, None).unwrap().settings;
    let model = bsla_model::load(&root, &settings);
    assert_eq!(model.unparsed, vec![]);
    let own = bsla_bsl::extract(&root, &model, &settings);
    assert_eq!(own.unparsed, vec![]);
    (
        Snapshot {
            modules: own.modules,
            edges: own.edges,
            projects: model.projects,
            ..Default::default()
        },
        settings,
    )
}

#[test]
fn edt_reference_classification_respects_branches_forms_shared_lines_and_multiline_headers() {
    let (head, settings) = reference_fixture();
    let report = compare(Snapshot::default(), head, &[], settings);
    let module = report
        .head
        .modules
        .iter()
        .find(|m| m.name == "УсловныеКонтексты")
        .unwrap();
    let metric = report
        .head_metrics
        .modules
        .iter()
        .find(|m| m.module == module.key)
        .unwrap();
    assert_eq!(
        metric
            .server_calls
            .iter()
            .map(|c| (c.method.as_str(), c.sites))
            .collect::<Vec<_>>(),
        vec![
            ("ВтораяВетка", 4),
            ("КлиентСтрока", 1),
            ("Менеджер", 0),
            ("ПерваяВетка", 0),
            ("Шаг", 0)
        ]
    );
    let found: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule == "server-calls" && f.module.as_ref() == Some(&module.key))
        .collect();
    assert_eq!(found.len(), 1);
    assert!(found[0].message.contains("ВтораяВетка"));
    assert_eq!(
        found[0].sites,
        vec![
            SiteRef {
                file: module.path.clone(),
                line: 12
            };
            4
        ]
    );
    let candidate = report
        .head_metrics
        .modules
        .iter()
        .find(|m| m.module.owner() == "CommonModule.Кандидат")
        .unwrap();
    assert_eq!(
        candidate.envy,
        vec![Envy {
            method: "Обработать".into(),
            line: 1,
            target: ModuleKey::new("Рабочий", "CommonModule.Данные", None),
            sites: 6,
            internal_sites: 1,
            ..Default::default()
        }]
    );
    assert_eq!(
        report
            .head_metrics
            .modules
            .iter()
            .find(|m| m.module.owner() == "CommonModule.ПараКлиент")
            .unwrap()
            .envy,
        vec![]
    );
    let wrapper = report
        .head
        .modules
        .iter()
        .find(|m| m.name == "ПараВызовСервера")
        .unwrap();
    assert_eq!(wrapper.methods[0].header_end_line, 2);
    assert_eq!(
        report
            .head_metrics
            .modules
            .iter()
            .find(|m| m.module == wrapper.key)
            .unwrap()
            .pass_through,
        1
    );
}

fn copy_edt(source: &Path, target: &Path) {
    let mut entries: Vec<_> = std::fs::read_dir(source)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for entry in entries {
        let destination = target.join(entry.file_name().unwrap());
        if entry.is_dir() {
            copy_edt(&entry, &destination);
        } else {
            fs::write_text(&destination, &fs::read_text(&entry).unwrap()).unwrap();
        }
    }
}

#[test]
fn method_rename_and_move_of_second_conditional_declaration_keep_old_debt_silent() {
    let (base, _, settings) = fixture("head");
    let fixture_root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-reference-metrics/head");
    for moved in [false, true] {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        copy_edt(&fixture_root, root);
        let handlers = root.join("Рабочий/src/CommonModules/Обработчики/Module.bsl");
        let source = fs::read_text(&handlers).unwrap();
        let second = source.rfind("Процедура Обработать").unwrap();
        if moved {
            let start = source[..second].rfind("&НаКлиенте").unwrap();
            let end = source.rfind("#КонецЕсли").unwrap();
            let receiver = root.join("Рабочий/src/CommonModules/Получатель");
            fs::write_text(receiver.join("Module.bsl"), &source[start..end]).unwrap();
            fs::write_text(&handlers, &format!("{}{}", &source[..start], &source[end..])).unwrap();
            let metadata = fs::read_text(root.join("Рабочий/src/CommonModules/Обработчики/Обработчики.mdo"))
                .unwrap()
                .replace("Обработчики", "Получатель");
            let uuid_start = metadata.find("uuid=\"").unwrap() + 6;
            let uuid_end = uuid_start + metadata[uuid_start..].find('"').unwrap();
            let metadata = format!(
                "{}26dce000-0000-4000-8000-000000000005{}",
                &metadata[..uuid_start],
                &metadata[uuid_end..]
            );
            fs::write_text(receiver.join("Получатель.mdo"), &metadata).unwrap();
            let configuration = root.join("Рабочий/src/Configuration/Configuration.mdo");
            let metadata = fs::read_text(&configuration).unwrap().replace(
                "</mdclass:Configuration>",
                "<commonModules>CommonModule.Получатель</commonModules>\n</mdclass:Configuration>",
            );
            fs::write_text(configuration, &metadata).unwrap();
        } else {
            fs::write_text(
                &handlers,
                &format!(
                    "{}{}",
                    &source[..second],
                    source[second..].replacen("Обработать", "ДругоеИмя", 1)
                ),
            )
            .unwrap();
        }
        let (head, unbound, _) = extract_root(root);
        assert_eq!(
            head.modules
                .iter()
                .find(|m| m.name == "Обработчики")
                .unwrap()
                .methods
                .iter()
                .filter(|m| m.name == "Обработать")
                .count(),
            1
        );
        let report = compare(base.clone(), head, &unbound, settings.clone());
        assert_eq!(report.diff.as_ref().unwrap().methods_added, vec![]);
        assert_eq!(report.diff.as_ref().unwrap().methods_changed, vec![]);
        assert_eq!(
            report.diff.as_ref().unwrap().methods_moved.len(),
            usize::from(moved)
        );
        assert_eq!(findings(&report).len(), 0, "move {moved}");
    }
}

#[test]
fn sites_for_same_line_declarations_belong_to_the_named_method() {
    let temporary = tempfile::tempdir().unwrap();
    let fixture_root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-reference-metrics/head");
    copy_edt(&fixture_root, temporary.path());
    fs::write_text(temporary.path().join("Рабочий/src/CommonModules/Обработчики/Module.bsl"),
        "&НаКлиенте\nПроцедура Первый() КонецПроцедуры &НаКлиенте Процедура Второй()\n    ОбменВызовСервера.Передать();\n    ОбменВызовСервера.Передать();\n    ОбменВызовСервера.Передать();\n    ОбменВызовСервера.Передать();\nКонецПроцедуры\n").unwrap();
    let (head, unbound, settings) = extract_root(temporary.path());
    let module = head.modules.iter().find(|m| m.name == "Обработчики").unwrap();
    assert_eq!(
        module
            .methods
            .iter()
            .map(|m| (m.name.as_str(), m.name_line))
            .collect::<Vec<_>>(),
        vec![("Первый", 2), ("Второй", 2)]
    );
    let path = module.path.clone();
    let key = module.key.clone();
    let report = compare(Snapshot::default(), head, &unbound, settings);
    let found: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule == "server-calls" && f.module.as_ref() == Some(&key))
        .collect();
    assert_eq!(found.len(), 1);
    assert!(found[0].message.contains("Второй"));
    assert_eq!(
        found[0].sites,
        (3..=6)
            .map(|line| SiteRef {
                file: path.clone(),
                line
            })
            .collect::<Vec<_>>()
    );
}
