#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use bsla_core::*;
use bsla_report::*;
use common::*;

fn render(r: &Report, max_chars: usize) -> String {
    render_comment(
        r,
        &CommentOptions {
            artifacts_url: Some("https://example.test/artifacts".into()),
            max_chars,
        },
    )
}

#[test]
fn warning_places_include_removed_calls_and_cycle_closing_lines_with_a_cap() {
    let mut r = report(ReportMode::Diff);
    let mut removed = finding(Level::Warn);
    removed.rule = "removed-call".into();
    removed.message = "`Старый.Метод` was removed but is still called:".into();
    removed.sites = vec![SiteRef {
        file: r.head.modules[0].path.clone(),
        line: 42,
    }];
    let mut cycle = removed.clone();
    cycle.rule = "new-cycle".into();
    cycle.message = "New dependency cycle.".into();
    cycle.sites = (1..=15)
        .map(|line| SiteRef {
            file: r.head.modules[0].path.clone(),
            line,
        })
        .collect();
    r.findings = vec![removed, cycle];
    let out = render(&r, 60_000);
    assert!(out.contains("- 🟡 `Старый.Метод` was removed but is still called: `Заплаты`, line 42\n"));
    assert!(out.contains("New dependency cycle. `Заплаты`, line 1; `Заплаты`, line 2"));
    assert!(out.contains("`Заплаты`, line 10; and 5 more - see the full architecture map"));
    assert!(!out.contains("`Заплаты`, line 11"));
}

fn removed_export_report(kind: RemovedKind) -> Report {
    let mut r = report(ReportMode::Diff);
    r.head.modules = vec![module("Клиент")];
    r.base.as_mut().unwrap().modules = vec![module("Старый"), module("Клиент")];
    let place = SiteRef {
        file: r.head.modules[0].path.clone(),
        line: 42,
    };
    let mut removed = finding(Level::Warn);
    removed.rule = "removed-call".into();
    removed.module = Some(key("Старый"));
    removed.title = "removed code still has callers".into();
    removed.message = if kind == RemovedKind::Module {
        "Module `Старый` was removed but is still called:"
    } else {
        "`Старый.Метод` was removed but is still called:"
    }
    .into();
    removed.sites = vec![place.clone()];
    let mut export = removed.clone();
    export.level = Level::Info;
    export.rule = "export-changed".into();
    export.message = "Exported method `Старый.Метод`: removed.".into();
    let mut other = export.clone();
    other.message = "Exported method `Старый.Другой`: body changed.".into();
    let diff = r.diff.as_mut().unwrap();
    diff.removed_calls = vec![RemovedCall {
        kind,
        module: "Старый".into(),
        method: "Метод".into(),
        file: place.file.clone(),
        line: 42,
        from_module: key("Клиент"),
        from_method: None,
        ..Default::default()
    }];
    diff.exports_changed = vec![ExportChange {
        module: key("Старый"),
        method: "Метод".into(),
        change: ExportChangeKind::Removed,
        callers_base: vec![place.clone()],
        callers_head: vec![place],

        compatibility: Compatibility::Incompatible,
        ..Default::default()
    }];
    r.findings = vec![removed, export, other];
    r
}

#[test]
fn module_and_method_export_duplicates_merge_severity_and_verdict_counts() {
    for kind in [RemovedKind::Module, RemovedKind::Method] {
        for level in [Level::Info, Level::Warn, Level::Block] {
            let mut r = removed_export_report(kind.clone());
            r.findings[1].level = level.clone();
            let original = r.findings.clone();
            let out = render(&r, 60_000);
            assert!(!out.contains("Exported method `Старый.Метод`"));
            assert!(out.contains("Exported method `Старый.Другой`"));
            if level == Level::Block {
                assert!(out.contains("🔴 **Merge blocked: removed code still has callers**"));
                assert!(!out.contains("Worth checking (non-blocking)"));
                assert!(out.contains("- 🔴 `Клиент`, line 42"));
            } else {
                assert!(out.contains("Findings to check: 1**"));
            }
            assert_eq!(r.findings, original);
            r.findings.reverse();
            assert_eq!(render(&r, 60_000), out);
        }
    }
    let mut moved = removed_export_report(RemovedKind::Method);
    moved.diff.as_mut().unwrap().exports_changed[0].change = ExportChangeKind::Moved;
    assert!(!render(&moved, 60_000).contains("Exported method `Старый.Метод`"));
    moved.findings[0].rule = "api-break".into();
    moved.findings[0].message = "Breaking change to `старый.метод`.".into();
    assert!(!render(&moved, 60_000).contains("Exported method `Старый.Метод`"));
}

