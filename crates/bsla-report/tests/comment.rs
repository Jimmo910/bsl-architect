#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use bsla_core::*;
use bsla_report::*;
use common::*;

fn options() -> CommentOptions {
    CommentOptions {
        artifacts_url: Some("https://example.test/artifacts".into()),
        max_chars: 60_000,
    }
}
fn render(r: &Report) -> String {
    render_comment(r, &options())
}

fn approved() -> Report {
    let mut r = report(ReportMode::Diff);
    r.tool.analyzer_version = "0.2.0".into();
    r.head.revision.sha = Some("5e6f7a8babcdef".into());
    r.base.as_mut().unwrap().revision.sha = Some("1a2b3c4dabcdef".into());
    r.head.unparsed.clear();
    r.base.as_mut().unwrap().unparsed.clear();
    r.head.discrepancies = (0..3).map(|_| r.head.discrepancies[0].clone()).collect();
    let names = [
        "ПадьЛуг_Завалы",
        "ПадьЛуг_ЗаплатыСборкаРезультат",
        "ПадьЛуг_ЗаплатыПакеты",
        "ОбработкаВСправочникахСервер",
    ];
    r.head.modules = names
        .map(|n| {
            let mut m = module(n);
            m.module_vars.clear();
            m
        })
        .into();
    r.head.modules[3].belonging = Belonging::Adopted;
    let mut tests = module("ОМ_ПадьЛуг_ЗаплатыСборкаРезультат");
    tests.project = "yaxunit".into();
    tests.role = ProjectRole::Test;
    tests.key = ModuleKey::new("yaxunit", &tests.owner, None);
    tests.path = "yaxunit/Module.bsl".into();
    r.head.modules.push(tests);
    let mut project = r.head.projects[0].clone();
    project.name = "yaxunit".into();
    project.role = ProjectRole::Test;
    r.head.projects.push(project);
    r.base.as_mut().unwrap().modules.clone_from(&r.head.modules);
    let data = [
        (686, 688, 8, 9, 1, 2, 1, 2, 3),
        (123, 123, 0, 0, 4, 8, 3, 6, 3),
        (197, 197, 0, 0, 14, 35, 15, 36, 5),
        (1019, 1019, 1, 0, 0, 0, 0, 0, 1),
    ];
    let mut deltas = Vec::new();
    for (i, (bl, hl, bc, hc, bf, bs, hf, hs, cohesion)) in data.into_iter().enumerate() {
        let mut b = metrics(names[i]);
        b.lines = bl;
        b.ce = bc;
        b.ca_files = bf;
        b.ca_sites = bs;
        b.lcom4 = cohesion;
        b.instability = (bc + bf > 0).then(|| f64::from(bc) / f64::from(bc + bf));
        let mut h = b.clone();
        h.lines = hl;
        h.ce = hc;
        h.ca_files = hf;
        h.ca_sites = hs;
        h.instability = (hc + hf > 0).then(|| f64::from(hc) / f64::from(hc + hf));
        deltas.push(MetricDelta {
            relation: if i < 2 {
                DeltaRelation::Changed
            } else {
                DeltaRelation::Neighbor
            },
            base_module: Some(key(names[i])),
            head_module: Some(key(names[i])),
            base: Some(b),
            head: Some(h),
        });
    }
    let d = r.diff.as_mut().unwrap();
    d.metric_deltas = deltas;
    d.modules_changed = names[..2].iter().map(|n| key(n)).collect();
    d.methods_moved.clear();
    d.unresolved_added.clear();
    d.cycles_added.clear();
    d.cycles_removed.clear();
    r.head_metrics.modules = d.metric_deltas.iter().filter_map(|d| d.head.clone()).collect();
    r.base_metrics.as_mut().unwrap().modules =
        d.metric_deltas.iter().filter_map(|d| d.base.clone()).collect();
    r.head_metrics.cycles.clear();
    r.base_metrics.as_mut().unwrap().cycles.clear();
    let target = "ПадьЛуг_ЗаплатыСборкаРезультат.ДобавитьКлючевоеСловоНеобходимые";
    let mut block = finding(Level::Block);
    block.rule = "removed-call".into();
    block.module = Some(key(names[1]));
    block.title = "removed method still called (5 call sites)".into();
    block.message = format!("This MR removes or renames `{target}`, but these calls remain:");
    block.advice = Some("restore the method or fix these calls.".into());
    block.sites = [(3, 94), (3, 388), (0, 660), (4, 75), (4, 106)]
        .map(|(i, line)| SiteRef {
            file: r.head.modules[i].path.clone(),
            line,
        })
        .into();
    r.diff.as_mut().unwrap().removed_calls = [(3, 94), (3, 388), (0, 660), (4, 75), (4, 106)]
        .map(|(i, line)| RemovedCall {
            kind: RemovedKind::Method,
            module: names[1].into(),
            method: "ДобавитьКлючевоеСловоНеобходимые".into(),
            file: r.head.modules[i].path.clone(),
            line,
            from_module: r.head.modules[i].key.clone(),
            from_method: None,
            ..Default::default()
        })
        .into();
    let mut ce = finding(Level::Warn);
    ce.module = Some(key(names[0]));
    ce.message = "`ПадьЛуг_Завалы` now depends on one more module (`ПадьЛуг_ЗаплатыПакеты`, line 345). Outgoing coupling 8 → 9.".into();
    ce.sites = vec![SiteRef {
        file: r.head.modules[0].path.clone(),
        line: 345,
    }];
    let mut unused = finding(Level::Warn);
    unused.rule = "unused-export".into();
    unused.module = Some(key(names[1]));
    unused.message = "New exported method `ПадьЛуг_ЗаплатыСборкаРезультат.ДобавитьКлючевоеСловоНеобходимыеПробное` (line 16) has no calls. Export may be unnecessary.".into();
    let mut info = block.clone();
    info.level = Level::Info;
    info.rule = "export-changed".into();
    info.message = format!("Exported method `{target}` was removed.");
    r.diff.as_mut().unwrap().exports_changed = vec![ExportChange {
        module: key(names[1]),
        method: "ДобавитьКлючевоеСловоНеобходимые".into(),
        change: ExportChangeKind::Removed,
        callers_base: block.sites.clone(),
        callers_head: block.sites.clone(),

        compatibility: Compatibility::Incompatible,
        ..Default::default()
    }];
    r.findings = vec![block, ce, unused, info];
    r.checks = [
        ("new-cycle", "No new dependency cycles."),
        ("modules", "No new or removed modules."),
        (
            "parse",
            "All files parsed. No unexplained discrepancies between sources.",
        ),
    ]
    .map(|(id, text)| Check {
        id: id.into(),
        text: text.into(),
    })
    .into();
    r
}

