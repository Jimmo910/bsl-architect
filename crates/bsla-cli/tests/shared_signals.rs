#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bsla_core::*;
use bsla_rules::{Evaluation, RuleInput, evaluate};

fn module(name: &str, text: &str, server_call: bool) -> Module {
    let syntax = bsla_bsl::parse_module(text, &bsla_bsl::lex(text));
    assert_eq!(syntax.errors, vec![]);
    Module {
        key: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
        project: "Рабочий".into(),
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        kind: ModuleKind::CommonModule,
        path: format!("Рабочий/{name}.bsl"),
        methods: syntax.methods.into_iter().map(|m| m.method).collect(),
        lines: text.lines().count() as u32,
        common: Some(CommonModuleProps {
            server_call,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn snapshot(modules: Vec<Module>) -> Snapshot {
    Snapshot {
        modules,
        ..Default::default()
    }
}

fn run(base: &Snapshot, head: &Snapshot, settings: &Settings) -> (Evaluation, DiffResult) {
    let matched = bsla_diff::match_revisions(base, head, &[]);
    let bm = bsla_graph::metrics(base, settings, &bsla_diff::split_topic_hints(&matched));
    let hm = bsla_graph::metrics(head, settings, &bsla_diff::split_topic_hints_head(&matched, head));
    let diff = bsla_diff::diff_with_match(&matched, base, &bm, head, &hm, &[]);
    let evaluation = evaluate(&RuleInput {
        head,
        head_metrics: &hm,
        base: Some((base, &bm)),
        diff: Some(&diff),
        settings,
        history: None,
        history_changed_modules: None,
    });
    (evaluation, diff)
}

fn settings(rule: &str) -> Settings {
    Settings {
        rules: [(rule.into(), RuleLevel::Warn)].into(),
        ..Default::default()
    }
}

fn findings(e: &Evaluation, rule: &str) -> Vec<Finding> {
    e.findings.iter().filter(|f| f.rule == rule).cloned().collect()
}

#[test]
fn server_api_counts_export_names_and_addresses_the_first_export() {
    let branch = |first: &str, second: &str| {
        format!(
            "#Если Сервер Тогда\nПроцедура Итог() {first}\nКонецПроцедуры\n#Иначе\nПроцедура Итог() {second}\nКонецПроцедуры\n#КонецЕсли\n"
        )
    };
    for (old_first, old_second, new_first, new_second, expected) in [
        ("Экспорт", "", "Экспорт", "", vec![]),
        ("Экспорт", "", "Экспорт", "Экспорт", vec![]),
        ("Экспорт", "", "", "Экспорт", vec![]),
        ("", "", "", "Экспорт", vec![5]),
    ] {
        let base = snapshot(vec![module("Сервер", &branch(old_first, old_second), true)]);
        let head = snapshot(vec![module("Сервер", &branch(new_first, new_second), true)]);
        let (e, _) = run(&base, &head, &settings("server-api"));
        assert_eq!(
            findings(&e, "server-api")
                .iter()
                .flat_map(|f| &f.sites)
                .map(|s| s.line)
                .collect::<Vec<_>>(),
            expected
        );
    }
    let base = snapshot(vec![module(
        "Сервер",
        "#Если Сервер Тогда\nПроцедура Итог() Экспорт\nКонецПроцедуры\n#КонецЕсли\n",
        true,
    )]);
    let head = snapshot(vec![module("Сервер", &branch("Экспорт", ""), true)]);
    assert_eq!(
        findings(&run(&base, &head, &settings("server-api")).0, "server-api"),
        vec![]
    );
}

#[test]
fn server_api_moves_and_module_flag() {
    let text = "Функция ОстатокТовара(Товар) Экспорт\nВозврат 0;\nКонецФункции\n";
    for (old_server, expected) in [(false, 1), (true, 0)] {
        let base = snapshot(vec![
            module("ПродажиСервер", text, old_server),
            module("ПродажиВызовСервера", "", true),
        ]);
        let head = snapshot(vec![
            module("ПродажиСервер", "", old_server),
            module("ПродажиВызовСервера", text, true),
        ]);
        let (e, diff) = run(&base, &head, &settings("server-api"));
        assert_eq!(diff.methods_moved.len(), 1);
        assert_eq!(
            findings(&e, "server-api").len(),
            expected,
            "base server_call: {old_server}"
        );
    }
    let base = snapshot(vec![module("Сервер", text, false)]);
    let head = snapshot(vec![module("Сервер", text, true)]);
    let e = run(&base, &head, &settings("server-api")).0;
    let found = findings(&e, "server-api");
    assert_eq!(found.len(), 1);
    assert!(found[0].message.contains("Server call"));
    assert!(found[0].message.contains('1'));
    let mut base = head.clone();
    base.modules[0].uuid = Some("модуль".into());
    let mut renamed = module("НовоеИмя", text, true);
    renamed.uuid = Some("модуль".into());
    assert_eq!(
        findings(
            &run(&base, &snapshot(vec![renamed]), &settings("server-api")).0,
            "server-api"
        ),
        vec![]
    );
}

fn regions(names: &[&str]) -> String {
    format!(
        "#Область ПрограммныйИнтерфейс\n{}#КонецОбласти\n",
        names
            .iter()
            .map(|name| format!(
                "#Область {name}\nПроцедура {name}() Экспорт\nКонецПроцедуры\n#КонецОбласти\n"
            ))
            .collect::<String>()
    )
}

#[test]
fn topics_donor_keeps_fewer_regions_under_split_and_settings() {
    let base = snapshot(vec![module(
        "Донор",
        &regions(&["Продажи", "Склад", "Печать", "Отчеты"]),
        false,
    )]);
    let head = snapshot(vec![
        module("Донор", &regions(&["Продажи", "Склад"]), false),
        module("Печать", &regions(&["Печать"]), false),
        module("Отчеты", &regions(&["Отчеты"]), false),
    ]);
    for configured in [false, true] {
        let mut config = settings("topics");
        if configured {
            config.topics.push(TopicRule {
                name: "Настройка".into(),
                modules: vec!["Донор".into()],
                methods: vec!["Печать".into()],
            });
        }
        let (e, diff) = run(&base, &head, &config);
        assert_eq!(diff.modules_split.len(), 1);
        assert_eq!(findings(&e, "topics"), vec![], "settings: {configured}");
    }
}

#[test]
fn topics_lcom4_is_not_a_region_count() {
    let base = snapshot(vec![module(
        "Сервис",
        "Процедура Продажи() Экспорт\nКонецПроцедуры\nПроцедура Склад() Экспорт\nКонецПроцедуры\n",
        false,
    )]);
    let head = snapshot(vec![module("Сервис", &regions(&["Продажи", "Склад"]), false)]);
    let (e, _) = run(&base, &head, &settings("topics"));
    let found = findings(&e, "topics");
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].base_value, found[0].value), (Some(0), Some(2)));
}

#[test]
fn usage_moved_exports_do_not_expand_an_interface() {
    let a = "Процедура Продажи() Экспорт\nКонецПроцедуры\n";
    let b = "Процедура Склад() Экспорт\nКонецПроцедуры\n";
    let base = snapshot(vec![module("Донор", &format!("{a}{b}"), false)]);
    let head = snapshot(vec![module("Новый", &format!("{a}{b}"), false)]);
    let mut config = settings("export-usage");
    config.usage.min_exports = 2;
    config.usage.min_callers = 2;
    let bm = bsla_graph::metrics(&base, &config, &Default::default());
    let mut hm = bsla_graph::metrics(&head, &config, &Default::default());
    hm.modules[0].ca_files = 2;
    hm.modules[0].caller_groups = ["Продажи", "Склад"]
        .into_iter()
        .map(|m| CallerGroup {
            methods: vec![m.into()],
            ..Default::default()
        })
        .collect();
    let diff = bsla_diff::diff(&base, &bm, &head, &hm, &[]);
    assert_eq!(diff.methods_moved.len(), 2);
    let e = evaluate(&RuleInput {
        head: &head,
        head_metrics: &hm,
        base: Some((&base, &bm)),
        diff: Some(&diff),
        settings: &config,
        history: None,
        history_changed_modules: None,
    });
    assert_eq!(findings(&e, "export-usage"), vec![]);
}

#[test]
fn god_module_ignores_split_only_coupling_growth() {
    let caller = module("Перегруженный", "", false);
    let donor = module("Донор", "", false);
    let a = module("ПерваяЧасть", "", false);
    let b = module("ВтораяЧасть", "", false);
    let base = snapshot(vec![caller.clone(), donor.clone()]);
    let head = snapshot(vec![caller.clone(), a.clone(), b.clone()]);
    let old = ModuleMetrics {
        module: caller.key.clone(),
        lines: 1200,
        exports: 20,
        lcom4: 5,
        ce: 4,
        god: true,
        callees: vec![CalleeUsage {
            module: donor.key.clone(),
            sites: 1,
        }],
        ..Default::default()
    };
    let new = ModuleMetrics {
        ce: 5,
        callees: vec![
            CalleeUsage {
                module: a.key.clone(),
                sites: 1,
            },
            CalleeUsage {
                module: b.key.clone(),
                sites: 1,
            },
        ],
        ..old.clone()
    };
    let bm = GraphMetrics {
        modules: vec![old],
        ..Default::default()
    };
    let hm = GraphMetrics {
        modules: vec![new],
        ..Default::default()
    };
    let diff = DiffResult {
        modules_split: vec![Split {
            from: donor.key,
            into: vec![a.key, b.key],
            methods: 2,
        }],
        ..Default::default()
    };
    let config = settings("god-module");
    let e = evaluate(&RuleInput {
        head: &head,
        head_metrics: &hm,
        base: Some((&base, &bm)),
        diff: Some(&diff),
        settings: &config,
        history: None,
        history_changed_modules: None,
    });
    assert_eq!(findings(&e, "god-module"), vec![]);
    assert_eq!(
        e.checks
            .iter()
            .filter(|c| c.id == "god-module")
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        ["No new overloaded modules."]
    );
}

#[test]
fn sdp_new_edge_without_new_sites_is_not_a_new_dependency() {
    let a = module("Устойчивый", "", false);
    let b = module("Изменчивый", "", false);
    let head = snapshot(vec![a.clone(), b.clone()]);
    let hm = GraphMetrics {
        modules: vec![
            ModuleMetrics {
                module: a.key.clone(),
                ce: 1,
                ca_files: 9,
                instability: Some(0.1),
                ..Default::default()
            },
            ModuleMetrics {
                module: b.key.clone(),
                ce: 8,
                ca_files: 2,
                instability: Some(0.8),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let diff = DiffResult {
        edges_added: vec![ModuleEdgeDelta {
            from: a.key,
            to: b.key,
            sites: 1,
        }],
        ..Default::default()
    };
    let config = settings("sdp");
    let e = evaluate(&RuleInput {
        head: &head,
        head_metrics: &hm,
        base: Some((&head, &hm)),
        diff: Some(&diff),
        settings: &config,
        history: None,
        history_changed_modules: None,
    });
    assert_eq!(findings(&e, "sdp"), vec![]);
}

fn measured_god(module: &Module) -> ModuleMetrics {
    ModuleMetrics {
        module: module.key.clone(),
        lines: 1200,
        exports: 20,
        lcom4: 5,
        ce: 4,
        god: true,
        ..Default::default()
    }
}

fn evaluate_metrics(
    base: &Snapshot,
    bm: &GraphMetrics,
    head: &Snapshot,
    hm: &GraphMetrics,
    diff: &DiffResult,
    config: &Settings,
) -> Evaluation {
    evaluate(&RuleInput {
        head,
        head_metrics: hm,
        base: Some((base, bm)),
        diff: Some(diff),
        settings: config,
        history: None,
        history_changed_modules: None,
    })
}

#[test]
fn god_module_test_growth_inherited_parts_and_new_values() {
    let mut caller = module("Большой", "", false);
    let config = settings("god-module");
    for test in [false, true] {
        caller.role = if test {
            ProjectRole::Test
        } else {
            ProjectRole::Production
        };
        let snapshot = snapshot(vec![caller.clone()]);
        let old = measured_god(&caller);
        let bm = GraphMetrics {
            modules: vec![old.clone()],
            ..Default::default()
        };
        let hm = GraphMetrics {
            // Line growth starts at one tenth of the threshold, or 100 lines.
            modules: vec![ModuleMetrics { lines: 1300, ..old }],
            ..Default::default()
        };
        let e = evaluate_metrics(&snapshot, &bm, &snapshot, &hm, &DiffResult::default(), &config);
        assert_eq!(findings(&e, "god-module").len(), usize::from(!test));
        assert_eq!(
            e.checks.iter().filter(|c| c.id == "god-module").count(),
            usize::from(test)
        );
    }
    caller.role = ProjectRole::Production;
    let part = module("Часть", "", false);
    let other = module("ДругаяЧасть", "", false);
    let base = snapshot(vec![caller.clone()]);
    let head = snapshot(vec![part.clone(), other.clone()]);
    let bm = GraphMetrics {
        modules: vec![measured_god(&caller)],
        ..Default::default()
    };
    let hm = GraphMetrics {
        modules: vec![measured_god(&part)],
        ..Default::default()
    };
    let diff = DiffResult {
        modules_split: vec![Split {
            from: caller.key,
            into: vec![part.key, other.key],
            methods: 2,
        }],
        ..Default::default()
    };
    assert_eq!(
        findings(
            &evaluate_metrics(&base, &bm, &head, &hm, &diff, &config),
            "god-module"
        ),
        vec![]
    );
    let e = evaluate_metrics(
        &snapshot(vec![]),
        &GraphMetrics::default(),
        &head,
        &hm,
        &DiffResult::default(),
        &config,
    );
    let found = findings(&e, "god-module");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "new module is already overloaded");
    assert_eq!(
        found[0].message,
        "New module `Часть` is overloaded: lines 1200, exports 20, Cohesion 5, Outgoing coupling 4. All four metrics reached their thresholds."
    );
}

#[test]
fn god_module_self_split_and_mixed_growth() {
    let retained = "Процедура Продажи() Экспорт\nСообщить(1);\nКонецПроцедуры\n";
    let extracted = "Процедура Печать() Экспорт\nСообщить(2);\nКонецПроцедуры\n";
    let donor = module("Донор", &format!("{retained}{extracted}"), false);
    let part = module("Часть", extracted, false);
    let stranger = module("НоваяЗависимость", "", false);
    let base = snapshot(vec![donor.clone()]);
    let head = snapshot(vec![
        module("Донор", retained, false),
        part.clone(),
        stranger.clone(),
    ]);
    let old = measured_god(&donor);
    let bm = GraphMetrics {
        modules: vec![old.clone()],
        ..Default::default()
    };
    let (_, diff) = run(&base, &head, &settings("god-module"));
    assert_eq!(diff.methods_moved.len(), 1);
    for (mixed, expected) in [(false, 0), (true, 1)] {
        let mut new = ModuleMetrics {
            lines: 1100,
            exports: 20,
            ce: 5,
            callees: vec![CalleeUsage {
                module: part.key.clone(),
                sites: 1,
            }],
            ..old.clone()
        };
        if mixed {
            new.callees.push(CalleeUsage {
                module: stranger.key.clone(),
                sites: 1,
            });
        }
        let hm = GraphMetrics {
            modules: vec![new],
            ..Default::default()
        };
        // Outgoing coupling growth requires a new dependency with a new call site targeting another
        // module.
        let mut diff = diff.clone();
        if mixed {
            diff.sites_added.push(Edge {
                kind: EdgeKind::Call,
                from_module: Some(donor.key.clone()),
                to: Target::Internal {
                    module: stranger.key.clone(),
                    method: "Запуск".into(),
                },
                ..Default::default()
            });
        }
        assert_eq!(
            findings(
                &evaluate_metrics(&base, &bm, &head, &hm, &diff, &settings("god-module")),
                "god-module"
            )
            .len(),
            expected
        );
    }
}

#[test]
fn usage_split_destinations_include_retained_donor_and_exact_project_keys() {
    let text = |name| format!("Процедура {name}() Экспорт\nКонецПроцедуры\n");
    let donor = module(
        "Донор",
        &format!("{}{}{}", text("Продажи"), text("Склад"), text("Печать")),
        false,
    );
    let retained = module("Донор", &text("Продажи"), false);
    let first = module("Сервис", &text("Склад"), false);
    let mut second = module("Сервис", &text("Печать"), false);
    second.project = "Другой".into();
    second.key = ModuleKey::new("Другой", &second.owner, None);
    let base = snapshot(vec![donor.clone()]);
    let head = snapshot(vec![retained, first.clone(), second.clone()]);
    let config = settings("export-usage");
    let matched = bsla_diff::match_revisions(&base, &head, &[]);
    let mut bm = bsla_graph::metrics(&base, &config, &bsla_diff::split_topic_hints(&matched));
    let hm = bsla_graph::metrics(&head, &config, &Default::default());
    bm.modules[0].caller_groups = ["Продажи", "Склад", "Печать"]
        .into_iter()
        .map(|method| CallerGroup {
            methods: vec![method.into()],
            ..Default::default()
        })
        .collect();
    // The displayed markup deliberately omits move destinations.
    bm.modules[0].topic_source = TopicSource::Settings;
    bm.modules[0].topics.clear();
    let diff = bsla_diff::diff_with_match(&matched, &base, &bm, &head, &hm, &[]);
    assert_eq!(diff.modules_split.len(), 1);
    let found = findings(
        &evaluate_metrics(&base, &bm, &head, &hm, &diff, &config),
        "export-usage",
    );
    assert_eq!(found.len(), 1);
    assert!(
        found[0]
            .message
            .contains("part 1 → `Донор`; part 2 → `Рабочий: Сервис`; part 3 → `Другой: Сервис`"),
        "{}",
        found[0].message
    );
    assert!(found[0].message.contains("split into 2 modules."));
}

#[test]
fn server_api_changed_move_from_non_server_and_flag_counts_unique_exports_once() {
    let original = "Функция ОстатокТовара(Товар) Экспорт\nВозврат 0;\nКонецФункции\n";
    let changed = original.replace("Возврат 0", "Возврат 1");
    let base = snapshot(vec![module("Донор", original, false), module("Сервер", "", true)]);
    let head = snapshot(vec![module("Сервер", &changed, true)]);
    let (e, diff) = run(&base, &head, &settings("server-api"));
    assert_eq!(diff.methods_moved.len(), 1);
    assert_eq!(findings(&e, "server-api").len(), 1);
    let branch = format!("#Если Сервер Тогда\n{original}#Иначе\n{original}#КонецЕсли\n");
    let base = snapshot(vec![module("Сервер", &branch, false)]);
    let head = snapshot(vec![module("Сервер", &branch, true)]);
    let found = findings(&run(&base, &head, &settings("server-api")).0, "server-api");
    assert_eq!(found.len(), 1);
    assert!(found[0].message.contains("available to clients: 1."));
    assert_eq!(found[0].sites, vec![]);
}

fn site(from: &Module, to: &Module, index: u32) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Own,
        from_module: Some(from.key.clone()),
        from_method: None,
        from_object: None,
        to: Target::Internal {
            module: to.key.clone(),
            method: "Запуск".into(),
        },
        file: from.path.clone(),
        line: index / 2 + 1,
        col: index % 2 * 20,
        method_line: index / 2 + 1,
        method_col: index % 2 * 20,
        method_end_col: index % 2 * 20 + 6,
    }
}

#[test]
fn sdp_keeps_eleven_json_sites_and_renders_ten_once() {
    let from = module("Устойчивый", "", false);
    let to = module("Изменчивый", "", false);
    let head = snapshot(vec![from.clone(), to.clone()]);
    let hm = GraphMetrics {
        modules: vec![
            ModuleMetrics {
                module: from.key.clone(),
                ce: 1,
                ca_files: 9,
                instability: Some(0.1),
                ..Default::default()
            },
            ModuleMetrics {
                module: to.key.clone(),
                ce: 8,
                ca_files: 2,
                instability: Some(0.8),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let diff = DiffResult {
        edges_added: vec![ModuleEdgeDelta {
            from: from.key.clone(),
            to: to.key.clone(),
            sites: 11,
        }],
        sites_added: (0..11).map(|index| site(&from, &to, index)).collect(),
        ..Default::default()
    };
    let config = settings("sdp");
    let e = evaluate_metrics(&head, &hm, &head, &hm, &diff, &config);
    let found = findings(&e, "sdp");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].sites.len(), 11);
    assert_eq!(found[0].sites.iter().filter(|s| s.line == 1).count(), 2);
    assert!(!found[0].message.contains("line"));
    let report = Report {
        schema_version: SCHEMA_VERSION.into(),
        mode: ReportMode::Diff,
        head: head.clone(),
        head_metrics: hm.clone(),
        base: Some(head),
        base_metrics: Some(hm),
        diff: Some(diff),
        findings: e.findings,
        checks: e.checks,
        ..Default::default()
    };
    let value: serde_json::Value = serde_json::from_str(&bsla_report::render_json(&report)).unwrap();
    assert_eq!(value["findings"][0]["sites"].as_array().unwrap().len(), 11);
    let comment = bsla_report::render_comment(
        &report,
        &bsla_report::CommentOptions {
            artifacts_url: None,
            max_chars: 30000,
        },
    );
    assert_eq!(comment.matches("`Устойчивый`, line").count(), 10, "{comment}");
    assert_eq!(
        comment
            .matches("and 1 more - see the full architecture map")
            .count(),
        1,
        "{comment}"
    );
}

#[test]
fn usage_text_agrees_with_five_groups() {
    let body = |names: &[&str]| {
        names
            .iter()
            .map(|name| format!("Процедура {name}() Экспорт\nКонецПроцедуры\n"))
            .collect::<String>()
    };
    let base = snapshot(vec![module("Сервис", &body(&["А", "Б", "В", "Г"]), false)]);
    let head = snapshot(vec![module("Сервис", &body(&["А", "Б", "В", "Г", "Д"]), false)]);
    let mut config = settings("export-usage");
    config.usage.min_exports = 1;
    config.usage.min_callers = 1;
    let bm = bsla_graph::metrics(&base, &config, &Default::default());
    let mut hm = bsla_graph::metrics(&head, &config, &Default::default());
    hm.modules[0].ca_files = 5;
    hm.modules[0].caller_groups = ["А", "Б", "В", "Г", "Д"]
        .into_iter()
        .map(|method| CallerGroup {
            methods: vec![method.into()],
            ..Default::default()
        })
        .collect();
    let diff = bsla_diff::diff(&base, &bm, &head, &hm, &[]);
    assert_eq!(diff.methods_added.len(), 1);
    let found = findings(
        &evaluate_metrics(&base, &bm, &head, &hm, &diff, &config),
        "export-usage",
    );
    assert_eq!(found.len(), 1);
    assert!(
        found[0].message.contains("Production callers use 5 parts:"),
        "{}",
        found[0].message
    );
}

#[test]
fn server_api_keeps_method_identity_when_declarations_share_a_line() {
    let original = "Процедура Прежний() Экспорт КонецПроцедуры";
    let private = format!("{original} Процедура Добавленный() КонецПроцедуры");
    let public = format!("{original} Процедура Добавленный() Экспорт КонецПроцедуры");
    for (old, text, expected) in [
        (original.to_owned(), private.clone(), vec![]),
        (original.to_owned(), public.clone(), vec!["Добавленный"]),
        (private, public, vec!["Добавленный"]),
    ] {
        let base = snapshot(vec![module("Сервер", &old, true)]);
        let head = snapshot(vec![module("Сервер", &text, true)]);
        assert_eq!(
            head.modules[0]
                .methods
                .iter()
                .map(|m| m.name_line)
                .collect::<Vec<_>>(),
            [1, 1]
        );
        let found = findings(&run(&base, &head, &settings("server-api")).0, "server-api");
        assert_eq!(found.len(), expected.len(), "{found:?}");
        for name in expected {
            assert!(found[0].message.contains(&format!("`Сервер.{name}`")));
            assert_eq!(
                found[0].sites,
                [SiteRef {
                    file: "Рабочий/Сервер.bsl".into(),
                    line: 1
                }]
            );
        }
    }
}

#[test]
fn unchanged_module_rename_preserves_signal_debts_without_new_findings() {
    let config = Settings {
        rules: ["topics", "sdp", "export-usage", "god-module", "server-api"]
            .into_iter()
            .map(|rule| (rule.into(), RuleLevel::Warn))
            .collect(),
        thresholds: Thresholds {
            god_lines: 1,
            god_exports: 2,
            god_cohesion: 2,
            god_ce: 1,
            ..Default::default()
        },
        usage: UsageSettings {
            min_exports: 2,
            min_callers: 2,
            ..Default::default()
        },
        ..Default::default()
    };
    let leaf_a = module(
        "ПервыйЛист",
        "Процедура Работа() Экспорт\nКонецПроцедуры\n",
        false,
    );
    let leaf_b = module(
        "ВторойЛист",
        "Процедура Работа() Экспорт\nКонецПроцедуры\n",
        false,
    );
    let unstable = module(
        "Нестабильный",
        "Процедура Работа() Экспорт\nПервыйЛист.Работа();\nВторойЛист.Работа();\nКонецПроцедуры\n",
        false,
    );
    let link = |from: &Module, to: &Module, method: &str, line: u32, from_method: Option<&str>| {
        let mut edge = site(from, to, (line - 1) * 2);
        edge.from_method = from_method.map(str::to_owned);
        edge.to = Target::Internal {
            module: to.key.clone(),
            method: method.into(),
        };
        edge.method_col = to.name.encode_utf16().count() as u32 + 1;
        edge.method_end_col = edge.method_col + method.encode_utf16().count() as u32;
        edge
    };
    let revision = |name: &str| {
        let mut service = module(
            name,
            &format!(
                "{}Нестабильный.Работа();\n",
                regions(&["Продажи", "Склад", "Печать"])
            ),
            true,
        );
        service.uuid = Some("11111111-1111-1111-1111-111111111111".into());
        service.has_body = true;
        let caller_a = module(
            "ПервыйВызывающий",
            &format!("Процедура Запуск()\n{name}.Продажи();\nКонецПроцедуры\n"),
            false,
        );
        let caller_b = module(
            "ВторойВызывающий",
            &format!("Процедура Запуск()\n{name}.Склад();\nКонецПроцедуры\n"),
            false,
        );
        let edges = vec![
            link(&caller_a, &service, "Продажи", 2, Some("Запуск")),
            link(&caller_b, &service, "Склад", 2, Some("Запуск")),
            link(&service, &unstable, "Работа", service.lines, None),
            link(&unstable, &leaf_a, "Работа", 2, Some("Работа")),
            link(&unstable, &leaf_b, "Работа", 3, Some("Работа")),
        ];
        let mut snapshot = snapshot(vec![
            service,
            caller_a,
            caller_b,
            unstable.clone(),
            leaf_a.clone(),
            leaf_b.clone(),
        ]);
        for module in &mut snapshot.modules {
            module.common.as_mut().unwrap().server = true;
        }
        snapshot.edges = edges;
        snapshot
    };
    let base = revision("Сервис");
    let head = revision("СервисПосле");
    let hm = bsla_graph::metrics(&head, &config, &Default::default());
    let stats = &hm
        .modules
        .iter()
        .find(|m| m.module == head.modules[0].key)
        .unwrap();
    assert_eq!(
        (
            stats.lines,
            stats.exports,
            stats.lcom4,
            stats.ce,
            stats.ca_files,
            stats.caller_groups.len(),
            stats.region_topics,
            stats.god
        ),
        (15, 3, 3, 1, 2, 2, 3, true)
    );
    assert_eq!(
        hm.sdp_violations
            .iter()
            .map(|s| (&s.from, &s.to))
            .collect::<Vec<_>>(),
        [(&head.modules[0].key, &unstable.key)]
    );
    let (e, diff) = run(&base, &head, &config);
    assert_eq!(
        diff.modules_renamed,
        [Renamed {
            from: base.modules[0].key.clone(),
            to: head.modules[0].key.clone(),
            uuid: "11111111-1111-1111-1111-111111111111".into()
        }]
    );
    assert_eq!(diff.methods_added, vec![]);
    assert_eq!(diff.edges_added, vec![]);
    assert_eq!(diff.sites_added, vec![]);
    assert_eq!(e.findings, vec![]);
}

#[test]
fn god_module_extracting_one_part_uses_moves_without_a_split_record() {
    let procedure = |name, value| format!("Процедура {name}() Экспорт\nСообщить({value});\nКонецПроцедуры\n");
    let sales = procedure("Продажи", 1);
    let stock = procedure("Склад", 2);
    let print = procedure("Печать", 3);
    let supports: Vec<_> = (1..=4)
        .map(|n| {
            module(
                &format!("Опора{n}"),
                "Процедура Работа() Экспорт\nКонецПроцедуры\n",
                false,
            )
        })
        .collect();
    let calls = supports
        .iter()
        .map(|m| format!("{}.Работа();\n", m.name))
        .collect::<String>();
    let mut donor = module(
        "Донор",
        &format!("{sales}{stock}{print}Печать();\n{calls}"),
        false,
    );
    let mut retained = module("Донор", &format!("{sales}{stock}Часть.Печать();\n{calls}"), false);
    donor.has_body = true;
    retained.has_body = true;
    let part = module("Часть", &print, false);
    let link = |from: &Module, to: &Module, method: &str, line: u32| {
        let mut edge = site(from, to, (line - 1) * 2);
        edge.to = Target::Internal {
            module: to.key.clone(),
            method: method.into(),
        };
        edge.method_col = to.name.encode_utf16().count() as u32 + 1;
        edge.method_end_col = edge.method_col + method.encode_utf16().count() as u32;
        edge
    };
    let mut before_edges = vec![link(&donor, &donor, "Печать", 10)];
    before_edges[0].form = CallForm::Internal;
    before_edges[0].method_col = 0;
    before_edges[0].method_end_col = 6;
    before_edges.extend(
        supports
            .iter()
            .enumerate()
            .map(|(i, m)| link(&donor, m, "Работа", 11 + i as u32)),
    );
    let mut after_edges = vec![link(&retained, &part, "Печать", 7)];
    after_edges.extend(
        supports
            .iter()
            .enumerate()
            .map(|(i, m)| link(&retained, m, "Работа", 8 + i as u32)),
    );
    let base = Snapshot {
        modules: std::iter::once(donor).chain(supports.clone()).collect(),
        edges: before_edges,
        ..Default::default()
    };
    let head = Snapshot {
        modules: vec![retained, part].into_iter().chain(supports).collect(),
        edges: after_edges,
        ..Default::default()
    };
    let config = Settings {
        rules: [("god-module".into(), RuleLevel::Warn)].into(),
        thresholds: Thresholds {
            god_lines: 1,
            god_exports: 1,
            god_cohesion: 2,
            god_ce: 4,
            ..Default::default()
        },
        ..Default::default()
    };
    let bm = bsla_graph::metrics(&base, &config, &Default::default());
    let hm = bsla_graph::metrics(&head, &config, &Default::default());
    let metric = |graph: &GraphMetrics| {
        graph
            .modules
            .iter()
            .find(|m| m.module == base.modules[0].key)
            .map(|m| (m.lines, m.exports, m.lcom4, m.ce, m.god))
            .unwrap()
    };
    assert_eq!(metric(&bm), (14, 3, 3, 4, true));
    assert_eq!(metric(&hm), (11, 2, 2, 5, true));
    let diff = bsla_diff::diff(&base, &bm, &head, &hm, &[]);
    assert_eq!(diff.modules_split, vec![]);
    assert_eq!(diff.methods_moved.len(), 1);
    assert_eq!(
        (&diff.methods_moved[0].from, &diff.methods_moved[0].to),
        (&base.modules[0].key, &head.modules[1].key)
    );
    assert_eq!(
        findings(
            &evaluate_metrics(&base, &bm, &head, &hm, &diff, &config),
            "god-module"
        ),
        vec![]
    );
}

#[path = "shared_signals/edge_cases.rs"]
mod regressions;
