#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]
//! Check the shared declaration table against the export summary.
use bsla_core::*;

fn snapshot(sources: &[(&str, &str)], global: bool) -> (Snapshot, Vec<UnboundCall>) {
    let dir = tempfile::tempdir().unwrap();
    let mut config = String::from("<Configuration uuid=\"project\"><name>Рабочий</name>");
    for (name, text) in sources {
        config.push_str(&format!("<commonModules>CommonModule.{name}</commonModules>"));
        let root = dir.path().join(format!("Рабочий/src/CommonModules/{name}"));
        fs::write_text(root.join("Module.bsl"), text).unwrap();
        fs::write_text(
            root.join(format!("{name}.mdo")),
            &format!(
                "<CommonModule uuid=\"{name}\"><name>{name}</name><global>{}</global></CommonModule>",
                global && *name == "Глобальный"
            ),
        )
        .unwrap();
    }
    config.push_str("</Configuration>");
    fs::write_text(
        dir.path().join("Рабочий/src/Configuration/Configuration.mdo"),
        &config,
    )
    .unwrap();
    let settings = Settings::default();
    let model = bsla_model::load(dir.path(), &settings);
    assert_eq!(model.unparsed, []);
    let mut own = bsla_bsl::extract(dir.path(), &model, &settings);
    assert_eq!(own.unparsed, []);
    own.unbound_calls.extend(own.unqualified_calls);
    (
        Snapshot {
            projects: model.projects.clone(),
            object_belongings: model.object_belongings(),
            modules: own.modules,
            edges: own.edges,
            ..Default::default()
        },
        own.unbound_calls,
    )
}
fn compare(base: Snapshot, head: Snapshot, calls: &[UnboundCall]) -> Report {
    let settings = Settings::default();
    let graph = GraphMetrics::default();
    let diff = bsla_diff::diff(&base, &graph, &head, &graph, calls);
    let evaluated = bsla_rules::evaluate(&bsla_rules::RuleInput {
        head: &head,
        head_metrics: &graph,
        base: Some((&base, &graph)),
        diff: Some(&diff),
        settings: &settings,
        history: None,
        history_changed_modules: None,
    });
    Report {
        mode: ReportMode::Diff,
        head,
        base: Some(base),
        diff: Some(diff),
        findings: evaluated.findings,
        checks: evaluated.checks,
        ..Default::default()
    }
}
fn public(body: &str) -> String {
    format!("#Область ПрограммныйИнтерфейс\n{body}#КонецОбласти\n")
}
fn branches(a: &str, b: &str) -> String {
    public(&format!("#Если Сервер Тогда\n{a}#Иначе\n{b}#КонецЕсли\n"))
}
fn procedure(body: u32) -> String {
    format!("Процедура Получить() Экспорт\nСообщить({body});\nКонецПроцедуры\n")
}

#[test]
fn conditional_export_move_preserves_retained_name_and_breaks_only_after_both_move() {
    let first = procedure(1);
    let second = procedure(2);
    let source = branches(&first, &second);
    let client = "Процедура Пуск()\nОбмен.Получить();\nКонецПроцедуры\n";
    for both in [false, true] {
        let (base, _) = snapshot(&[("Обмен", &source), ("Клиент", client)], false);
        let retained = if both { String::new() } else { public(&first) };
        let moved = if both { source.clone() } else { public(&second) };
        let (head, calls) = snapshot(
            &[("Обмен", &retained), ("ОбменКлиент", &moved), ("Клиент", client)],
            false,
        );
        let report = compare(base, head, &calls);
        let diff = report.diff.as_ref().unwrap();
        assert_eq!(diff.methods_moved.len(), if both { 2 } else { 1 });
        let changes: Vec<_> = diff
            .exports_changed
            .iter()
            .filter(|c| c.module.owner() == "CommonModule.Обмен")
            .map(|c| (c.method.as_str(), c.change.clone()))
            .collect();
        assert_eq!(
            changes,
            if both {
                vec![("Получить", ExportChangeKind::Moved)]
            } else {
                vec![]
            }
        );
        assert_eq!(
            report.findings.iter().filter(|f| f.rule == "api-break").count(),
            usize::from(both)
        );
    }
}

#[test]
fn conditional_local_rename_keeps_the_remaining_export_available() {
    let first = "Процедура ОтправитьДанные() Экспорт\nСообщить(1);\nКонецПроцедуры\n";
    let second = first.replace("Сообщить(1)", "Сообщить(2)");
    let source = branches(first, &second);
    let client = "Процедура Пуск()\nОбмен.ОтправитьДанные();\nКонецПроцедуры\n";
    for (new_name, paired) in [("ПередатьДанные", false), ("ОтправитьДанные2", true)]
    {
        let head_source = branches(first, &second.replace("ОтправитьДанные", new_name));
        let (base, _) = snapshot(&[("Обмен", &source), ("Клиент", client)], false);
        let (head, calls) = snapshot(&[("Обмен", &head_source), ("Клиент", client)], false);
        let report = compare(base, head, &calls);
        let diff = report.diff.as_ref().unwrap();
        assert_eq!(diff.methods_renamed.len(), usize::from(paired), "{new_name}");
        assert_eq!(
            diff.exports_changed
                .iter()
                .map(|c| (c.method.as_str(), c.change.clone()))
                .collect::<Vec<_>>(),
            [(new_name, ExportChangeKind::Added)],
            "{new_name}"
        );
        assert_eq!(
            report.findings.iter().filter(|f| f.rule == "api-break").count(),
            0
        );
    }
}

