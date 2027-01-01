#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Check compatibility through parsing, diff, rules and Markdown rendering.
use bsla_core::*;
use std::path::Path;

fn module(name: &str, source: &str) -> Module {
    let syntax = bsla_bsl::parse_module(source, &bsla_bsl::lex(source));
    assert_eq!(syntax.errors, vec![]);
    Module {
        key: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
        project: "Рабочий".into(),
        name: name.into(),
        owner: format!("CommonModule.{name}"),
        path: format!("Рабочий/{name}.bsl"),
        kind: ModuleKind::CommonModule,
        methods: syntax.methods.into_iter().map(|m| m.method).collect(),
        ..Default::default()
    }
}
fn snapshot(modules: Vec<Module>) -> Snapshot {
    Snapshot {
        modules,
        ..Default::default()
    }
}
fn compare(base: Snapshot, head: Snapshot, unbound: &[UnboundCall]) -> Report {
    let settings = Settings::default();
    let graph = GraphMetrics::default();
    let diff = bsla_diff::diff(&base, &graph, &head, &graph, unbound);
    let evaluation = bsla_rules::evaluate(&bsla_rules::RuleInput {
        history: None,
        history_changed_modules: None,
        head: &head,
        head_metrics: &graph,
        base: Some((&base, &graph)),
        diff: Some(&diff),
        settings: &settings,
    });
    Report {
        mode: ReportMode::Diff,
        head,
        base: Some(base),
        diff: Some(diff),
        findings: evaluation.findings,
        checks: evaluation.checks,
        ..Default::default()
    }
}
fn render(report: &Report) -> String {
    bsla_report::render_comment(
        report,
        &bsla_report::CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    )
}
fn fixture(side: &str) -> (Snapshot, Vec<UnboundCall>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/diff-api-compat")
        .join(side);
    let settings = Settings::default();
    let model = bsla_model::load(&root, &settings);
    assert_eq!(model.unparsed, vec![]);
    let mut own = bsla_bsl::extract(&root, &model, &settings);
    own.unbound_calls.extend(own.unqualified_calls);
    assert_eq!(own.unparsed, vec![]);
    (
        Snapshot {
            modules: own.modules,
            edges: own.edges,
            ..Default::default()
        },
        own.unbound_calls,
    )
}
#[test]
fn changed_second_conditional_signature_is_the_one_shown() {
    let old = "#Область ПрограммныйИнтерфейс\n#Если Клиент Тогда\nПроцедура Рассчитать(А) Экспорт\nКонецПроцедуры\n#Иначе\nПроцедура Рассчитать(А) Экспорт\nКонецПроцедуры\n#КонецЕсли\n#КонецОбласти\n";
    let new = old.replacen(
        "#Иначе\nПроцедура Рассчитать(А)",
        "#Иначе\nПроцедура Рассчитать(А, Б)",
        1,
    );
    let report = compare(
        snapshot(vec![module("Интерфейс", old)]),
        snapshot(vec![module("Интерфейс", &new)]),
        &[],
    );
    let changes = &report.diff.as_ref().unwrap().exports_changed;
    assert_eq!(changes.len(), 1);
    assert_eq!((changes[0].base_line, changes[0].head_line), (Some(6), Some(6)));
    let out = render(&report);
    assert!(
        out.contains("before: `Procedure(А) Export`, after: `Procedure(А, Б) Export`"),
        "{out}"
    );
}
#[test]
fn compatible_change_names_the_remaining_caller_in_final_markdown() {
    let (base, _) = fixture("base");
    let (head, unbound) = fixture("head");
    let out = render(&compare(base, head, &unbound));
    let line = out
        .lines()
        .find(|l| l.contains("In `Интерфейс`, 4 exported methods (compatible signature change)"))
        .unwrap();
    assert!(line.contains("`Клиент`, line 3"), "{line}");
}
#[test]
fn final_markdown_has_one_site_limit_for_all_api_methods() {
    let (base, _) = fixture("base");
    let (mut head, unbound) = fixture("head");
    let extra: Vec<_> = head.edges.iter().filter(|e| matches!(&e.to, Target::Internal { module, .. } if module.owner() == "CommonModule.Интерфейс")).map(|e| { let mut e = e.clone(); e.line += 100; e.method_line += 100; e }).collect();
    head.edges.extend(extra);
    let mut report = compare(base, head, &unbound);
    let api = report.findings.iter().find(|f| f.rule == "api-break").unwrap();
    assert_eq!(api.sites.len(), 20);
    let out = render(&report);
    let line = out
        .lines()
        .find(|l| l.contains("Breaking public interface change"))
        .unwrap();
    assert_eq!(line.matches("line ").count(), 10, "{line}");
    assert_eq!(
        line.matches("and 10 more - see the full architecture map")
            .count(),
        1,
        "{line}"
    );
    assert_eq!(line.matches("`Клиент`, line 2;").count(), 1, "{line}");
    report
        .findings
        .iter_mut()
        .find(|f| f.rule == "api-break")
        .unwrap()
        .level = Level::Block;
    let out = render(&report);
    let start = out.find("Breaking public interface change").unwrap();
    let block = out[start..].split("**What to do:**").next().unwrap();
    assert_eq!(block.matches("- 🔴 ").count(), 10, "{block}");
    assert_eq!(block.matches("line ").count(), 10, "{block}");
    assert_eq!(
        block
            .matches("and 10 more - see the full architecture map")
            .count(),
        1,
        "{block}"
    );
}
#[test]
fn caller_module_name_does_not_suppress_another_export_method() {
    let mut report = Report {
        mode: ReportMode::Diff,
        head: snapshot(vec![module("Сервис", ""), module("Печать", "")]),
        ..Default::default()
    };
    let key = report.head.modules[0].key.clone();
    report.diff = Some(DiffResult {
        exports_changed: vec![ExportChange {
            module: key.clone(),
            method: "Печать".into(),
            change: ExportChangeKind::BodyChanged,
            compatibility: Compatibility::BodyOnly,
            ..Default::default()
        }],
        ..Default::default()
    });
    report.findings = vec![
        Finding {
            rule: "api-break".into(),
            module: Some(key.clone()),
            level: Level::Warn,
            message: "Incompatible `Сервис.Записать`, called by `Печать`, line 2.".into(),
            ..Default::default()
        },
        Finding {
            rule: "export-changed".into(),
            module: Some(key),
            message: "Exported method `Сервис.Печать`: only the body changed.".into(),
            ..Default::default()
        },
    ];
    let out = render(&report);
    assert!(
        out.contains("Exported method `Сервис.Печать`: only the body changed."),
        "{out}"
    );
}