#[test]
fn long_setting_is_shortened_before_a_short_warning_and_required_service_lines() {
    let mut r = report(ReportMode::Diff);
    r.findings = vec![finding(Level::Warn)];
    r.findings[0].message = "Check the dependency.".into();
    r.settings.deviations = vec![Deviation {
        key: "public_api.methods".into(),
        default: "[]".into(),
        value: "Модуль.Метод,".repeat(1000),
    }];
    let out = render(&r, 4000);
    assert!(out.chars().count() <= 4000);
    assert!(out.contains("- 🟡 Check the dependency.\n"));
    for required in [
        "public",
        "Модуль.Метод",
        "comparison 01234567 → fedcba98",
        "[Architecture map (HTML)]",
        "[Data (JSON)]",
        "[Metrics guide]",
    ] {
        assert!(out.contains(required), "{required}: {out}");
    }
}

#[test]
fn project_summary_precedes_warnings_and_survives_the_minimum_limit() {
    let mut r = report(ReportMode::Project);
    r.findings = (0..25)
        .map(|i| {
            let mut f = finding(Level::Warn);
            f.message = format!("Warning {i}: {}", "Check the dependency. ".repeat(10));
            f
        })
        .collect();
    r.head_metrics.modules = (0..12)
        .map(|i| {
            let mut m = metrics(&format!("М{i:02}"));
            m.ce = i;
            m
        })
        .collect();
    let out = render(&r, 4000);
    assert!(out.chars().count() <= 4000, "{}", out.chars().count());
    assert!(out.find("Modules:").unwrap() < out.find("Worth checking").unwrap());
    for i in 7..12 {
        assert!(out.contains(&format!("М{i:02}")), "{out}");
    }
    assert!(!out.contains("М06"));
    assert!(out.contains("and 7 more - see the full architecture map"));
}

#[test]
fn test_modules_with_equal_names_from_two_projects_keep_separate_files() {
    let mut r = report(ReportMode::Diff);
    let mut test = module("Проверка");
    test.role = ProjectRole::Test;
    r.head.modules = ["tests-a", "tests-b"]
        .map(|project| {
            let mut m = test.clone();
            m.project = project.into();
            m.key = ModuleKey::new(project, &m.owner, None);
            m.path = format!("{project}/Module.bsl");
            m
        })
        .into();
    let mut f = finding(Level::Block);
    f.sites = r
        .head
        .modules
        .iter()
        .zip([10, 20])
        .map(|(m, line)| SiteRef {
            file: m.path.clone(),
            line,
        })
        .collect();
    r.findings = vec![f];
    let out = render(&r, 60_000);
    assert!(out.contains("- 🔴 tests `tests-a: Проверка`, line 10\n"));
    assert!(out.contains("- 🔴 tests `tests-b: Проверка`, line 20\n"));
    assert!(!out.contains("lines 10 and 20"));
}

#[test]
fn metadata_edge_is_not_presented_as_a_bsl_call_site() {
    let mut r = report(ReportMode::Project);
    let mut metadata = edge();
    metadata.kind = EdgeKind::Metadata;
    metadata.from_module = None;
    metadata.from_method = None;
    metadata.file = "Подписка.mdo".into();
    r.head.edges = vec![metadata];
    r.summary.edges = 1;
    let out = render(&r, 60_000);
    assert!(out.contains("edges: 1."));
    assert!(!out.contains("call sites: 1."));
}

#[test]
fn compact_project_keeps_five_blocks_with_warnings_and_long_settings_under_limit() {
    let mut r = report(ReportMode::Project);
    r.head_metrics.modules = (0..12).map(|i| metrics(&format!("М{i:02}"))).collect();
    r.settings.deviations = (0..30)
        .map(|i| Deviation {
            key: format!("public_api.methods.{i}"),
            default: "[]".into(),
            value: "Модуль.Метод,".repeat(1000),
        })
        .collect();
    r.findings = [Level::Block, Level::Warn]
        .into_iter()
        .flat_map(|level| {
            (0..25).map(move |i| {
                let mut f = finding(level.clone());
                f.title = "Check the removed method".into();
                f.message = format!("Метод{i:04} {}", "text ".repeat(1000));
                f.advice = Some("fix ".repeat(1000));
                f
            })
        })
        .collect();
    let out = render(&r, 4000);
    assert!(out.chars().count() <= 4000, "{}", out.chars().count());
    assert_eq!(out.matches("**What to do:**").count(), 5);
    assert!(out.contains("Метод0000"));
    assert!(out.contains("Метод0004"));
    assert!(out.contains("and 20 more - see the full architecture map"));
    assert!(out.contains("[Data (JSON)]"));
    assert!(out.contains("[Metrics guide]"));
    assert!(out.contains("revision fedcba98"));
}