#[test]
fn approved_comment_matches_complete_reference() {
    let r = approved();
    assert_eq!(render(&r), include_str!("fixtures/diff-comment.md"));
    let mut warn = r;
    warn.run_mode = RunMode::Warn;
    assert_eq!(render(&warn), include_str!("fixtures/warn-comment.md"));
}

#[test]
fn full_warning_clean_info_and_partial_analysis_references() {
    // The pipeline test also passes these inputs through evaluate().
    let reports: std::collections::BTreeMap<String, Report> =
        serde_json::from_str(include_str!("fixtures/reference-reports.json")).unwrap();
    for (name, expected) in [
        ("warnings", include_str!("fixtures/warnings-comment.md")),
        ("clean", include_str!("fixtures/clean-comment.md")),
        ("info", include_str!("fixtures/info-comment.md")),
        ("partial", include_str!("fixtures/partial-comment.md")),
    ] {
        let r = &reports[name];
        assert_eq!(r.diff.as_ref().unwrap().removed_calls, vec![]);
        assert_eq!(r.head.unparsed.len(), usize::from(name == "partial"));
        assert_eq!(render(r), expected, "{name}");
    }
}

#[test]
fn table_colors_directions_instability_sizes_and_zero_thresholds() {
    let mut r = approved();
    r.findings.clear();
    r.checks.clear();
    let row = |out: String| {
        out.lines()
            .find(|s| s.starts_with("| `ПадьЛуг_Завалы`"))
            .unwrap()
            .to_string()
    };
    for (cohesion, color) in [(1, "🟢"), (2, "🟡"), (4, "🔴")] {
        r.head.modules[0].module_vars = module("Кеш").module_vars;
        let d = &mut r.diff.as_mut().unwrap().metric_deltas[0];
        d.head.as_mut().unwrap().lcom4 = cohesion;
        d.base.as_mut().unwrap().lcom4 = cohesion;
        assert!(row(render(&r)).ends_with(&format!("| {color} {cohesion} = |")));
    }
    r.head.modules[0].module_vars.clear();
    for (cohesion, expected) in [(5, "5 ↑ worse (was 4)"), (2, "2 ↓ better (was 4)"), (0, "—")] {
        r.diff.as_mut().unwrap().metric_deltas[0]
            .head
            .as_mut()
            .unwrap()
            .lcom4 = cohesion;
        assert!(row(render(&r)).ends_with(&format!("| {expected} |")));
    }
    for (base, head, expected) in [
        (Some(0.4), Some(0.9), "0.90 (was 0.40)"),
        (Some(1.0), None, "— (was 1.00)"),
        (None, Some(0.5), "0.50 (was —)"),
        (Some(0.5), Some(0.5), "0.50"),
    ] {
        let d = &mut r.diff.as_mut().unwrap().metric_deltas[0];
        d.base.as_mut().unwrap().instability = base;
        d.head.as_mut().unwrap().instability = head;
        assert!(row(render(&r)).contains(&format!("| {expected} |")));
    }
    for (base, head, expected) in [
        (1001, 1002, "🔴 1002 ↑ worse (was 1001)"),
        (1002, 999, "999 ↓ better (was 1002)"),
        (1001, 1001, "🔴 1001 ="),
        (998, 999, "999 (+1)"),
        (999, 998, "998 (-1)"),
        (998, 998, "998"),
    ] {
        let d = &mut r.diff.as_mut().unwrap().metric_deltas[0];
        d.base.as_mut().unwrap().lines = base;
        d.head.as_mut().unwrap().lines = head;
        assert!(row(render(&r)).contains(&format!("| {expected} |")));
    }
    r.settings.effective.thresholds.ce = 0;
    assert!(row(render(&r)).contains("| 9 ↑ worse (was 8) |"));
    r.head.modules[0].role = ProjectRole::Test;
    r.head.modules[0].project = "yaxunit".into();
    // The module role determines the test threshold even without a project entry.
    r.settings.effective.thresholds.ce = 6;
    r.settings.effective.thresholds_test.ce = Some(10);
    assert!(row(render(&r)).contains("| 🟡 9 ↑ worse (was 8) |"));
    r.settings.effective.thresholds_test.module_lines = Some(0);
    let d = &mut r.diff.as_mut().unwrap().metric_deltas[0];
    d.head.as_mut().unwrap().lines = 1200;
    d.base.as_mut().unwrap().lines = 1001;
    assert!(row(render(&r)).contains("| 1200 (+199) |"));
}

