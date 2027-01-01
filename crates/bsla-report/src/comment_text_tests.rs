//! Comment text limits, grouping and ordering.
use super::*;
use bsla_core::label::{LabelContext, prose_parts};
use std::collections::BTreeSet;

fn render(report: &Report) -> String {
    render_comment(
        report,
        &CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    )
}

fn module(name: &str) -> Module {
    Module {
        key: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
        project: "Рабочий".into(),
        name: name.into(),
        owner: format!("CommonModule.{name}"),
        path: format!("{name}.bsl"),
        kind: ModuleKind::CommonModule,
        ..Default::default()
    }
}

fn export_report(classes: &[Compatibility]) -> Report {
    let module = module("Расчёты");
    let mut report = Report {
        mode: ReportMode::Diff,
        head: Snapshot {
            modules: vec![module.clone()],
            ..Default::default()
        },
        base: Some(Snapshot::default()),
        diff: Some(DiffResult::default()),
        ..Default::default()
    };
    let labels = LabelContext::new(&report.head, None);
    for (i, class) in classes.iter().enumerate() {
        let method = format!("Метод{i}");
        let sites = vec![SiteRef {
            file: module.path.clone(),
            line: 10 + u32::try_from(i).unwrap(),
        }];
        report.findings.push(Finding {
            rule: "export-changed".into(),
            module: Some(module.key.clone()),
            message: String::new(),
            sites: sites.clone(),
            ..Default::default()
        });
        report.diff.as_mut().unwrap().exports_changed.push(ExportChange {
            module: module.key.clone(),
            method,
            compatibility: class.clone(),
            change: if *class == Compatibility::BodyOnly {
                ExportChangeKind::BodyChanged
            } else {
                ExportChangeKind::SignatureChanged
            },
            callers_head: sites,
            ..Default::default()
        });
    }
    for (finding, change) in report
        .findings
        .iter_mut()
        .zip(&report.diff.as_ref().unwrap().exports_changed)
    {
        finding.message = bsla_core::export_text::message(
            &report.head,
            report.base.as_ref(),
            report.diff.as_ref(),
            change,
            &labels,
        );
    }
    report
}

#[test]
fn export_groups_require_two_members_same_module_level_and_class() {
    let one = export_report(&[Compatibility::BodyOnly]);
    assert_eq!(presentation(&one), one.findings);
    let report = export_report(&[Compatibility::BodyOnly, Compatibility::BodyOnly]);
    let original = crate::render_json(&report);
    let presented = presentation(&report);
    assert_eq!(presented.len(), 1);
    assert_eq!(
        presented[0].message,
        "In `Расчёты`, 2 exported methods (only the body changed): `Метод0`, `Метод1`. Call sites in base: 0 (tests: 0), in head: 2 (tests: 0)."
    );
    assert_eq!(
        presented[0].sites,
        report
            .findings
            .iter()
            .flat_map(|f| f.sites.clone())
            .collect::<Vec<_>>()
    );
    assert!(render(&report).contains("For information: 1"));
    assert_eq!(crate::render_json(&report), original);
    let mut different = export_report(&[Compatibility::BodyOnly, Compatibility::Compatible]);
    assert_eq!(presentation(&different).len(), 2);
    different.diff.as_mut().unwrap().exports_changed[1].compatibility = Compatibility::BodyOnly;
    different.findings[1].level = Level::Warn;
    assert_eq!(presentation(&different).len(), 2);
    let mut branches = export_report(&[Compatibility::BodyOnly, Compatibility::Compatible]);
    branches.diff.as_mut().unwrap().exports_changed[1].method = "Метод0".into();
    branches.findings[1].message = bsla_core::export_text::message(
        &branches.head,
        branches.base.as_ref(),
        branches.diff.as_ref(),
        &branches.diff.as_ref().unwrap().exports_changed[1],
        &LabelContext::new(&branches.head, None),
    );
    assert_eq!(presentation(&branches).len(), 2);
    let signatures = export_report(&[Compatibility::Compatible, Compatibility::Incompatible]);
    assert_eq!(presentation(&signatures).len(), 2);
    different.findings[1].level = Level::Info;
    different.findings[1].module = Some(module("Другой").key);
    assert_eq!(presentation(&different).len(), 2);
}