fn split_report(count: usize) -> Report {
    let mut r = report(ReportMode::Diff);
    r.findings = (0..count)
        .map(|i| {
            let mut f = finding(Level::Warn);
            f.module = Some(key(&format!("Клиент{i:02}")));
            f.message =
                format!("`Клиент{i:02}`: individual warning. Reason for the increase: module Донор split.");
            f.cause = Some(FindingCause::ModuleSplit {
                donor: key("Донор"),
                parts: 8,
            });
            f.base_value = Some(2);
            f.value = Some(3);
            f
        })
        .collect();
    r
}

#[test]
fn split_causes_group_sort_cap_and_preserve_json_findings() {
    let mut r = split_report(12);
    r.findings[11].value = Some(5);
    let before = r.clone();
    let out = render(&r, 60_000);
    assert!(out.contains("Findings to check: 1**"));
    assert_eq!(
        out.lines()
            .find(|line| line.contains("As a result, 12 modules"))
            .map(|line| line
                .split(" `Расширение/src/CommonModules/Клиент/Module.bsl`, line 3")
                .next()
                .unwrap()
                .trim_end_matches(';')),
        Some(
            "- 🟡 Module `Донор` split into 8 parts. As a result, 12 modules now call several parts instead of one module and their Outgoing coupling increased: `Клиент11` 2 → 5, `Клиент00` 2 → 3, `Клиент01` 2 → 3, `Клиент02` 2 → 3, `Клиент03` 2 → 3 and 7 more."
        )
    );
    assert!(out.contains("`Клиент03` 2 → 3 and 7 more."));
    assert!(!out.contains("`Клиент04` 2 → 3"));
    assert_eq!(r, before);
    r.findings.reverse();
    assert_eq!(render(&r, 60_000), out);
    assert!(render(&r, 4000).contains("Findings to check: 1**"));
}

#[test]
fn split_groups_keep_levels_donors_and_singletons_separate() {
    let mut r = split_report(2);
    let out = render(&r, 60_000);
    assert!(out.contains("As a result, 2 modules"));
    assert!(out.contains("Findings to check: 1**"));
    r.findings[1].level = Level::Block;
    let out = render(&r, 60_000);
    assert!(out.contains("Merge blocked"));
    assert!(!out.contains("As a result, 2 modules"));
    assert!(out.contains("`Клиент00`: individual warning."));
    assert!(out.contains("`Клиент01`: individual warning."));
    r.findings[1].level = Level::Warn;
    r.findings[1].cause = Some(FindingCause::ModuleSplit {
        donor: key("Другой"),
        parts: 8,
    });
    assert!(render(&r, 60_000).contains("Findings to check: 2**"));
    r.findings.truncate(1);
    assert!(render(&r, 60_000).contains("`Клиент00`: individual warning. Reason for the increase:"));
}

#[test]
fn grouped_blocks_have_one_advice_and_count_as_one_during_shortening() {
    let mut r = split_report(12);
    for f in &mut r.findings {
        f.level = Level::Block;
    }
    let out = render(&r, 4000);
    assert_eq!(out.matches("**What to do:**").count(), 1);
    assert!(!out.contains("and 11 more - see the full architecture map"));
    assert!(out.chars().count() <= 4000);
    let mut more = r.findings.clone();
    for f in &mut more {
        f.cause = Some(FindingCause::ModuleSplit {
            donor: key("Другой"),
            parts: 3,
        });
    }
    r.findings.extend(more);
    assert_eq!(render(&r, 4000).matches("**What to do:**").count(), 2);
}

#[test]
fn grouped_items_drive_info_counts_rule_boundaries_and_list_shortening() {
    let mut r = split_report(2);
    for f in &mut r.findings {
        f.level = Level::Info;
    }
    assert!(render(&r, 60_000).contains("For information: 1"));
    r.findings[1].rule = "module-size".into();
    assert!(render(&r, 60_000).contains("For information: 2"));
    r.findings = (0..21)
        .flat_map(|i| {
            let mut members = split_report(2).findings;
            for f in &mut members {
                f.level = Level::Block;
                f.cause = Some(FindingCause::ModuleSplit {
                    donor: key(&format!("Донор{i:02}")),
                    parts: 8,
                });
            }
            members
        })
        .collect();
    let out = render(&r, 4000);
    assert!(out.chars().count() <= 4000);
    assert_eq!(out.matches("**What to do:**").count(), 5);
    assert!(out.contains("and 16 more - see the full architecture map"));
    assert!(out.contains("and 20 more**"));
}

