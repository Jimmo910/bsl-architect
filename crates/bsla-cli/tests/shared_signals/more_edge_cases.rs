use super::*;

fn assert_server_summary(head: &Snapshot, entries: u32) {
    let metrics = bsla_graph::metrics(head, &settings("server-api"), &Default::default());
    let server = head
        .modules
        .iter()
        .find(|m| {
            m.common.as_ref().is_some_and(|c| c.server_call) && m.methods.iter().any(|method| method.export)
        })
        .unwrap();
    assert_eq!(
        metrics
            .modules
            .iter()
            .find(|m| m.module == server.key)
            .unwrap()
            .exports,
        entries
    );
    let comment = bsla_report::render_comment(
        &Report {
            mode: ReportMode::Project,
            head: head.clone(),
            head_metrics: metrics,
            ..Default::default()
        },
        &bsla_report::CommentOptions {
            artifacts_url: None,
            max_chars: 30000,
        },
    );
    assert!(
        comment.contains(&format!("Server entry points: {entries}, modules: 1.")),
        "{comment}"
    );
}

#[test]
fn server_api_new_conditional_name_is_one_entry_at_first_export() {
    let branches = "#Если Сервер Тогда\nФункция Версия() Экспорт\nВозврат \"1\";\nКонецФункции\n#Иначе\nФункция ВЕРСИЯ() Экспорт\nВызватьИсключение \"Недоступно\";\nКонецФункции\n#КонецЕсли\n";
    let base = snapshot(vec![module("Сервер", "", true)]);
    let head = snapshot(vec![module("Сервер", branches, true)]);
    let (evaluation, diff) = run(&base, &head, &settings("server-api"));
    assert_eq!(
        diff.methods_added
            .iter()
            .map(|m| m.line)
            .collect::<std::collections::BTreeSet<_>>(),
        [2, 6].into()
    );
    let found = findings(&evaluation, "server-api");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].sites,
        [SiteRef {
            file: head.modules[0].path.clone(),
            line: 2
        }]
    );
    assert!(found[0].message.contains("`Сервер.Версия`"));
    assert_server_summary(&head, 1);
}

#[test]
fn server_api_two_moved_declarations_are_one_name() {
    let branches = "#Если Сервер Тогда\nФункция Версия() Экспорт\nВозврат 1;\nКонецФункции\n#Иначе\nФункция Версия() Экспорт\nВозврат 2;\nКонецФункции\n#КонецЕсли\n";
    for old_server in [false, true] {
        let base = snapshot(vec![
            module("Донор", branches, old_server),
            module("Сервер", "", true),
        ]);
        let head = snapshot(vec![
            module("Донор", "", old_server),
            module("Сервер", branches, true),
        ]);
        let (evaluation, diff) = run(&base, &head, &settings("server-api"));
        assert_eq!(diff.methods_moved.len(), 2);
        let found = findings(&evaluation, "server-api");
        if old_server {
            assert_eq!(found, vec![]);
        } else {
            assert_eq!(found.len(), 1);
            assert_eq!(
                found[0].sites,
                [SiteRef {
                    file: head.modules[1].path.clone(),
                    line: 2
                }]
            );
        }
        assert_server_summary(&head, 1);
    }
}

#[test]
fn server_api_existing_name_or_only_second_export_and_renamed_module() {
    let branches = |first, second| {
        format!(
            "#Если Сервер Тогда\nПроцедура Итог() {first}\nКонецПроцедуры\n#Иначе\nПроцедура Итог() {second}\nКонецПроцедуры\n#КонецЕсли\n"
        )
    };
    for renamed in [false, true] {
        for (old_first, new_first, expected) in [
            ("Экспорт", "Экспорт", vec![]),
            ("Экспорт", "", vec![]),
            ("", "", vec![5]),
        ] {
            let mut before = module("СтарыйСервер", &branches(old_first, ""), true);
            before.uuid = Some("сервер".into());
            let mut after = module(
                if renamed {
                    "Сервер"
                } else {
                    "СтарыйСервер"
                },
                &branches(new_first, "Экспорт"),
                true,
            );
            after.uuid = before.uuid.clone();
            let base = snapshot(vec![before]);
            let head = snapshot(vec![after]);
            let (evaluation, diff) = run(&base, &head, &settings("server-api"));
            assert_eq!(diff.modules_renamed.len(), usize::from(renamed));
            let found = findings(&evaluation, "server-api");
            assert_eq!(found.len(), expected.len());
            assert_eq!(
                found
                    .iter()
                    .flat_map(|f| &f.sites)
                    .map(|s| s.line)
                    .collect::<Vec<_>>(),
                expected
            );
            assert_server_summary(&head, 1);
        }
    }
}

#[test]
fn god_module_bridge_removal_or_move_does_not_punish_shrinking() {
    check_bridge_change(true, 0, 0);
}

#[test]
fn god_module_bridge_deletion_does_not_punish_shrinking() {
    check_bridge_change(false, 0, 0);
}

