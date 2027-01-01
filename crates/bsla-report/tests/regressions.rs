#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;
use bsla_core::*;
use bsla_report::{CommentOptions, render_comment, render_json};

fn render(report: &Report) -> String {
    render_comment(
        report,
        &CommentOptions {
            max_chars: 60_000,
            artifacts_url: None,
        },
    )
}

#[test]
fn comment_blocks_follow_contract_order_without_pinning_rule_phrases() {
    let mut report = common::report(ReportMode::Diff);
    report.findings = [
        (Level::Info, "INFORMATION ITEM"),
        (Level::Warn, "WARNING ITEM"),
        (Level::Block, "BLOCKING ITEM"),
    ]
    .into_iter()
    .map(|(level, message)| Finding {
        rule: "ce".into(),
        level,
        title: "Check the dependency".into(),
        message: message.into(),
        ..Default::default()
    })
    .collect();
    report.checks = vec![Check {
        id: "parse".into(),
        text: "PASSED ITEM".into(),
    }];
    let out = render(&report);
    let positions: Vec<_> = [
        "<!-- bsl-architect:report -->",
        "🔴 **",
        "BLOCKING ITEM",
        "WARNING ITEM",
        "PASSED ITEM",
        "INFORMATION ITEM",
        "| Module |",
        "Details",
    ]
    .iter()
    .map(|marker| out.find(marker).unwrap_or_else(|| panic!("{marker}: {out}")))
    .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "{out}");
    assert_eq!(out.matches("<details>").count(), 3);
    assert_eq!(out.matches("</details>").count(), 3);
}

#[test]
fn verdict_uses_finding_severity_and_run_mode_instead_of_summary_counts() {
    let mut report = common::report(ReportMode::Diff);
    report.summary.findings_block = 0;
    report.findings = vec![Finding {
        rule: "ce".into(),
        level: Level::Block,
        title: "Check".into(),
        message: "Check message".into(),
        ..Default::default()
    }];
    report.run_mode = RunMode::Block;
    let blocked = render(&report);
    report.run_mode = RunMode::Warn;
    let warned = render(&report);
    let verdict = |text: &str| {
        text.lines()
            .find(|line| line.starts_with("🔴 **"))
            .unwrap()
            .to_owned()
    };
    assert_ne!(verdict(&blocked), verdict(&warned));
    // Check the verdict and merge status independently of rule wording.
    assert!(verdict(&blocked).contains("Merge blocked"));
    assert!(verdict(&warned).contains("Fix required"));
    assert!(verdict(&blocked).contains("Check"));
    assert!(verdict(&warned).contains("Check"));
    report.findings[0].level = Level::Warn;
    assert!(render(&report).lines().any(|line| line.starts_with("🟡 **")));
    report.findings.clear();
    report.summary.findings_block = 99;
    assert!(render(&report).lines().any(|line| line.starts_with("🟢 **")));
}

#[test]
fn shared_cause_is_one_item_but_preserves_json_findings() {
    let mut report = common::report(ReportMode::Diff);
    report.checks.clear();
    report.findings = ["Первый", "Второй"]
        .into_iter()
        .map(|name| Finding {
            rule: "ce".into(),
            level: Level::Warn,
            module: Some(common::key(name)),
            message: "Individual warning".into(),
            cause: Some(FindingCause::ModuleSplit {
                donor: common::key("Донор"),
                parts: 2,
            }),
            value: Some(3),
            base_value: Some(2),
            ..Default::default()
        })
        .collect();
    let out = render(&report);
    assert_eq!(
        out.lines().filter(|line| line.starts_with("- 🟡 ")).count(),
        1,
        "{out}"
    );
    let json: serde_json::Value = serde_json::from_str(&render_json(&report)).unwrap();
    assert_eq!(
        json["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|finding| finding["module"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [common::key("Первый").0, common::key("Второй").0]
    );
    report.findings[1].cause = None;
    assert_eq!(
        render(&report)
            .lines()
            .filter(|line| line.starts_with("- 🟡 "))
            .count(),
        2
    );
}

#[test]
fn places_have_one_limit_one_remainder_and_shared_manager_labels() {
    let mut report = common::report(ReportMode::Diff);
    let module = Module {
        key: ModuleKey::new("Расширение", "Document.Заказ", Some("ManagerModule")),
        project: "Расширение".into(),
        owner: "Document.Заказ".into(),
        kind: ModuleKind::ManagerModule,
        part: Some("ManagerModule".into()),
        path: "Расширение/src/Documents/Заказ/ManagerModule.bsl".into(),
        name: "Document.Заказ/ManagerModule".into(),
        ..Default::default()
    };
    let sites: Vec<_> = (101..=112)
        .map(|line| SiteRef {
            file: module.path.clone(),
            line,
        })
        .collect();
    report.head.modules = vec![module.clone()];
    report.findings = vec![Finding {
        rule: "removed-call".into(),
        level: Level::Warn,
        module: Some(module.key.clone()),
        message: "Check call sites.".into(),
        sites,
        ..Default::default()
    }];
    let out = render(&report);
    let item = out.lines().find(|line| line.starts_with("- 🟡 ")).unwrap();
    let label = bsla_core::label::LabelContext::new(&report.head, report.base.as_ref()).module(&module.key);
    assert_eq!(label, "Document.Заказ/Manager");
    assert_eq!(item.matches(&label).count(), 10, "{item}");
    assert_eq!(item.matches("and 2 more").count(), 1, "{item}");
    let mut previous = 0;
    for line in 101..=110 {
        let address = format!("line {line}");
        assert_eq!(item.matches(&address).count(), 1, "{item}");
        let position = item.find(&address).unwrap();
        assert!(position > previous, "{item}");
        previous = position;
    }
    assert!(!item.contains("111"));
    assert!(!item.contains("112"));
    // The shared label includes "Document.", but raw object keys must stay hidden.
    assert!(!item.replace(&format!("`{label}`"), "").contains("Document."));
    assert!(!item.contains("Documents."));
    assert!(!item.contains("ManagerModule"));
    assert!(!item.contains("Расширение:"));
    let json: serde_json::Value = serde_json::from_str(&render_json(&report)).unwrap();
    assert_eq!(
        json["findings"][0]["sites"],
        serde_json::Value::Array(
            (101..=112)
                .map(|line| serde_json::json!({ "file": module.path, "line": line }))
                .collect()
        )
    );
}