#[test]
fn translated_manager_labels_preserve_export_duplicate_suppression() {
    for kind in [RemovedKind::Module, RemovedKind::Method] {
        let mut r = removed_export_report(kind.clone());
        let manager = ModuleKey::new("Расширение", "Document.Заказ", Some("ManagerModule"));
        let old = &mut r.base.as_mut().unwrap().modules[0];
        old.key = manager.clone();
        old.owner = "Document.Заказ".into();
        old.name = "Document.Заказ/ManagerModule".into();
        old.kind = ModuleKind::ManagerModule;
        let diff = r.diff.as_mut().unwrap();
        diff.removed_calls[0].module = "Документы.Заказ".into();
        for change in &mut diff.exports_changed {
            change.module = manager.clone();
        }
        for f in &mut r.findings {
            f.module = Some(manager.clone());
            f.message = f.message.replace("Старый", "Document.Заказ/Manager");
            if kind == RemovedKind::Module && f.rule == "removed-call" {
                f.message = "Module `Document.Заказ/Manager` was removed but is still called:".into();
            }
        }
        let out = render(&r, 60_000);
        assert!(out.contains("For information: 1"), "{out}");
        assert!(out.contains("Exported method `Document.Заказ/Manager.Другой`: body changed."));
        assert!(!out.contains("Exported method `Document.Заказ/Manager.Метод`: removed."));
        assert!(out.contains("Findings to check: 1**"));
    }
}

#[test]
fn export_suppression_resolves_each_receiver_on_a_shared_line() {
    let mut r = removed_export_report(RemovedKind::Module);
    r.base.as_mut().unwrap().modules.push(module("Другой"));
    let diff = r.diff.as_mut().unwrap();
    diff.removed_calls[0].method = "Первый".into();
    let mut other = diff.removed_calls[0].clone();
    other.module = "Другой".into();
    other.method = "Второй".into();
    diff.removed_calls.push(other);
    diff.exports_changed[0].method = "Второй".into();
    diff.exports_changed[0].callers_head.clear();
    r.findings[1].message = "Exported method `Старый.Второй`: removed.".into();
    let out = render(&r, 60_000);
    assert!(out.contains("Exported method `Старый.Второй`: removed."), "{out}");
    assert!(out.contains("For information: 2"));
    // A call to this method still suppresses the duplicate.
    r.diff.as_mut().unwrap().removed_calls[1].module = "Старый".into();
    let out = render(&r, 60_000);
    assert!(!out.contains("Exported method `Старый.Второй`: removed."));
    assert!(out.contains("For information: 1"));
}

#[test]
fn grouped_blocks_preserve_places_for_distinct_targets_on_the_same_line() {
    for count in [3, 11] {
        let mut r = split_report(2);
        r.head.modules = vec![module("Клиент00"), module("Клиент01")];
        r.findings[0].sites = vec![
            SiteRef {
                file: r.head.modules[0].path.clone(),
                line: 20
            };
            2
        ];
        r.findings[1].sites = (0..count - 2)
            .map(|i| SiteRef {
                file: r.head.modules[1].path.clone(),
                line: 30 + i,
            })
            .collect();
        for finding in &mut r.findings {
            finding.level = Level::Block;
        }
        let out = render(&r, 60_000);
        assert_eq!(out.matches("- 🔴 `Клиент00`, line 20").count(), 2);
        assert_eq!(out.matches("- 🔴 `Клиент").count(), count.min(10) as usize);
        assert_eq!(
            out.contains("and 1 more - see the full architecture map"),
            count == 11,
            "{out}"
        );
    }
}

#[test]
fn grouped_split_explanation_keeps_the_retained_donor() {
    let mut r = split_report(2);
    r.head_metrics.modules = (0..2)
        .map(|i| {
            let mut m = metrics(&format!("Клиент{i:02}"));
            m.callees = ["Донор", "ЧастьА"]
                .map(|n| CalleeUsage {
                    module: key(n),
                    sites: 1,
                })
                .into();
            m
        })
        .collect();
    let out = render(&r, 60_000);
    assert!(
        out.contains(
            "2 modules have added dependencies on its parts (callers still using the donor module: 2)"
        ),
        "{out}"
    );
    assert!(!out.contains("instead of one module"));
    assert!(!out.contains("several parts"));
    assert!(out.contains("Findings to check: 1**"));
}