#[test]
fn unqualified_global_call_requires_a_current_token_and_a_base_target() {
    let load = |side| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/diff-api-global")
            .join(side);
        let settings = Settings::default();
        let model = bsla_model::load(&root, &settings);
        assert_eq!(model.unparsed, vec![]);
        let mut own = bsla_bsl::extract(&root, &model, &settings);
        own.unbound_calls.extend(own.unqualified_calls);
        assert_eq!(own.unparsed, vec![]);
        (
            Snapshot {
                modules: own.modules,
                edges: own.edges,
                ..Default::default()
            },
            own.unbound_calls,
        )
    };
    let (base, _) = load("base");
    let (head, unbound) = load("head");
    assert_eq!(
        unbound
            .iter()
            .map(|c| (c.receiver.as_str(), c.method.as_str(), c.line))
            .collect::<Vec<_>>(),
        vec![("", "Пересчитать", 2)]
    );
    let report = compare(base.clone(), head.clone(), &unbound);
    let diff = report.diff.as_ref().unwrap();
    assert_eq!(
        diff.removed_calls
            .iter()
            .map(|c| (c.method.as_str(), c.line))
            .collect::<Vec<_>>(),
        vec![("Пересчитать", 2)]
    );
    assert_eq!(
        diff.exports_changed
            .iter()
            .find(|c| c.method == "УдалённыйВызов")
            .unwrap()
            .callers_head,
        vec![]
    );
    assert_eq!(compare(base, head, &[]).diff.unwrap().removed_calls, vec![]);
}