#[test]
fn list_and_table_caps_and_minimum_limit_preserve_five_blocks() {
    let mut r = approved();
    r.findings = vec![r.findings[1].clone(); 25];
    let out = render(&r);
    assert_eq!(out.matches("- 🟡 ").count(), 20);
    assert!(out.contains("and 5 more - see the full architecture map"));
    r.findings = vec![approved().findings[0].clone()];
    r.findings[0].sites = (1..=15)
        .map(|line| SiteRef {
            file: r.head.modules[0].path.clone(),
            line,
        })
        .collect();
    let out = render(&r);
    assert_eq!(out.matches("- 🔴 ").count(), 10);
    assert!(out.contains("and 5 more - see the full architecture map"));
    let d = r.diff.as_mut().unwrap();
    d.metric_deltas = vec![d.metric_deltas[0].clone(); 60];
    let out = render(&r);
    assert_eq!(out.matches("| `ПадьЛуг_Завалы`").count(), 50);
    assert!(out.contains("and 10 more - see the full architecture map"));
    r.findings = (0..1000)
        .map(|i| {
            let mut f = approved().findings[0].clone();
            f.message = format!("Calls to removed method `Метод{i:04}`:");
            f
        })
        .collect();
    let mut opt = options();
    opt.max_chars = 4000;
    let out = render_comment(&r, &opt);
    assert!(out.chars().count() <= 4000);
    assert!(out.contains("🔴 **Merge blocked:"));
    assert_eq!(out.matches("**What to do:**").count(), 5);
    assert!(out.contains("and 995 more - see the full architecture map"));
    assert!(out.contains("<summary>Details</summary>"));
    assert!(!out.contains("Coupling and Cohesion of affected modules"));
    assert_eq!(out, include_str!("fixtures/large-comment.md"));
}