#[test]
fn added_moved_and_renamed_branch_of_existing_export_compares_its_signature() {
    let first = "Функция РассчитатьИтог() Экспорт\nВозврат 1;\nКонецФункции\n";
    let extra = "Функция РассчитатьИтог(Режим) Экспорт\nВозврат 2;\nКонецФункции\n";
    let client = "Процедура Пуск()\nРасчёты.РассчитатьИтог();\nКонецПроцедуры\n";
    for kind in ["added", "moved", "renamed"] {
        let donor = match kind {
            "moved" => public(extra),
            "renamed" => String::new(),
            _ => String::new(),
        };
        let original = if kind == "renamed" {
            public(&format!(
                "{first}{}",
                extra.replace("РассчитатьИтог", "РассчитатьИтого")
            ))
        } else {
            public(first)
        };
        let (base, _) = snapshot(
            &[("Расчёты", &original), ("Донор", &donor), ("Клиент", client)],
            false,
        );
        let (head, calls) = snapshot(
            &[
                ("Расчёты", &branches(first, extra)),
                ("Донор", ""),
                ("Клиент", client),
            ],
            false,
        );
        let report = compare(base, head, &calls);
        let diff = report.diff.as_ref().unwrap();
        assert_eq!(diff.methods_moved.len(), usize::from(kind == "moved"), "{kind}");
        assert_eq!(
            diff.methods_renamed.len(),
            usize::from(kind == "renamed"),
            "{kind}"
        );
        let changes: Vec<_> = diff
            .exports_changed
            .iter()
            .filter(|c| c.method == "РассчитатьИтог" && c.module.owner() == "CommonModule.Расчёты")
            .collect();
        assert_eq!(changes.len(), 1, "{kind}: {:?}", diff.exports_changed);
        assert_eq!(
            (
                changes[0].change.clone(),
                changes[0].compatibility.clone(),
                changes[0].details.clone(),
                changes[0].head_line
            ),
            (
                ExportChangeKind::SignatureChanged,
                Compatibility::Incompatible,
                vec![SignatureChange::ParamAdded {
                    name: "Режим".into(),
                    index: 0,
                    optional: false
                }],
                Some(7)
            ),
            "{kind}"
        );
        assert_eq!(
            report
                .findings
                .iter()
                .filter(|f| f.rule == "api-break"
                    && f.module
                        .as_ref()
                        .is_some_and(|m| m.owner() == "CommonModule.Расчёты"))
                .count(),
            1,
            "{kind}"
        );
    }
}

#[test]
fn signature_message_uses_the_address_despite_another_renamed_pair() {
    let old = "Функция ПолучитьОстаток(А) Экспорт\nВозврат 1;\nКонецФункции\n";
    let second = old.replace("Возврат 1", "Возврат 2");
    let client = "Процедура Пуск()\nИнтерфейс.ПолучитьОстаток(1);\nКонецПроцедуры\n";
    let (base, _) = snapshot(
        &[("Интерфейс", &branches(old, &second)), ("Клиент", client)],
        false,
    );
    let (head, calls) = snapshot(
        &[
            (
                "Интерфейс",
                &branches(
                    &old.replace("(А)", "(А, Б)"),
                    &second
                        .replace("ПолучитьОстаток", "ПолучитьОстатки")
                        .replace("Возврат 2", "Возврат 3"),
                ),
            ),
            ("Клиент", client),
        ],
        false,
    );
    let report = compare(base, head, &calls);
    assert_eq!(report.diff.as_ref().unwrap().methods_changed.len(), 2);
    let finding = report.findings.iter().find(|f| f.rule == "api-break").unwrap();
    assert!(
        finding
            .message
            .contains("before: `Function(А) Export`, after: `Function(А, Б) Export`"),
        "{}",
        finding.message
    );
}

#[test]
fn renamed_global_export_keeps_old_unqualified_call_blocking() {
    let original = public("Процедура РассчитатьСумму() Экспорт\nСообщить(1);\nКонецПроцедуры\n");
    let client = "Процедура Пуск()\nРассчитатьСумму();\nКонецПроцедуры\n";
    let (base, _) = snapshot(&[("Глобальный", &original), ("Клиент", client)], true);
    assert_eq!(
        base.edges
            .iter()
            .filter(|e| e.form == CallForm::GlobalUnqualified)
            .count(),
        1
    );
    let (head, calls) = snapshot(
        &[
            (
                "Глобальный",
                &original.replace("РассчитатьСумму", "РассчитатьСуммы"),
            ),
            ("Клиент", client),
        ],
        true,
    );
    let report = compare(base, head, &calls);
    let diff = report.diff.as_ref().unwrap();
    assert_eq!(diff.methods_renamed.len(), 1);
    assert_eq!(diff.removed_calls.len(), 1);
    assert_eq!(
        (
            &diff.removed_calls[0].module,
            diff.removed_calls[0].target.clone(),
            diff.removed_calls[0].line
        ),
        (
            &"Глобальный".to_owned(),
            Some(ModuleKey::new("Рабочий", "CommonModule.Глобальный", None)),
            2
        )
    );
    let finding = report.findings.iter().find(|f| f.rule == "removed-call").unwrap();
    assert_eq!(
        (finding.level.clone(), finding.sites.clone()),
        (
            Level::Block,
            vec![SiteRef {
                file: "Рабочий/src/CommonModules/Клиент/Module.bsl".into(),
                line: 2
            }]
        )
    );
}