#[test]
fn export_addresses_cover_every_change_kind_from_the_shared_pairs() {
    let (base, _) = fixture("base");
    let (head, unbound) = fixture("head");
    let graph = GraphMetrics::default();
    let diff = bsla_diff::diff_with_public_api(
        &base,
        &graph,
        &head,
        &graph,
        &unbound,
        &["Интерфейс.ПолучилЭкспорт".into()],
    );
    let changes = &diff.exports_changed;
    // Name locations in the fixture sources, including the move destination.
    for (method, kind, base_line, head_line) in [
        (
            "Асинхронность",
            ExportChangeKind::SignatureChanged,
            Some(2),
            Some(2),
        ),
        ("ТолькоТело", ExportChangeKind::BodyChanged, Some(58), Some(58)),
        ("СнятЭкспорт", ExportChangeKind::ExportRemoved, Some(62), Some(62)),
        ("ПубличныйБезВызовов", ExportChangeKind::Removed, Some(66), None),
        ("Перенос", ExportChangeKind::Moved, Some(70), Some(2)),
        ("НовыйПубличный", ExportChangeKind::Added, None, Some(66)),
        ("ПолучилЭкспорт", ExportChangeKind::Added, Some(88), Some(84)),
    ] {
        let matching: Vec<_> = changes
            .iter()
            .filter(|c| c.module.owner() == "CommonModule.Интерфейс" && c.method == method)
            .collect();
        assert_eq!(matching.len(), 1, "{method}");
        assert_eq!(
            (&matching[0].change, matching[0].base_line, matching[0].head_line),
            (&kind, base_line, head_line),
            "{method}"
        );
    }
}

#[test]
fn api_places_keep_two_calls_on_one_line_in_json_and_markdown() {
    let (base, _) = fixture("base");
    let (mut head, unbound) = fixture("head");
    let original = head
        .edges
        .iter()
        .find(|e| matches!(&e.to, Target::Internal { method, .. } if method == "ОбязательныйХвост"))
        .unwrap()
        .clone();
    let mut second = original.clone();
    second.col += 100;
    second.method_col += 100;
    head.edges.push(second);
    let report = compare(base, head, &unbound);
    let api = report.findings.iter().find(|f| f.rule == "api-break").unwrap();
    assert_eq!(api.sites.len(), 11);
    assert_eq!(
        api.sites
            .iter()
            .filter(|s| s.file == original.file && s.line == original.line)
            .count(),
        2
    );
    assert!(!api.message.contains("Affected call sites:"));
    assert!(!api.message.contains(", line "));
    let out = render(&report);
    let row = out
        .lines()
        .find(|l| l.contains("Breaking public interface change"))
        .unwrap();
    assert_eq!(row.matches("line ").count(), 10, "{row}");
    assert_eq!(
        row.matches(&format!("`Клиент`, line {}", original.line)).count(),
        2,
        "{row}"
    );
    assert_eq!(
        row.matches("and 1 more - see the full architecture map").count(),
        1,
        "{row}"
    );
}

#[test]
fn api_fixture_keeps_exact_message_and_all_places_after_integration() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-api-compat");
    let settings = bsla_rules::load(&directory.join("head"), None).unwrap().settings;
    let (base, _) = fixture("base");
    let (head, unbound) = fixture("head");
    let graph = GraphMetrics::default();
    let diff = bsla_diff::diff_with_public_api(&base, &graph, &head, &graph, &unbound, &settings.public_api);
    let evaluation = bsla_rules::evaluate(&bsla_rules::RuleInput {
        history: None,
        history_changed_modules: None,
        head: &head,
        head_metrics: &graph,
        base: Some((&base, &graph)),
        diff: Some(&diff),
        settings: &settings,
    });
    let findings: Vec<_> = evaluation
        .findings
        .iter()
        .filter(|f| f.rule == "api-break")
        .collect();
    assert_eq!(findings.len(), 1);
    let expected: serde_json::Value =
        serde_json::from_str(&bsla_core::fs::read_text(directory.join("expected.json")).unwrap()).unwrap();
    let actual = serde_json::to_value(findings[0]).unwrap();
    for key in ["rule", "level", "module", "message", "sites"] {
        assert_eq!(actual[key], expected["findings"][0][key], "{key}");
    }
}