#[test]
fn footer_zeros_deviations_links_and_deterministic_order() {
    let mut r = approved();
    let mut opt = options();
    opt.artifacts_url = None;
    let out = render_comment(&r, &opt);
    assert!(!out.contains("https://"));
    assert!(!out.contains("0 new dynamic"));
    r.diff.as_mut().unwrap().modules_added.push(key("Новый"));
    r.diff.as_mut().unwrap().unresolved_added.push(unresolved());
    r.settings.deviations.push(Deviation {
        key: "thresholds.ce".into(),
        default: "6".into(),
        value: "10".into(),
    });
    let out = render(&r);
    assert!(out.contains("Module changes: added 1."));
    assert!(out.contains("1 new dynamic call"));
    assert!(out.contains("| `thresholds.ce` | 6 | 10 |"));
    r.head.discrepancies[0].explained = None;
    assert!(render(&r).contains("Server: 3, 1 unexplained"));
    r.findings.reverse();
    r.diff.as_mut().unwrap().metric_deltas.reverse();
    r.findings[2].sites.reverse();
    assert_eq!(render(&r), out.replace("all explained", "1 unexplained"));
}

#[test]
fn project_has_verdict_top_ten_and_family_summaries() {
    let mut r = approved();
    r.mode = ReportMode::Project;
    r.diff = None;
    r.base = None;
    r.checks.clear();
    r.findings.clear();
    r.head_metrics.modules = (0..12)
        .map(|i| {
            let mut m = metrics(&format!("М{i:02}"));
            m.ce = i;
            m
        })
        .collect();
    let out = render(&r);
    assert!(out.contains("🟢 **No findings**"));
    assert!(out.contains("`М11`: Outgoing coupling 11"));
    assert!(!out.contains("`М01`:"));
    assert!(out.contains("and 7 more - see the full architecture map"));
    assert!(out.contains("Dependency cycles: 0."));
}

#[test]
fn coverage_outcomes_use_findings_for_both_job_modes() {
    for mode in [RunMode::Warn, RunMode::Block] {
        for (levels, expected) in [
            (vec![], "🟢 **No findings**"),
            (vec![Level::Info], "🟢 **No findings**"),
            (
                vec![Level::Warn, Level::Warn],
                "🟡 **Safe to merge. Findings to check: 2**",
            ),
            (
                vec![Level::Block, Level::Warn],
                if mode == RunMode::Block {
                    "🔴 **Merge blocked: check calls**"
                } else {
                    "🔴 **Fix required: check calls**"
                },
            ),
        ] {
            let mut r = approved();
            r.run_mode = mode.clone();
            // Stale counters must not determine the verdict.
            r.summary.findings_block = 99;
            r.findings = levels
                .into_iter()
                .map(|level| Finding {
                    level,
                    title: "check calls".into(),
                    message: "Check calls.".into(),
                    ..Default::default()
                })
                .collect();
            let out = render(&r);
            assert_eq!(out.lines().nth(1), Some(expected));
            assert_eq!(
                out.contains("Warning mode allows merging."),
                mode == RunMode::Warn && expected.starts_with('🔴')
            );
        }
    }
}

