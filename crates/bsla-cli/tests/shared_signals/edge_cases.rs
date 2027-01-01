use super::*;

#[test]
fn server_name_moved_from_a_server_keeps_its_existing_entry_point() {
    let first = "Функция Итог() Экспорт\nВозврат 1;\nКонецФункции\n";
    let second = "Функция Итог() Экспорт\nВозврат 2;\nКонецФункции\n";
    let base = snapshot(vec![
        module("Первый", first, true),
        module("Второй", second, false),
    ]);
    let head = snapshot(vec![module(
        "Сервер",
        &format!("#Если Сервер Тогда\n{first}#Иначе\n{second}#КонецЕсли\n"),
        true,
    )]);
    let (e, diff) = run(&base, &head, &settings("server-api"));
    assert_eq!(diff.methods_moved.len(), 2);
    assert_eq!(
        diff.methods_moved
            .iter()
            .map(|m| (&m.from, m.base_line, m.line))
            .collect::<Vec<_>>(),
        [(&base.modules[1].key, 1, 6), (&base.modules[0].key, 1, 2)]
    );
    assert_eq!(
        findings(&e, "server-api")
            .iter()
            .flat_map(|f| &f.sites)
            .map(|s| s.line)
            .collect::<Vec<_>>(),
        Vec::<u32>::new()
    );
}

#[path = "more_edge_cases.rs"]
mod additional_cases;

fn usage_evaluation(base: &Snapshot, head: &Snapshot) -> (Evaluation, DiffResult) {
    let mut config = settings("export-usage");
    config.usage.min_exports = 2;
    config.usage.min_callers = 2;
    let bm = bsla_graph::metrics(base, &config, &Default::default());
    let mut hm = bsla_graph::metrics(head, &config, &Default::default());
    let service = hm
        .modules
        .iter_mut()
        .find(|m| m.module == head.modules[0].key)
        .unwrap();
    service.ca_files = 2;
    service.caller_groups = ["Итог", "Продажи"]
        .into_iter()
        .map(|method| CallerGroup {
            methods: vec![method.into()],
            ..Default::default()
        })
        .collect();
    let diff = bsla_diff::diff(base, &bm, head, &hm, &[]);
    (evaluate_metrics(base, &bm, head, &hm, &diff, &config), diff)
}

#[test]
fn usage_added_export_is_not_hidden_by_a_same_named_private_move() {
    let private = "Функция Итог()\nВозврат 1;\nКонецФункции\n";
    let public = "Функция Итог() Экспорт\nВозврат 2;\nКонецФункции\n";
    let sales = "Процедура Продажи() Экспорт\nКонецПроцедуры\n";
    let base = snapshot(vec![
        module("Донор", private, false),
        module("Сервис", sales, false),
    ]);
    let head = snapshot(vec![module(
        "Сервис",
        &format!("#Если Сервер Тогда\n{private}#Иначе\n{public}#КонецЕсли\n{sales}"),
        false,
    )]);
    let (e, diff) = usage_evaluation(&base, &head);
    assert_eq!(diff.methods_moved.len(), 1);
    assert_eq!(
        diff.methods_added
            .iter()
            .map(|m| (m.method.as_str(), m.line))
            .collect::<Vec<_>>(),
        [("Итог", 6)]
    );
    assert_eq!(findings(&e, "export-usage").len(), 1);
}

#[test]
fn usage_retained_renamed_donor_has_its_head_destination() {
    let text = |name, value| format!("Процедура {name}() Экспорт\nСообщить({value});\nКонецПроцедуры\n");
    let mut donor = module(
        "Сервис",
        &format!("{}{}{}", text("Продажи", 1), text("Склад", 2), text("Печать", 3)),
        false,
    );
    donor.uuid = Some("сервис".into());
    let mut retained = module("СервисОснова", &text("Продажи", 1), false);
    retained.uuid = donor.uuid.clone();
    let base = snapshot(vec![donor]);
    let head = snapshot(vec![
        retained,
        module("Склад", &text("Склад", 2), false),
        module("Печать", &text("Печать", 3), false),
    ]);
    let config = settings("export-usage");
    let matched = bsla_diff::match_revisions(&base, &head, &[]);
    let mut bm = bsla_graph::metrics(&base, &config, &bsla_diff::split_topic_hints(&matched));
    bm.modules[0].caller_groups = ["Продажи", "Склад", "Печать"]
        .into_iter()
        .map(|method| CallerGroup {
            methods: vec![method.into()],
            ..Default::default()
        })
        .collect();
    let hm = bsla_graph::metrics(&head, &config, &Default::default());
    let diff = bsla_diff::diff_with_match(&matched, &base, &bm, &head, &hm, &[]);
    assert_eq!(diff.modules_split.len(), 1);
    assert_eq!(diff.modules_renamed.len(), 1);
    let found = findings(
        &evaluate_metrics(&base, &bm, &head, &hm, &diff, &config),
        "export-usage",
    );
    assert_eq!(found.len(), 1);
    assert!(
        found[0].message.contains("part 1 → `СервисОснова`;"),
        "{}",
        found[0].message
    );
}