#[test]
fn god_module_cohesion_growth_at_equal_lines_is_not_growth() {
    check_bridge_change(false, 4, 0);
}

#[test]
fn god_module_cohesion_and_lines_growth_is_reported() {
    check_bridge_change(false, 5, 1);
}

fn check_bridge_change(move_bridge: bool, padding: usize, expected: usize) {
    let retained =
        "Процедура А() Экспорт\nОпора.Работа();\nКонецПроцедуры\nПроцедура В() Экспорт\nКонецПроцедуры\n";
    let bridge = "Процедура Связка()\nА();\nВ();\nКонецПроцедуры\n";
    let moved = "Процедура Связка()\nДонор.А();\nДонор.В();\nКонецПроцедуры\n";
    let support = "Процедура Работа() Экспорт\nКонецПроцедуры\n";
    let before = format!("{retained}{bridge}");
    let base = extract(&[("Донор", &before), ("Опора", support)]);
    let mut config = settings("god-module");
    config.thresholds = Thresholds {
        god_lines: 1,
        god_exports: 2,
        god_cohesion: 1,
        god_ce: 1,
        ..Default::default()
    };
    let bm = bsla_graph::metrics(&base, &config, &Default::default());
    let donor = |graph: &GraphMetrics| {
        graph
            .modules
            .iter()
            .find(|m| m.module == module("Донор", "", false).key)
            .map(|m| (m.lines, m.exports, m.lcom4, m.ce, m.god))
            .unwrap()
    };
    // The bridge connects both modules. Removing it leaves two connected components.
    assert_eq!(donor(&bm), (9, 2, 1, 1, true));
    let after = format!("{retained}{}", "// Строка пояснения\n".repeat(padding));
    let head = extract(&[
        ("Донор", &after),
        ("Опора", support),
        ("Часть", if move_bridge { moved } else { "" }),
    ]);
    let hm = bsla_graph::metrics(&head, &config, &Default::default());
    assert_eq!(donor(&hm), (5 + padding as u32, 2, 2, 1, true));
    let diff = bsla_diff::diff(&base, &bm, &head, &hm, &[]);
    assert_eq!(diff.methods_moved.len(), usize::from(move_bridge));
    let evaluation = evaluate_metrics(&base, &bm, &head, &hm, &diff, &config);
    let found = findings(&evaluation, "god-module");
    assert_eq!(
        found.len(),
        expected,
        "move: {move_bridge}, lines added: {padding}"
    );
    if expected == 1 {
        assert_eq!(found[0].module, Some(module("Донор", "", false).key));
        assert!(found[0].message.contains("Cohesion 1 → 2"));
        assert!(found[0].message.contains("lines 9 → 10"));
    }
    assert_eq!(
        evaluation.checks.iter().filter(|c| c.id == "god-module").count(),
        1 - expected
    );
}

#[test]
fn server_api_moved_export_uses_its_declaration_address() {
    let private = "Функция Версия()\nВозврат 1;\nКонецФункции\n";
    let public = "Функция Версия() Экспорт\nВозврат 2;\nКонецФункции\n";
    let base = snapshot(vec![module("Донор", public, false), module("Сервер", "", true)]);
    let head = snapshot(vec![module(
        "Сервер",
        &format!("#Если Сервер Тогда\n{private}#Иначе\n{public}#КонецЕсли\n"),
        true,
    )]);
    let (evaluation, diff) = run(&base, &head, &settings("server-api"));
    assert_eq!(diff.methods_moved.iter().map(|m| m.line).collect::<Vec<_>>(), [6]);
    let found = findings(&evaluation, "server-api");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].sites,
        [SiteRef {
            file: head.modules[0].path.clone(),
            line: 6
        }]
    );
    assert_server_summary(&head, 1);
}

#[test]
fn server_api_private_move_gains_export_beside_another_server_move() {
    let public = "Функция Версия() Экспорт\nВозврат 1;\nКонецФункции\n";
    let private = "Функция Версия()\nВозврат 2;\nКонецФункции\n";
    let base = snapshot(vec![
        module(
            "Донор",
            &format!("#Если Сервер Тогда\n{public}#Иначе\n{private}#КонецЕсли\n"),
            true,
        ),
        module("Сервер", "", true),
    ]);
    let head = snapshot(vec![
        module("Прежний", public, true),
        module("Сервер", &private.replace("Версия()", "Версия() Экспорт"), true),
    ]);
    let (evaluation, diff) = run(&base, &head, &settings("server-api"));
    assert_eq!(diff.methods_moved.len(), 2);
    assert_eq!(
        diff.methods_moved
            .iter()
            .map(|m| (m.base_line, m.line))
            .collect::<std::collections::BTreeSet<_>>(),
        [(2, 1), (6, 1)].into()
    );
    let found = findings(&evaluation, "server-api");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].sites,
        [SiteRef {
            file: head.modules[1].path.clone(),
            line: 1
        }]
    );
}