#[test]
fn coverage_unicode_lengths_and_omission_digit_boundaries() {
    for (total, hidden) in [(29, 9), (30, 10), (119, 99), (120, 100)] {
        let mut r = approved();
        r.findings = (0..total)
            .map(|i| Finding {
                level: Level::Warn,
                message: format!("Finding 🦉 {i:03}: {}", "check the café module. ".repeat(8)),
                ..Default::default()
            })
            .collect();
        let full = render(&r);
        assert_eq!(full.matches("- 🟡 Finding 🦉").count(), 20);
        assert_eq!(
            full.lines().find(|line| line.starts_with("- and ")),
            Some(format!("- and {hidden} more - see the full architecture map").as_str())
        );
        assert!(full.len() > full.chars().count());
        assert!(full.chars().count() >= 4000);
        let mut opt = options();
        opt.max_chars = full.chars().count();
        assert_eq!(render_comment(&r, &opt), full);
    }
}

#[test]
fn coverage_ten_thousand_findings_render_blocks_once() {
    let mut r = approved();
    r.findings = (0..10_000)
        .map(|i| Finding {
            level: if i < 3 {
                Level::Block
            } else if i < 30 {
                Level::Info
            } else {
                Level::Warn
            },
            title: "check calls".into(),
            message: format!("Finding {i:05}: check 🦉."),
            advice: Some("fix the calls.".into()),
            ..Default::default()
        })
        .collect();
    // Unit tests count how often each section is built.
    // comment::coverage_tests::ten_thousand_long_findings_build_each_full_section_once_during_reduction.
    let out = render(&r);
    for heading in [
        "🟡 **Worth checking (non-blocking)**",
        "🟢 **Passed checks**",
        "<summary>For information: 27</summary>",
        "<summary>Coupling and Cohesion of affected modules</summary>",
        "<summary>Details</summary>",
    ] {
        assert_eq!(out.matches(heading).count(), 1, "{heading}");
    }
    assert_eq!(out.matches("**What to do:**").count(), 3);
    assert_eq!(out.matches("- 🟡 Finding").count(), 20);
    assert!(out.contains("and 9950 more - see the full architecture map"));
    assert!(out.contains("and 7 more - see the full architecture map"));
}

#[test]
fn coverage_outgoing_growth_decline_zero_and_u32_extremes() {
    let mut r = approved();
    for (old, new, expected) in [
        (3, 5, "🟡 5 ↑ worse (was 3)"),
        (5, 3, "🟢 3 ↓ better (was 5)"),
        (3, 3, "🟢 3 ="),
        (0, u32::MAX, "🔴 4294967295 ↑ worse (was 0)"),
        (u32::MAX, 0, "🟢 0 ↓ better (was 4294967295)"),
    ] {
        let d = &mut r.diff.as_mut().unwrap().metric_deltas[0];
        d.base.as_mut().unwrap().ce = old;
        d.head.as_mut().unwrap().ce = new;
        d.base.as_mut().unwrap().instability = None;
        d.head.as_mut().unwrap().instability = None;
        d.base.as_mut().unwrap().lines = u32::MAX;
        d.head.as_mut().unwrap().lines = 0;
        let out = render(&r);
        let row = out
            .lines()
            .find(|line| line.starts_with("| `ПадьЛуг_Завалы`"))
            .unwrap();
        assert_eq!(
            row,
            format!(
                "| `ПадьЛуг_Завалы` | changed | 0 ↓ better (was 4294967295) | {expected} | 1 / 2 | — | 3 = |"
            )
        );
    }
}

#[test]
fn coverage_composition_counts_include_split_without_inventing_a_table_relation() {
    let mut r = approved();
    let d = r.diff.as_mut().unwrap();
    d.modules_added = vec![key("Новый")];
    d.modules_removed = vec![key("Старый")];
    d.modules_renamed = vec![Renamed {
        from: key("До"),
        to: key("После"),
        uuid: "uuid".into(),
    }];
    d.modules_split = vec![Split {
        from: key("Донор"),
        into: vec![key("ЧастьА"), key("ЧастьБ")],
        methods: 2,
    }];
    assert!(render(&r).contains("Module changes: added 1, removed 1, renamed 1, split 1.\n"));
}

