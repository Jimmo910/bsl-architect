use super::*;

#[test]
fn incomplete_history_is_rejected_without_recovering_classification() {
    let report = Report {
        schema_version: SCHEMA_VERSION.into(),
        history: Some(HistoryInfo {
            modules: vec![ModuleHistory {
                commits: 248,
                tasks: 104,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let original = serde_json::to_value(report).unwrap();
    for (pointer, field) in [
        ("/history", "pairs"),
        ("/history/modules/0", "hotspot"),
        ("/history/modules/0", "pain"),
        ("/history/modules/0", "wide_commit_share"),
    ] {
        let mut value = original.clone();
        value
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(
            crate::parse_report(&value.to_string())
                .unwrap_err()
                .contains(field)
        );
    }
}

#[test]
fn calculated_empty_pairs_survive_round_trip_as_calculated_zero() {
    let report = Report {
        schema_version: SCHEMA_VERSION.into(),
        history: Some(HistoryInfo::default()),
        ..Default::default()
    };
    let parsed = crate::parse_report(&crate::render_json(&report)).unwrap();
    assert_eq!(parsed, report);
    let rows = summary(&parsed).join("\n");
    assert!(rows.contains("Strong pairs across families without a static link (0):\n- none"));
    assert!(!rows.contains("unavailable"));
}

#[test]
fn long_unavailable_reason_keeps_service_and_the_final_unicode_limit() {
    for mode in [ReportMode::Diff, ReportMode::Project] {
        let report = Report {
            schema_version: SCHEMA_VERSION.into(),
            diff: (mode == ReportMode::Diff).then(DiffResult::default),
            base: (mode == ReportMode::Diff).then(Snapshot::default),
            base_metrics: (mode == ReportMode::Diff).then(GraphMetrics::default),
            mode,
            history_note: Some(format!("reason {}", "<&_*😀\n".repeat(4100))),
            ..Default::default()
        };
        let report = crate::parse_report(&crate::render_json(&report)).unwrap();
        let rendered = crate::render_comment(
            &report,
            &crate::CommentOptions {
                artifacts_url: None,
                max_chars: 4000,
            },
        );
        assert!(rendered.chars().count() <= 4000, "{}", rendered.chars().count());
        assert!(rendered.contains("<summary>Details</summary>"));
        assert!(rendered.contains("History: reason"));
        assert!(rendered.ends_with("</details>\n"));
    }
}
#[test]
fn unavailable_empty_history_and_ten_physical_rows_for_the_family() {
    let mut report = Report {
        history_note: Some("shallow clone".into()),
        ..Default::default()
    };
    assert_eq!(summary(&report), vec!["History: shallow clone."]);
    report.history = Some(HistoryInfo::default());
    assert_eq!(summary(&report)[1], "Without a task number: 0/0 (—).");
    for n in 0..12 {
        let key = ModuleKey::new("П", &format!("CommonModule.М{n:02}"), None);
        report.head.modules.push(Module {
            key: key.clone(),
            name: format!("М{n:02}"),
            kind: ModuleKind::CommonModule,
            owner: format!("CommonModule.М{n:02}"),
            lines: 1000,
            ..Default::default()
        });
        report.history.as_mut().unwrap().modules.push(ModuleHistory {
            module: key,
            commits: 50,
            tasks: 3,
            hotspot: true,
            pain: true,
            ..Default::default()
        });
    }
    let rendered = crate::render_comment(
        &report,
        &crate::CommentOptions {
            artifacts_url: None,
            max_chars: 60_000,
        },
    );
    let history_start = rendered.find("History:").unwrap();
    let history_end = rendered[history_start..].find("\n\n").unwrap() + history_start;
    let rows = rendered[history_start..history_end].lines().collect::<Vec<_>>();
    assert_eq!(
        rows.iter()
            .filter(|row| row.starts_with("- ") && !row.starts_with("- and "))
            .count(),
        10,
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|row| row.starts_with("Strong pairs across families without a static link (0):"))
    );
    for title in ["Hotspots (12):", "Pain zone (12):", "Most distinct tasks (12):"] {
        let index = rows.iter().position(|row| row.starts_with(title)).unwrap();
        let hidden = |row: &str| {
            row.split("and ").nth(1).map_or(0, |tail| {
                tail.split_whitespace().next().unwrap().parse::<usize>().unwrap()
            })
        };
        let mut remaining = hidden(rows[index]);
        let mut visible = 0;
        for row in &rows[index + 1..] {
            if !row.starts_with("- ") {
                break;
            }
            if row.starts_with("- and ") {
                remaining += hidden(row);
            } else {
                visible += 1;
            }
        }
        assert!((1..=5).contains(&visible), "{title}: {rows:?}");
        assert_eq!(visible + remaining, 12, "{title}: {rows:?}");
    }
    assert_eq!(rendered.matches("History:").count(), 1);
    assert!(!rows.join("\n").contains("CommonModule."));
    report.history.as_mut().unwrap().commits_used = 10;
    report.history.as_mut().unwrap().commits_with_task = 8;
    assert_eq!(summary(&report)[1], "Without a task number: 2/10 (20.0%).");
}

#[test]
fn lists_rank_by_risk_tasks_and_keep_only_hidden_cross_family_pairs() {
    let mut report = Report::default();
    let a = ModuleKey::new("Проект", "CommonModule.А", None);
    let b = ModuleKey::new("Проект", "Document.Заказ", Some("ManagerModule"));
    let c = ModuleKey::new("Проект", "CommonModule.В", None);
    report.head.modules = vec![
        Module {
            key: a.clone(),
            project: "Проект".into(),
            owner: "CommonModule.А".into(),
            name: "А".into(),
            kind: ModuleKind::CommonModule,
            lines: 1000,
            ..Default::default()
        },
        Module {
            key: b.clone(),
            project: "Проект".into(),
            owner: "Document.Заказ".into(),
            part: Some("ManagerModule".into()),
            kind: ModuleKind::ManagerModule,
            lines: 2000,
            ..Default::default()
        },
        Module {
            key: c.clone(),
            project: "Проект".into(),
            owner: "CommonModule.В".into(),
            name: "В".into(),
            kind: ModuleKind::CommonModule,
            lines: 1000,
            ..Default::default()
        },
    ];
    report.head_metrics.modules = vec![
        ModuleMetrics {
            module: a.clone(),
            ca_files: 20,
            ..Default::default()
        },
        ModuleMetrics {
            module: b.clone(),
            ca_files: 5,
            ..Default::default()
        },
    ];
    report.history = Some(HistoryInfo {
        modules: vec![
            ModuleHistory {
                module: a.clone(),
                commits: 10,
                tasks: 3,
                hotspot: true,
                pain: true,
                ..Default::default()
            },
            ModuleHistory {
                module: b.clone(),
                commits: 6,
                tasks: 5,
                hotspot: true,
                pain: true,
                ..Default::default()
            },
            ModuleHistory {
                module: c.clone(),
                commits: 1,
                tasks: 1,
                ..Default::default()
            },
        ],
        pairs: vec![
            ChangePair {
                a: a.clone(),
                b: b.clone(),
                shared: 5,
                degree: 0.625,
                ..Default::default()
            },
            ChangePair {
                a,
                b: c.clone(),
                shared: 5,
                degree: 0.625,
                same_family: true,
                ..Default::default()
            },
            ChangePair {
                a: b,
                b: c,
                shared: 5,
                degree: 0.625,
                static_link: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    let rows = summary(&report);
    assert_eq!(rows[2], "Hotspots (2):");
    assert_eq!(
        rows[3],
        "- `Document.Заказ/Manager`: 6 changes, 5 tasks, 2000 lines, Incoming coupling 5."
    );
    assert_eq!(rows[5], "Pain zone (2):");
    assert_eq!(
        rows[6],
        "- `А`: 10 changes, 3 tasks, 1000 lines, Incoming coupling 20."
    );
    assert_eq!(rows[8], "Strong pairs across families without a static link (1):");
    assert_eq!(
        rows[9],
        "- `А` ↔ `Document.Заказ/Manager`: 5 shared changes, strength 0.63."
    );
    assert_eq!(rows[10], "Most distinct tasks (3):");
    assert_eq!(
        rows[11],
        "- `Document.Заказ/Manager`: 6 changes, 5 tasks, 2000 lines, Incoming coupling 5."
    );
    report.head.modules.reverse();
    report.head_metrics.modules.reverse();
    report.history.as_mut().unwrap().modules.reverse();
    assert_eq!(summary(&report), rows);
}

#[test]
fn service_history_requires_data_or_note_and_precedes_deviations() {
    let mut report = Report {
        mode: ReportMode::Diff,
        diff: Some(DiffResult::default()),
        ..Default::default()
    };
    report.settings.deviations.push(Deviation {
        key: "history.months".into(),
        default: "12".into(),
        value: "6".into(),
    });
    let render = |r: &Report| {
        crate::render_comment(
            r,
            &crate::CommentOptions {
                artifacts_url: None,
                max_chars: 60_000,
            },
        )
    };
    assert!(!render(&report).contains("History:"));
    report.history_note = Some("shallow clone".into());
    let unavailable = render(&report);
    assert!(unavailable.contains("History: shallow clone."));
    assert!(
        unavailable.find("History: shallow clone.").unwrap()
            < unavailable.find("Non-default settings").unwrap()
    );
    report.history_note = None;
    report.history = Some(HistoryInfo {
        since: "2025-12-04".into(),
        until: "2026-12-04".into(),
        commits_total: 12,
        commits_used: 10,
        commits_with_task: 8,
        ..Default::default()
    });
    let available = render(&report);
    let status =
        "History: 2025-12-04 to 2026-12-04. Commits: 12 total, 10 included, 8/10 with a task number (80.0%).";
    assert!(available.contains(status));
    assert!(available.find(status).unwrap() < available.find("Non-default settings").unwrap());
}

#[test]
fn task_ranking_counts_only_modules_with_tasks_and_explains_empty_window() {
    let mut report = Report {
        history: Some(HistoryInfo {
            commits_used: 5,
            commits_with_task: 3,
            ..Default::default()
        }),
        ..Default::default()
    };
    for (name, commits, tasks) in [("А", 2, 0), ("Б", 3, 2), ("В", 0, 0), ("Г", 1, 1)] {
        let key = ModuleKey::new("Проект", &format!("CommonModule.{name}"), None);
        report.head.modules.push(Module {
            key: key.clone(),
            kind: ModuleKind::CommonModule,
            owner: format!("CommonModule.{name}"),
            name: name.into(),
            ..Default::default()
        });
        report.history.as_mut().unwrap().modules.push(ModuleHistory {
            module: key,
            commits,
            tasks,
            ..Default::default()
        });
    }
    let rows = summary(&report);
    assert_eq!(rows[8], "Most distinct tasks (2):");
    assert_eq!(
        rows[9],
        "- `Б`: 3 changes, 2 tasks, 0 lines, Incoming coupling 0."
    );
    report.history.as_mut().unwrap().commits_with_task = 0;
    for module in &mut report.history.as_mut().unwrap().modules {
        module.tasks = 0;
    }
    let rows = summary(&report);
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[8], "None of the commits used for metrics have task numbers.");
    assert!(!rows.join("\n").contains("Most distinct tasks"));
}

#[test]
fn history_rounds_task_ratios_from_integer_counters() {
    let report = Report {
        history: Some(HistoryInfo {
            commits_used: 80,
            commits_with_task: 23,
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(status(&report).ends_with("23/80 with a task number (28.8%)."));
    assert_eq!(summary(&report)[1], "Without a task number: 57/80 (71.3%).");
}