#[test]
fn module_size_is_hidden_only_for_a_god_finding_of_the_same_module() {
    let a = module("А").key;
    let b = module("Б").key;
    let report = Report {
        findings: vec![
            Finding {
                rule: "god-module".into(),
                module: Some(a.clone()),
                level: Level::Warn,
                message: "А is overloaded.".into(),
                ..Default::default()
            },
            Finding {
                rule: "module-size".into(),
                module: Some(a),
                level: Level::Warn,
                message: "А is large.".into(),
                ..Default::default()
            },
            Finding {
                rule: "module-size".into(),
                module: Some(b),
                level: Level::Warn,
                message: "Б is large.".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let before = crate::render_json(&report);
    let output = render(&report);
    assert!(!output.contains("А is large."));
    assert!(output.contains("Б is large."));
    assert!(output.contains("Findings to check: 2"));
    assert_eq!(report.findings.len(), 3);
    assert_eq!(crate::render_json(&report), before);
    let mut no_god = report;
    no_god.findings.remove(0);
    assert_eq!(presentation(&no_god).len(), 2);
}

#[test]
fn cycles_sort_by_numeric_value_40_before_5_then_text() {
    let report = Report {
        findings: [(5, "А: cycle 5."), (40, "Я: cycle 40."), (5, "Б: cycle 5.")]
            .into_iter()
            .map(|(value, text)| Finding {
                rule: "new-cycle".into(),
                level: Level::Warn,
                value: Some(value),
                message: text.into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let output = render(&report);
    assert!(output.find("Я: cycle 40.").unwrap() < output.find("А: cycle 5.").unwrap());
    assert!(output.find("А: cycle 5.").unwrap() < output.find("Б: cycle 5.").unwrap());
}

#[test]
fn text_guard_detects_each_contract_violation_and_accepts_boundaries() {
    assert_eq!(violations(&"é".repeat(600), 600), BTreeSet::new());
    assert_eq!(violations(&"é".repeat(601), 600), BTreeSet::from(["length"]));
    assert_eq!(violations(&"é".repeat(301), 300), BTreeSet::from(["length"]));
    assert_eq!(violations("`А`, `Б`, `В` and 1 more", 600), BTreeSet::new());
    assert_eq!(violations("`А`, `Б`, `В`, `Г`", 600), BTreeSet::from(["list"]));
    assert_eq!(violations("Share 94,7%.", 600), BTreeSet::from(["decimal comma"]));
    assert_eq!(violations("Share 94.7%, strength 0.59.", 600), BTreeSet::new());
    // Reject a dash between clauses but allow it for a missing value.
    assert_eq!(
        violations("Module changed — did you check?", 600),
        BTreeSet::from(["em dash"])
    );
    assert_eq!(
        violations("Module changed - did you check?", 600),
        BTreeSet::new()
    );
    assert_eq!(violations("Instability 0.50 (was —).", 600), BTreeSet::new());
    for phrase in [
        "Client extensions in other repositories may call them.",
        "Client extensions in other repositories may call it.",
    ] {
        assert_eq!(
            violations(&format!("{phrase} {phrase}"), 600),
            BTreeSet::from(["repetition"])
        );
    }
    let phrase = "third-party extensions may call this procedure";
    assert_eq!(
        violations(&format!("First {phrase}, then {phrase}."), 600),
        BTreeSet::from(["repetition"])
    );
    assert_eq!(
        violations("Analyzer 0.2.0, BSL Language Server 1.1.0-rc.10.", 600),
        BTreeSet::new()
    );
}

#[test]
fn guard_recognizes_semicolons_parenthetical_counts_and_numeric_records() {
    assert_eq!(
        violations("`А` → `Б` → `В` → `Г` → `Д` → `Е`", 600),
        BTreeSet::new()
    );
    for text in [
        "(`Б`; `В`; `Г`; `Д`)",
        "`А` (9 of 14 changes), `Б` (9 of 14), `В` (8 of 14), `Г` (7 of 14)",
        "`А` 1 -> 2, `Б` 2 -> 3, `В` 3 -> 4, `Г` 4 -> 5, `Д` 5 -> 6, `Е` 6 -> 7",
        "`А` 1 → 2, `Б` 2 → 3, `В` 3 → 4, `Г` 4 → 5, `Д` 5 → 6, `Е` 6 → 7",
        "`А` 1, `Б` 2, `В` 3, `Г` 4, `Д` 5, `Е` 6",
    ] {
        assert_eq!(violations(text, 600), BTreeSet::from(["list"]), "{text}");
    }
    assert_eq!(
        violations(
            "`А` 1 → 2, `Б` 2 → 3, `В` 3 → 4, `Г` 4 → 5, `Д` 5 → 6 and 1 more",
            600
        ),
        BTreeSet::new()
    );
    assert_eq!(
        violations("`А` 1, `Б` 2, `В` 3, `Г` 4, `Д` 5 and 1 more", 600),
        BTreeSet::new()
    );
    for text in ["Description (`А`", "Description `unclosed"] {
        assert_eq!(violations(text, 600), BTreeSet::from(["truncation"]), "{text}");
    }
    assert_eq!(
        violations("Description (`А`) ... - see the full architecture map", 600),
        BTreeSet::new()
    );
}

#[test]
fn export_groups_keep_both_revision_counts_and_separate_additions_from_signatures() {
    let mut report = export_report(&vec![Compatibility::Compatible; 4]);
    let test = Module {
        role: ProjectRole::Test,
        ..module("Тесты")
    };
    report.base.as_mut().unwrap().modules.push(test.clone());
    report.head.modules.push(test.clone());
    for (i, change) in report
        .diff
        .as_mut()
        .unwrap()
        .exports_changed
        .iter_mut()
        .enumerate()
    {
        if i < 2 {
            change.change = ExportChangeKind::Added;
        }
        change.callers_base = vec![
            SiteRef {
                file: test.path.clone(),
                line: 1
            };
            i
        ];
    }
    let labels = LabelContext::new(&report.head, report.base.as_ref());
    for (f, c) in report
        .findings
        .iter_mut()
        .zip(&report.diff.as_ref().unwrap().exports_changed)
    {
        f.message = bsla_core::export_text::message(
            &report.head,
            report.base.as_ref(),
            report.diff.as_ref(),
            c,
            &labels,
        );
    }
    let presented = presentation(&report);
    assert_eq!(presented.len(), 2);
    assert_eq!(
        presented[1].message,
        "In `Расчёты`, 2 exported methods (added): `Метод0`, `Метод1`. Call sites in base: 1 (tests: 1), in head: 2 (tests: 0)."
    );
    assert_eq!(
        presented[0].message,
        "In `Расчёты`, 2 exported methods (compatible signature change): `Метод2`, `Метод3`. Call sites in base: 5 (tests: 5), in head: 2 (tests: 0)."
    );
}

#[test]
fn project_dynamic_count_is_printed_once_and_diff_keeps_the_service_count() {
    let mut report = Report {
        mode: ReportMode::Project,
        head: Snapshot {
            unresolved: vec![comment_text_guard::unresolved(); 47],
            ..Default::default()
        },
        ..Default::default()
    };
    let text = render(&report);
    assert_eq!(
        text.matches("dynamic calls unresolved by static analysis: 47")
            .count(),
        1
    );
    assert!(
        !text
            .split("<summary>Details</summary>")
            .nth(1)
            .unwrap()
            .contains("dynamic")
    );
    report.mode = ReportMode::Diff;
    let text = render(&report);
    assert!(text.contains("47 new dynamic calls"));
}

#[test]
fn representative_reports_both_modes_pass_the_text_guard() {
    let samples: BTreeMap<String, Report> =
        serde_json::from_str(include_str!("../tests/fixtures/reference-reports.json")).unwrap();
    for (name, report) in samples {
        assert_saved_sample_passes_guard(&name, &report);
    }
    // Apply the same checks to subsystem findings and summaries.
    for mode in [ReportMode::Diff, ReportMode::Project] {
        assert_quality_sample_passes_guard(mode);
    }
    assert_generated_texts_pass_guard();
}

fn assert_saved_sample_passes_guard(name: &str, report: &Report) {
    for finding in &report.findings {
        super::comment_text_guard::assert_finding(finding, report.mode == ReportMode::Project);
        assert_eq!(violations(&finding.message, 600), BTreeSet::new(), "{name}");
        assert_eq!(
            violations(finding.advice.as_deref().unwrap_or(""), 600),
            BTreeSet::new(),
            "{name}"
        );
    }
    for check in &report.checks {
        assert_eq!(violations(&check.text, 600), BTreeSet::new(), "{name}");
    }
    // Check each saved report in its original mode.
    // For generated findings in both modes, see
    // bsla-rules::tests::rule_texts_use_shared_labels_for_documents_and_common_modules.
    let project = report.mode == ReportMode::Project;
    let output = render(report);
    for line in output.lines().take_while(|l| !l.contains("<summary>Details")) {
        if line.starts_with('|') || line.starts_with("Key:") {
            continue;
        }
        assert_eq!(
            violations(line, if project { 300 } else { 600 }),
            BTreeSet::new(),
            "{name}: {line}"
        );
        assert!(
            !line.contains("CommonModule.") && !line.contains("ManagerModule"),
            "{line}"
        );
    }
    if project {
        assert_eq!(output.matches("History:").count(), 1);
    }
}

fn assert_quality_sample_passes_guard(mode: ReportMode) {
    let project = mode == ReportMode::Project;
    let sample = shared_quality_sample(mode);
    for finding in sample.findings.iter().chain(presentation(&sample).iter()) {
        super::comment_text_guard::assert_finding(finding, project);
    }
    let output = render(&sample);
    for line in output.lines().take_while(|l| !l.contains("<summary>Details")) {
        if line.starts_with('|') || line.starts_with("Key:") {
            continue;
        }
        assert_eq!(
            violations(line, if project { 300 } else { 600 }),
            BTreeSet::new(),
            "{line}"
        );
    }
    if project {
        assert_quality_summary_lists(&crate::summary::families(&sample));
    } else {
        assert_eq!(
            output
                .matches("New objects (8): `Заплаты0`, `Заплаты1`, `Заплаты2` and 5 more")
                .count(),
            1,
            "{output}"
        );
        // Eight no-subsystem findings form one warning, subsystem-cohesion another. Exclude info.
        assert!(output.contains("Findings to check: 2**"), "{output}");
    }
}

/// Allow up to five entries per list and ten per family.
fn assert_quality_summary_lists(summary: &str) {
    let quality = summary
        .split("\n\n")
        .find(|block| block.starts_with("Subsystem quality:"))
        .unwrap();
    let records = quality
        .lines()
        .filter(|l| l.starts_with("- ") && !l.starts_with("- and "))
        .count();
    assert_eq!(records, 10, "{quality}");
    for list in quality.split('\n').filter(|l| l.ends_with(':')) {
        let shown = quality
            .split(&format!("{list}\n"))
            .nth(1)
            .unwrap()
            .lines()
            .take_while(|l| l.starts_with("- ") && !l.starts_with("- and "))
            .count();
        assert!((1..=5).contains(&shown), "{list}: {quality}");
    }
    assert!(quality.contains("- `Продажи0`: 46.3%"), "{quality}");
    assert!(quality.contains("strength 0.63"), "{quality}");
    assert!(
        !quality.contains("0,6")
            && !quality.contains("46,3")
            && !quality.contains("46,2")
            && !quality.contains("46.2"),
        "{quality}"
    );
}

fn assert_generated_texts_pass_guard() {
    let mut numbers = Report {
        mode: ReportMode::Project,
        history: Some(HistoryInfo {
            since: "2025-12-04".into(),
            until: "2026-12-04".into(),
            commits_used: 1000,
            commits_with_task: 947,
            pairs: vec![ChangePair {
                a: module("А").key,
                b: module("Б").key,
                shared: 5,
                degree: 0.5946,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    numbers.head_metrics.components.coverage.objects = 1000;
    numbers.head_metrics.components.coverage.objects_in_own = 947;
    for line in crate::summary::families(&numbers).lines() {
        assert_eq!(violations(line, 300), BTreeSet::new(), "{line}");
    }
    let long = Report {
        findings: vec![Finding {
            rule: "ce".into(),
            message: "é".repeat(601),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(violations(&presentation(&long)[0].message, 600), BTreeSet::new());
    let grouped = export_report(&vec![Compatibility::BodyOnly; 7]);
    for finding in presentation(&grouped) {
        assert_eq!(violations(&finding.message, 600), BTreeSet::new());
    }
}

// Subsystem samples and interface usage tests.
#[path = "comment_share_tests.rs"]
mod share_tests;
use share_tests::shared_quality_sample;

#[test]
#[ignore = "requires CLI reports in BSLA_TEXT_REPORTS"]
fn actual_cli_reports_pass_text_guard() {
    fn reports(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(bsla_core::fs::extended(dir)).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                reports(&entry.path(), files);
            } else if entry.file_name() == "architecture.json" {
                files.push(entry.path());
            }
        }
    }
    let Some(root) = std::env::var_os("BSLA_TEXT_REPORTS") else {
        eprintln!("Skipping: BSLA_TEXT_REPORTS is unset");
        return;
    };
    let mut files = Vec::new();
    reports(std::path::Path::new(&root), &mut files);
    files.sort();
    assert!(!files.is_empty(), "Directory must contain CLI reports");
    for file in &files {
        let report = crate::parse_report(&bsla_core::fs::read_text(file).unwrap()).unwrap();
        for finding in report.findings.iter().chain(presentation(&report).iter()) {
            for text in [
                &finding.title,
                &finding.message,
                finding.advice.as_deref().unwrap_or(""),
            ] {
                assert_eq!(
                    violations(text, 600),
                    BTreeSet::new(),
                    "{}: {}: {text}",
                    file.display(),
                    finding.rule
                );
                if report.mode == ReportMode::Project {
                    let plain = prose_parts(text)
                        .into_iter()
                        .filter_map(|(code, part)| (!code).then_some(part))
                        .collect::<String>();
                    let plain = bsla_core::name::fold(&plain);
                    for event in ["appeared", "new", "added", "in this mr", "grew", "increased"] {
                        assert!(
                            !plain.contains(event),
                            "{}: {}: {text}",
                            file.display(),
                            finding.rule
                        );
                    }
                }
            }
        }
        for check in &report.checks {
            assert_eq!(
                violations(&check.text, 600),
                BTreeSet::new(),
                "{}: {}",
                file.display(),
                check.id
            );
        }
        if report.mode == ReportMode::Project {
            for line in crate::summary::families(&report).lines() {
                assert_eq!(
                    violations(line, 300),
                    BTreeSet::new(),
                    "{}: {line}",
                    file.display()
                );
            }
        }
    }
    eprintln!("CLI reports checked: {}", files.len());
}

#[test]
fn block_message_and_advice_share_one_600_character_budget() {
    let report = Report {
        findings: vec![Finding {
            level: Level::Block,
            message: (0..100).map(|i| format!("word{i}")).collect::<Vec<_>>().join(" "),
            advice: Some("advice ".repeat(34)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let output = render(&report);
    let message = output.lines().find(|s| s.starts_with("word0")).unwrap();
    let advice = output.lines().find(|s| s.starts_with("**What to do:**")).unwrap();
    assert!(message.chars().count() + advice.chars().count() + 4 <= 600);
    assert!(message.ends_with("... - see the full architecture map"));
    assert!(advice.ends_with("... - see the full architecture map"));
}

#[test]
fn conditional_export_groups_share_calls_and_agree_with_21_methods() {
    let mut report = export_report(&[Compatibility::BodyOnly, Compatibility::BodyOnly]);
    report.diff.as_mut().unwrap().exports_changed[1].method = "Метод0".into();
    report.findings[1].message = report.findings[0].message.clone();
    report.findings[0].sites = vec![report.findings[0].sites[0].clone(); 2];
    report.findings[1].sites = report.findings[0].sites.clone();
    for change in &mut report.diff.as_mut().unwrap().exports_changed {
        change.callers_head = report.findings[0].sites.clone();
    }
    for (finding, change) in report
        .findings
        .iter_mut()
        .zip(&report.diff.as_ref().unwrap().exports_changed)
    {
        finding.message = bsla_core::export_text::message(
            &report.head,
            report.base.as_ref(),
            report.diff.as_ref(),
            change,
            &LabelContext::new(&report.head, None),
        );
    }
    let before = crate::render_json(&report);
    let grouped = presentation(&report);
    assert_eq!(grouped.len(), 1);
    assert_eq!(grouped[0].sites, report.findings[0].sites);
    assert_eq!(
        grouped[0].message,
        "In `Расчёты`, 1 exported method (only the body changed): `Метод0`. Call sites in base: 0 (tests: 0), in head: 2 (tests: 0)."
    );
    assert_eq!(crate::render_json(&report), before);
    let many = export_report(&vec![Compatibility::BodyOnly; 21]);
    assert!(
        presentation(&many)[0]
            .message
            .contains("21 exported methods (only the body changed):")
    );
}

#[test]
fn split_groups_fit_long_labels_and_keep_the_exact_remainder() {
    let donor = module("Донор");
    let modules = (0..8)
        .map(|i| module(&format!("Клиент{i:02}{}", "Я".repeat(110))))
        .collect::<Vec<_>>();
    for (level, remaining) in [(Level::Warn, 5), (Level::Block, 6)] {
        let report = Report {
            head: Snapshot {
                modules: modules.iter().cloned().chain([donor.clone()]).collect(),
                ..Default::default()
            },
            findings: modules
                .iter()
                .map(|module| Finding {
                    rule: "ce".into(),
                    module: Some(module.key.clone()),
                    level: level.clone(),
                    base_value: Some(2),
                    value: Some(3),
                    cause: Some(FindingCause::ModuleSplit {
                        donor: donor.key.clone(),
                        parts: 8,
                    }),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let original = crate::render_json(&report);
        let grouped = presentation(&report);
        assert_eq!(grouped.len(), 1);
        assert!(grouped[0].message.ends_with(&format!("and {remaining} more.")));
        assert!(
            grouped[0].message.chars().count()
                <= bsla_core::boundaries::comment_text_budget(
                    level == Level::Block,
                    grouped[0].advice.as_deref(),
                )
        );
        assert_eq!(crate::render_json(&report), original);
    }
}

#[test]
fn outgoing_coupling_places_use_the_common_ten_site_renderer() {
    let caller = module("Клиент");
    let report = Report {
        head: Snapshot {
            modules: vec![caller.clone()],
            ..Default::default()
        },
        findings: vec![Finding {
            rule: "ce".into(),
            level: Level::Warn,
            module: Some(caller.key),
            message: "Increased coupling for `Клиент`.".into(),
            sites: (1..=11)
                .map(|line| SiteRef {
                    file: caller.path.clone(),
                    line,
                })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let original = crate::render_json(&report);
    let output = render(&report);
    assert!(!output.contains("`Клиент`, line 10"));
    assert!(!output.contains("`Клиент`, line 11"));
    assert_eq!(report.findings[0].sites.len(), 11);
    assert_eq!(crate::render_json(&report), original);
}

#[test]
fn hidden_size_preserves_the_maximum_level_and_block_verdict() {
    for (size, god, expected) in [
        (Level::Block, Level::Warn, Level::Block),
        (Level::Warn, Level::Info, Level::Warn),
        (Level::Info, Level::Block, Level::Block),
    ] {
        let report = Report {
            run_mode: RunMode::Block,
            findings: vec![
                Finding {
                    rule: "module-size".into(),
                    module: Some(module("А").key),
                    level: size,
                    ..Default::default()
                },
                Finding {
                    rule: "god-module".into(),
                    module: Some(module("А").key),
                    level: god,
                    title: "overloaded module".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let before = crate::render_json(&report);
        let presented = presentation(&report);
        assert_eq!(presented.len(), 1);
        assert_eq!(presented[0].level, expected);
        assert_eq!(
            render(&report).contains("Merge blocked"),
            expected == Level::Block
        );
        assert_eq!(crate::render_json(&report), before);
    }
}

#[test]
fn escaped_markdown_obeys_the_shared_message_and_advice_budget() {
    for level in [Level::Block, Level::Warn, Level::Info] {
        let report = Report {
            findings: vec![Finding {
                rule: "unparsed-file".into(),
                level: level.clone(),
                message: format!("Reason: {}", "&< ".repeat(160)),
                advice: Some("&< ".repeat(160)),
                ..Default::default()
            }],
            ..Default::default()
        };
        let output = render(&report);
        let message = output.lines().find(|l| l.contains("Reason:")).unwrap();
        let advice = output
            .lines()
            .find(|l| l.starts_with("**What to do:**"))
            .unwrap_or("");
        assert!(
            message.chars().count() + advice.chars().count() + 4 <= 600,
            "{output}"
        );
        assert!(message.contains("&amp;&lt;"));
        assert_eq!(output.contains("**What to do:**"), level == Level::Block);
    }
}

#[test]
fn guard_rejects_broken_word_code_and_parenthesis_before_remainder() {
    for text in [
        "Truncated tex... - see the full architecture map",
        "Method `Обновить ... - see the full architecture map",
        "Methods (12 total ... - see the full architecture map",
    ] {
        assert_eq!(violations(text, 600), BTreeSet::from(["truncation"]), "{text}");
    }
    assert_eq!(
        violations("Whole word ... - see the full architecture map", 600),
        BTreeSet::new()
    );
    assert_eq!(violations("Method `Обновить` (12 total).", 600), BTreeSet::new());
    assert_eq!(
        violations(
            "`А` Outgoing coupling 1 → 2, `Б` Outgoing coupling 2 → 3, `В` Outgoing coupling 3 → 4, `Г` Outgoing coupling 4 → 5, `Д` Outgoing coupling 5 → 6, `Е` Outgoing coupling 6 → 7.",
            600
        ),
        BTreeSet::from(["list"])
    );
}

#[test]
fn grouped_removed_moved_and_export_removed_methods_name_the_actual_change() {
    for (kind, phrase) in [
        (ExportChangeKind::Removed, "2 exported methods (removed)"),
        (ExportChangeKind::Moved, "2 exported methods (moved)"),
        (
            ExportChangeKind::ExportRemoved,
            "2 exported methods (no longer exported)",
        ),
    ] {
        let mut report = export_report(&[Compatibility::BodyOnly, Compatibility::BodyOnly]);
        let labels = LabelContext::new(&report.head, report.base.as_ref());
        for change in &mut report.diff.as_mut().unwrap().exports_changed {
            change.change = kind.clone();
            change.compatibility = Compatibility::NotApplicable;
        }
        for (finding, change) in report
            .findings
            .iter_mut()
            .zip(&report.diff.as_ref().unwrap().exports_changed)
        {
            finding.message = bsla_core::export_text::message(
                &report.head,
                report.base.as_ref(),
                report.diff.as_ref(),
                change,
                &labels,
            );
        }
        let presented = presentation(&report);
        assert_eq!(presented.len(), 1);
        assert_eq!(
            presented[0].message,
            format!(
                "In `Расчёты`, {phrase}: `Метод0`, `Метод1`. Call sites in base: 0 (tests: 0), in head: 2 (tests: 0)."
            )
        );
    }
}

#[test]
fn guard_counts_numeric_records_with_a_metric_word() {
    for metric in [
        "Ce",
        "Ca",
        "Outgoing coupling",
        "Incoming coupling",
        "Instability",
        "Cohesion",
    ] {
        for value in ["12 → 14", "12"] {
            let rows = ["А", "Б", "В", "Г", "Д", "Е"].map(|name| format!("`{name}` {metric} {value}"));
            assert_eq!(violations(&rows[..5].join(", "), 600), BTreeSet::new());
            assert_eq!(violations(&rows.join(", "), 600), BTreeSet::from(["list"]));
        }
    }
}

// Existing calls that became violations.
#[path = "comment_became_tests.rs"]
mod became_tests;