#[test]
fn coverage_rule_ids_are_absent_and_setting_keys_remain_code_when_compact() {
    let r = approved();
    let assert_no_rule_ids = |out: &str| {
        // Skip link targets (architecture.html) and the name of the map: "architecture" is also a rule ID.
        let visible: Vec<_> = out
            .split("](")
            .enumerate()
            .map(|(i, part)| match part.split_once(')') {
                Some((_, rest)) if i > 0 => rest,
                _ => part,
            })
            .collect();
        let visible = visible.join("] ").replace("full architecture map", "full map");
        for forbidden in r.settings.effective.rules.keys() {
            assert!(
                !visible
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                    .any(|word| word == forbidden),
                "{forbidden}: {out}"
            );
        }
    };
    for rule in r.settings.effective.rules.keys() {
        for level in [Level::Block, Level::Warn, Level::Info] {
            let mut one = r.clone();
            one.findings = vec![Finding {
                rule: rule.clone(),
                level,
                title: "check the dependency".into(),
                message: "Check the dependency.".into(),
                advice: Some("fix the calls.".into()),
                ..Default::default()
            }];
            for max_chars in [4000, 60_000] {
                let out = render_comment(
                    &one,
                    &CommentOptions {
                        max_chars,
                        ..options()
                    },
                );
                assert!(out.contains("Check the dependency."));
                assert_no_rule_ids(&out);
            }
            // Force truncation of this rule's finding.
            one.diff.as_mut().unwrap().metric_deltas.clear();
            one.checks.clear();
            one.findings[0].message = format!("Check the dependency: {}", "details ".repeat(600));
            let out = render_comment(
                &one,
                &CommentOptions {
                    max_chars: 4000,
                    ..options()
                },
            );
            assert!(out.chars().count() <= 4000);
            // All rules use the same truncation logic.
            assert!(out.contains("Check the dependency:"));
            assert!(!out.contains(&one.findings[0].message));
            assert_no_rule_ids(&out);
        }
    }
    // Check setting keys separately from rule IDs.
    let mut settings = approved();
    settings.settings.deviations = vec![
        Deviation {
            key: "thresholds.module_lines".into(),
            default: "1000".into(),
            value: "1001,".repeat(1000),
        },
        Deviation {
            key: "thresholds.ce".into(),
            default: "6".into(),
            value: "10".into(),
        },
    ];
    let out = render_comment(
        &settings,
        &CommentOptions {
            artifacts_url: None,
            max_chars: 4000,
        },
    );
    assert!(out.contains("| `thresholds.module_lines` | 1000 |"));
    assert!(out.contains("| `thresholds.ce` | 6 | 10 |"));
    assert!(out.contains("<summary>Details</summary>"));
    assert!(out.contains("Non-default settings: 2"));
    let mut defaults = approved();
    defaults.settings.deviations.clear();
    assert!(!render(&defaults).contains("Non-default settings"));
}

#[test]
fn coverage_links_versions_and_revisions_are_exact() {
    let out = render(&approved());
    assert!(
        out.contains("Analyzer 0.2.0, BSL Language Server 1.1.0-rc.10, comparison 1a2b3c4d → 5e6f7a8b.\n")
    );
    assert!(out.contains("[Architecture map (HTML)](https://example.test/artifacts/architecture.html) · [Data (JSON)](https://example.test/artifacts/architecture.json) · [Metrics guide](https://example.test/artifacts/architecture.html#guide)\n"));
    assert!(!out.contains("5e6f7a8babcdef"));
}

