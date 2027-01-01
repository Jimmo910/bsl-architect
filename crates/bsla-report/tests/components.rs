#![allow(clippy::unwrap_used)]
use bsla_core::*;
use bsla_report::{CommentOptions, render_comment, render_json};

#[test]
fn component_places_are_bounded_once_at_every_level_but_json_keeps_all() {
    for (owner, part, kind, label) in [
        ("CommonModule.Второй", None, ModuleKind::CommonModule, "Второй"),
        (
            "Document.Заказ",
            Some("ManagerModule"),
            ModuleKind::ManagerModule,
            "Document.Заказ/Manager",
        ),
    ] {
        for rule in ["subsystem-cycle", "architecture"] {
            for level in [Level::Block, Level::Warn, Level::Info] {
                let mut report = Report {
                    mode: ReportMode::Diff,
                    run_mode: RunMode::Block,
                    ..Default::default()
                };
                report.head.modules.push(Module {
                    key: ModuleKey::new("Рабочий", owner, part),
                    project: "Рабочий".into(),
                    owner: owner.into(),
                    part: part.map(String::from),
                    name: part.map_or_else(|| "Второй".into(), |part| format!("{owner}/{part}")),
                    path: "Второй.bsl".into(),
                    kind: kind.clone(),
                    ..Default::default()
                });
                report.findings.push(Finding {
                    rule: rule.into(),
                    level: level.clone(),
                    title: "new dependency".into(),
                    message: "New calls:".into(),
                    sites: (2..=12)
                        .map(|line| SiteRef {
                            file: "Второй.bsl".into(),
                            line,
                        })
                        .collect(),
                    ..Default::default()
                });
                let text = render_comment(
                    &report,
                    &CommentOptions {
                        artifacts_url: None,
                        max_chars: 60_000,
                    },
                );
                let wanted = if level == Level::Block {
                    format!(
                        "New calls:\n\n{}- and 1 more - see the full architecture map\n",
                        (2..=11)
                            .map(|line| format!("- 🔴 `{label}`, line {line}\n"))
                            .collect::<String>()
                    )
                } else {
                    format!(
                        "- {}New calls: {}; and 1 more - see the full architecture map\n",
                        if level == Level::Warn { "🟡 " } else { "" },
                        (2..=11)
                            .map(|line| format!("`{label}`, line {line}"))
                            .collect::<Vec<_>>()
                            .join("; ")
                    )
                };
                assert!(text.contains(&wanted), "{rule}: {text}");
                for line in 2..=11 {
                    assert_eq!(
                        text.matches(&format!("line {line}\n")).count()
                            + text.matches(&format!("line {line};")).count(),
                        1,
                        "{text}"
                    );
                }
                assert!(!text.contains("line 12"), "{text}");
                let data: serde_json::Value = serde_json::from_str(&render_json(&report)).unwrap();
                assert_eq!(data["findings"][0]["sites"].as_array().unwrap().len(), 11);
                assert_eq!(data["findings"][0]["sites"][10]["line"], 12);
            }
        }
    }
}