#[test]
fn server_declaration_site_is_rendered_once_at_warn_and_hidden_at_info() {
    let base = snapshot(vec![module("Сервер", "", true)]);
    let head = snapshot(vec![module(
        "Сервер",
        "\n\n\n\nПроцедура Запуск() Экспорт\nКонецПроцедуры\n",
        true,
    )]);
    for (level, visible) in [(RuleLevel::Info, 0), (RuleLevel::Warn, 1)] {
        let mut config = settings("server-api");
        config.rules.insert("server-api".into(), level);
        let (e, diff) = run(&base, &head, &config);
        let found = findings(&e, "server-api");
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].sites,
            [SiteRef {
                file: head.modules[0].path.clone(),
                line: 5
            }]
        );
        let report = Report {
            schema_version: SCHEMA_VERSION.into(),
            mode: ReportMode::Diff,
            head: head.clone(),
            base: Some(base.clone()),
            diff: Some(diff),
            findings: e.findings,
            ..Default::default()
        };
        let comment = bsla_report::render_comment(
            &report,
            &bsla_report::CommentOptions {
                artifacts_url: None,
                max_chars: 30000,
            },
        );
        assert_eq!(comment.matches("line 5").count(), visible, "{comment}");
    }
}

fn extract(sources: &[(&str, &str)]) -> Snapshot {
    let dir = tempfile::tempdir().unwrap();
    let mut model = ProjectModel {
        projects: vec![Project {
            name: "Рабочий".into(),
            role: ProjectRole::Production,
            ..Default::default()
        }],
        ..Default::default()
    };
    for (name, text) in sources {
        let m = module(name, text, false);
        fs::write_text(dir.path().join(&m.path), text).unwrap();
        model.objects.push(MdObject {
            project: m.project,
            kind: "CommonModule".into(),
            name: (*name).into(),
            uuid: (*name).into(),
            common: Some(CommonModuleProps {
                server: true,
                ..Default::default()
            }),
            module_files: vec![ModuleFile {
                key: m.key,
                kind: m.kind,
                path: m.path,
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    let extracted = bsla_bsl::extract(dir.path(), &model, &Settings::default());
    assert_eq!(extracted.unparsed, vec![]);
    Snapshot {
        projects: model.projects,
        modules: extracted.modules,
        edges: extracted.edges,
        ..Default::default()
    }
}

#[test]
fn god_self_extraction_does_not_hide_a_new_call_to_an_old_destination_method() {
    let print = "Процедура Печать() Экспорт\nСообщить(3);\nКонецПроцедуры\n";
    let sales = "Процедура Продажи() Экспорт\nОпора.Работа();\nКонецПроцедуры\n";
    let stock = "Процедура Склад() Экспорт\nСообщить(2);\nКонецПроцедуры\n";
    let rights = "Процедура ПроверитьПрава() Экспорт\nКонецПроцедуры\n";
    let old_donor = format!("{sales}{stock}{print}");
    let new_donor = format!("{sales}{stock}Б.ПроверитьПрава();\n");
    let new_destination = format!("{rights}{print}");
    let support = "Процедура Работа() Экспорт\nКонецПроцедуры\n";
    let base = extract(&[("А", &old_donor), ("Б", rights), ("Опора", support)]);
    let head = extract(&[("А", &new_donor), ("Б", &new_destination), ("Опора", support)]);
    let mut config = settings("god-module");
    config.thresholds = Thresholds {
        god_lines: 1,
        god_exports: 1,
        god_cohesion: 1,
        god_ce: 1,
        ..Default::default()
    };
    let bm = bsla_graph::metrics(&base, &config, &Default::default());
    let hm = bsla_graph::metrics(&head, &config, &Default::default());
    let diff = bsla_diff::diff(&base, &bm, &head, &hm, &[]);
    assert_eq!(
        diff.methods_moved
            .iter()
            .map(|m| m.method.as_str())
            .collect::<Vec<_>>(),
        ["Печать"]
    );
    let donor = |g: &GraphMetrics| {
        g.modules
            .iter()
            .find(|m| m.module == module("А", "", false).key)
            .map(|m| (m.lines, m.exports, m.lcom4, m.ce, m.god))
            .unwrap()
    };
    assert_eq!(donor(&bm), (9, 3, 3, 1, true));
    assert_eq!(donor(&hm), (7, 2, 2, 2, true));
    let e = evaluate_metrics(&base, &bm, &head, &hm, &diff, &config);
    assert_eq!(
        findings(&e, "god-module")
            .iter()
            .map(|f| f.module.clone())
            .collect::<Vec<_>>(),
        [Some(module("А", "", false).key)]
    );
    assert_eq!(e.checks.iter().filter(|c| c.id == "god-module").count(), 0);
}

#[test]
fn sdp_old_call_moved_to_another_module_and_one_extra_call() {
    let target = "Процедура Работа() Экспорт\nЛист.Работа();\nВторойЛист.Работа();\nКонецПроцедуры\n";
    let leaf = "Процедура Работа() Экспорт\nКонецПроцедуры\n";
    let original = "Процедура Переносимый() Экспорт\nИзменчивый.Работа();\nКонецПроцедуры\n";
    let incoming = "Процедура Вход()\nПриемник.Давний();\nДонор.Переносимый();\nКонецПроцедуры\n";
    let redirected = incoming.replace("Донор.", "Приемник.");
    let retained = "Процедура Давний() Экспорт\nКонецПроцедуры\n";
    let base = extract(&[
        ("Донор", original),
        ("Приемник", retained),
        ("Вызывающий", incoming),
        ("Изменчивый", target),
        ("Лист", leaf),
        ("ВторойЛист", leaf),
    ]);
    let baseline = bsla_graph::metrics(&base, &settings("sdp"), &Default::default());
    assert!(
        baseline
            .sdp_violations
            .iter()
            .any(|v| v.from == module("Донор", "", false).key && v.to == module("Изменчивый", "", false).key)
    );
    for extra in [false, true] {
        let moved = if extra {
            original.replace(
                "Изменчивый.Работа();",
                "Изменчивый.Работа();\nИзменчивый.Работа();",
            )
        } else {
            original.into()
        };
        let receiver = format!("{retained}{moved}");
        let head = extract(&[
            ("Донор", ""),
            ("Приемник", &receiver),
            ("Вызывающий", &redirected),
            ("Изменчивый", target),
            ("Лист", leaf),
            ("ВторойЛист", leaf),
        ]);
        let (e, diff) = run(&base, &head, &settings("sdp"));
        assert_eq!(diff.methods_moved.len(), 1);
        let from = module("Приемник", "", false).key;
        let to = module("Изменчивый", "", false).key;
        assert_eq!(
            diff.edges_added
                .iter()
                .filter(|edge| edge.from == from && edge.to == to)
                .count(),
            1
        );
        let found = findings(&e, "sdp");
        assert_eq!(
            found
                .iter()
                .flat_map(|f| &f.sites)
                .map(|s| s.line)
                .collect::<Vec<_>>(),
            if extra { vec![5] } else { vec![] },
            "new call: {extra}"
        );
    }
}

#[test]
fn usage_local_export_change_survives_module_renaming() {
    let local_private = "Функция Итог()\nВозврат 1;\nКонецФункции\n";
    let sales = "Процедура Продажи() Экспорт\nКонецПроцедуры\n";
    for renamed in [false, true] {
        let mut original = module(
            "Сервис",
            &format!("#Если Сервер Тогда\n{local_private}#КонецЕсли\n{sales}"),
            false,
        );
        original.uuid = Some("сервис".into());
        let mut after = module(
            if renamed {
                "СервисОснова"
            } else {
                "Сервис"
            },
            &format!(
                "#Если Сервер Тогда\n{}#КонецЕсли\n{sales}",
                local_private.replace("Итог()", "Итог() Экспорт")
            ),
            false,
        );
        after.uuid = original.uuid.clone();
        let base = snapshot(vec![original]);
        let head = snapshot(vec![after]);
        let (e, diff) = usage_evaluation(&base, &head);
        assert_eq!(diff.methods_moved, vec![]);
        assert_eq!(diff.methods_added, vec![]);
        assert_eq!(
            diff.methods_changed
                .iter()
                .map(|m| (m.base_line, m.line))
                .collect::<Vec<_>>(),
            [(2, 2)]
        );
        assert_eq!(findings(&e, "export-usage").len(), 1, "rename: {renamed}");
    }
}

#[test]
fn usage_export_gain_on_a_move_is_not_a_local_interface_expansion() {
    let private = "Функция Итог()\nВозврат 7;\nКонецФункции\n";
    let sales = "Процедура Продажи() Экспорт\nКонецПроцедуры\n";
    for renamed in [false, true] {
        let mut service = module("Сервис", sales, false);
        service.uuid = Some("сервис".into());
        let mut destination = module(
            if renamed {
                "СервисОснова"
            } else {
                "Сервис"
            },
            &format!("{sales}{}", private.replace("Итог()", "Итог() Экспорт")),
            false,
        );
        destination.uuid = service.uuid.clone();
        let base = snapshot(vec![service, module("Донор", private, false)]);
        let head = snapshot(vec![destination]);
        let (e, diff) = usage_evaluation(&base, &head);
        assert_eq!(diff.methods_added, vec![]);
        assert_eq!(diff.methods_moved.len(), 1);
        assert_eq!(
            diff.methods_changed
                .iter()
                .map(|m| (&m.base_module, &m.module, m.base_line, m.line))
                .collect::<Vec<_>>(),
            [(&base.modules[1].key, &head.modules[0].key, 1, 3)]
        );
        assert_eq!(findings(&e, "export-usage"), vec![], "rename: {renamed}");
    }
}