#[test]
fn coverage_query_and_empty_project_have_exact_summaries() {
    let mut r = report(ReportMode::Query);
    let query = r.query.as_mut().unwrap();
    query.nodes = vec![query.nodes[0].clone(); 2];
    query.sites = vec![query.sites[0].clone(); 3];
    query.depth = 4;
    assert!(render(&r).contains("Roots: 1, nodes: 2, sites: 3, depth: 4.\n"));
    // Five long mandatory items force fallback truncation.
    r.findings = (0..5)
        .map(|i| Finding {
            level: Level::Block,
            title: "check calls".into(),
            message: format!("Item{i}: {}", "&".repeat(1000)),
            advice: Some("&".repeat(1000)),
            ..Default::default()
        })
        .collect();
    let compact = render_comment(
        &r,
        &CommentOptions {
            max_chars: 4000,
            ..options()
        },
    );
    assert!(compact.chars().count() <= 4000);
    assert_eq!(
        compact
            .matches("Roots: 1, nodes: 2, sites: 3, depth: 4.\n")
            .count(),
        1
    );
    assert_eq!(compact.matches("**What to do:**").count(), 5);
    for i in 0..5 {
        assert!(compact.contains(&format!("Item{i}:")));
    }
    r.query = None;
    assert!(!render(&r).contains("Roots:"));
    let mut empty = Report {
        mode: ReportMode::Project,
        ..Default::default()
    };
    empty.tool = r.tool;
    let out = render(&empty);
    assert!(out.starts_with(
        "<!-- bsl-architect:report -->\n🟢 **No findings**\n\nModules: 0, methods: 0, edges: 0.\n"
    ));
    assert!(!out.contains(" more -") && !out.contains("- and "));
    assert!(out.contains("revision unavailable."));
}

#[test]
fn coverage_project_top_ten_sort_ties_and_exact_hidden_count() {
    let mut r = approved();
    r.mode = ReportMode::Project;
    r.diff = None;
    r.head_metrics.modules = (0..12)
        .map(|i| ModuleMetrics {
            module: key(&format!("М{i:02}")),
            ce: if i == 0 { 11 } else { i },
            ..Default::default()
        })
        .collect();
    r.head_metrics.modules.reverse();
    let out = render(&r);
    let rows: Vec<_> = out.lines().filter(|line| line.starts_with("- `М")).collect();
    let expected: Vec<_> = [0, 11, 10, 9, 8]
        .into_iter()
        .map(|i| {
            format!(
                "- `М{i:02}`: Outgoing coupling {}, Incoming coupling 0 / 0, Instability —, Cohesion —.",
                if i == 0 { 11 } else { i }
            )
        })
        .collect();
    assert_eq!(rows, expected);
    assert!(out.contains("and 7 more - see the full architecture map"));
}

#[test]
fn coverage_dynamic_counts_distinguish_diff_from_project_and_no_false_green_check() {
    let mut r = approved();
    r.head.unresolved = vec![unresolved(); 3];
    r.diff.as_mut().unwrap().unresolved_added = vec![unresolved()];
    r.head.discrepancies[0].explained = None;
    let out = render(&r);
    assert!(out.contains("Unresolved by static analysis: 1 new dynamic call.\n"));
    assert!(out.contains("Server: 3, 1 unexplained."));
    assert!(!out.contains("No calls to removed methods or modules."));
    assert_eq!(r.diff.as_ref().unwrap().removed_calls.len(), 5);
    r.mode = ReportMode::Project;
    r.diff = None;
    assert!(render(&r).contains("dynamic calls unresolved by static analysis: 3."));
}

#[test]
fn coverage_every_limit_from_4000_preserves_marker_verdict_footer_and_utf8() {
    let mut r = approved();
    r.findings = (0..25)
        .map(|i| Finding {
            level: Level::Block,
            title: "check calls".into(),
            message: format!("Item{i:02}: {}", "More details 🦉 ".repeat(6)),
            advice: Some("fix the calls.".into()),
            ..Default::default()
        })
        .collect();
    let full = render(&r);
    for limit in 4000..=full.chars().count() + 1 {
        let out = render_comment(
            &r,
            &CommentOptions {
                max_chars: limit,
                ..options()
            },
        );
        assert!(out.chars().count() <= limit, "{limit}");
        assert!(
            out.starts_with("<!-- bsl-architect:report -->\n🔴 **Merge blocked: check calls and 24 more**\n")
        );
        assert_eq!(String::from_utf8(out.as_bytes().to_vec()).unwrap(), out);
        for i in 0..5 {
            assert!(out.contains(&format!("Item{i:02}:")));
        }
        assert_eq!(out.matches("<summary>Details</summary>").count(), 1);
        assert!(out.contains("comparison 1a2b3c4d → 5e6f7a8b."));
        if limit >= full.chars().count() {
            assert_eq!(out, full);
        }
    }
}

#[test]
fn coverage_short_log_is_five_lines_with_reason_last_in_every_mode() {
    for (mode, label) in [
        (ReportMode::Project, "entire project"),
        (ReportMode::Diff, "MR diff"),
        (ReportMode::Query, "query"),
    ] {
        for (run_mode, run) in [(RunMode::Warn, "warn"), (RunMode::Block, "block")] {
            let mut r = report(mode.clone());
            r.run_mode = run_mode;
            // Coverage and graph counts precede the five summary lines.
            let components = if mode == ReportMode::Project {
                "Subsystems: own 0, components 0, containers 0. Objects: 0 total, in own subsystems 0/0 (—), in components 0, only in containers 0, only in adopted subsystems 0, unassigned 0.\nComponents: 0, dependencies: 0, mutual pairs: 0, cycles: 0, contract violations: 0.\n"
            } else {
                ""
            };
            for (code, reason, expected) in [
                (0, "No findings", "No findings"),
                (74, "Warnings present", "Warnings present"),
                (1, "Blocking rules violated", "Blocking rules violated"),
                (1, "BSL LS\nserver\rerror", "BSL LS server error"),
            ] {
                r.summary.exit_code = code;
                r.summary.exit_reason = reason.into();
                assert_eq!(
                    render_summary(&r),
                    format!(
                        "{components}Mode: {label} ({run})\nModules: 1, methods: 1, edges: 1, cycles: 1\nFindings: info 0, warn 1, block 0\nUnresolved by static analysis: 1, unparsed files: 1, unexplained discrepancies: 0\nExit code: {code} - {expected}\n"
                    )
                );
                assert_eq!(
                    render_summary(&r).lines().count(),
                    if mode == ReportMode::Project { 7 } else { 5 }
                );
            }
        }
    }
}

#[test]
fn coverage_project_exports_sum_exceeds_u32_without_overflow() {
    let mut r = Report {
        mode: ReportMode::Project,
        ..Default::default()
    };
    r.head_metrics.modules = vec![
        ModuleMetrics {
            module: key("Первый"),
            exports: u32::MAX,
            ..Default::default()
        },
        ModuleMetrics {
            module: key("Второй"),
            exports: 1,
            ..Default::default()
        },
    ];
    assert!(render(&r).contains("Exported methods: 4294967296, without external production calls: 0.\n"));
}

#[test]
fn coverage_compact_keeps_all_artifact_links_when_the_finished_comment_fits() {
    let mut r = approved();
    r.findings = (0..5)
        .map(|i| Finding {
            level: Level::Block,
            title: "check calls".into(),
            message: format!("Item{i}: {}", "é".repeat(1500)),
            ..Default::default()
        })
        .collect();
    let url = format!("https://example.test/{}", "a".repeat(329));
    assert_eq!(url.chars().count(), 350);
    let out = render_comment(
        &r,
        &CommentOptions {
            artifacts_url: Some(url.clone()),
            max_chars: 4000,
        },
    );
    assert!(out.chars().count() <= 4000);
    for (label, path) in [
        ("Architecture map (HTML)", "architecture.html"),
        ("Data (JSON)", "architecture.json"),
        ("Metrics guide", "architecture.html#guide"),
    ] {
        assert!(out.contains(&format!("[{label}]({url}/{path})")), "{out}");
    }
    assert!(!out.contains("See the full report for artifact links"));
    let huge = render_comment(
        &r,
        &CommentOptions {
            artifacts_url: Some("https://example.test/".to_string() + &"a".repeat(4000)),
            max_chars: 4000,
        },
    );
    assert!(huge.chars().count() <= 4000);
    assert!(huge.contains("See the full report for artifact links"));
}
