#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]
//! Check subsystem quality settings by comparing two directories with a live BSL LS.
use bsla_core::{Report, fs};
use std::{path::Path, process::Command};

fn write_scene(root: &Path, scenario: &str) {
    let names = if scenario.starts_with("suggestion") {
        vec!["ЗаплатыА", "ЗаплатыБ", "ЗаплатыВ", "Первый", "Второй"]
    } else {
        vec!["А", "Б", "В", "Г"]
    };
    let mut configuration = String::from(
        "<Configuration uuid=\"11111111-1111-1111-1111-111111111111\"><name>Качество</name><extension/><scriptVariant>Russian</scriptVariant>",
    );
    for (i, name) in names.iter().enumerate() {
        configuration.push_str(&format!("<commonModules>CommonModule.{name}</commonModules>"));
        let mut body = String::from("Процедура Обработать() Экспорт\n");
        if scenario.starts_with("suggestion") && i >= 3 {
            for target in &names[..3] {
                body.push_str(&format!("{target}.Обработать();\n"));
            }
        } else if scenario == "calls_sites" && i < 2 {
            for _ in 0..5 {
                body.push_str(&format!("{}.Обработать();\n", names[i + 1]));
            }
        } else if scenario == "cohesion_threshold" {
            body.push_str("Выборка = Справочники.Товары.Выбрать();\n");
            if i == 0 || i == 2 {
                body.push_str(&format!("{}.Обработать();\n", names[i + 1]));
            }
        }
        body.push_str("КонецПроцедуры\n");
        let directory = root.join(format!("Рабочий/src/CommonModules/{name}"));
        fs::write_text(directory.join("Module.bsl"), &body).unwrap();
        fs::write_text(directory.join(format!("{name}.mdo")), &format!("<CommonModule uuid=\"22222222-2222-2222-2222-{i:012}\"><name>{name}</name><server>true</server></CommonModule>")).unwrap();
    }
    configuration.push_str("<subsystems>Subsystem.Корень</subsystems></Configuration>");
    fs::write_text(
        root.join("Рабочий/src/Configuration/Configuration.mdo"),
        &configuration,
    )
    .unwrap();
    let mut subsystem =
        String::from("<Subsystem uuid=\"33333333-3333-3333-3333-333333333333\"><name>Корень</name>");
    if scenario == "cohesion_threshold" || scenario == "container_placement" {
        for name in &names {
            subsystem.push_str(&format!("<content>CommonModule.{name}</content>"));
        }
    }
    if scenario == "container_placement" {
        subsystem.push_str("<subsystems>Subsystem.Лист</subsystems>");
        fs::write_text(
            root.join("Рабочий/src/Subsystems/Корень/Subsystems/Лист/Лист.mdo"),
            "<Subsystem uuid=\"44444444-4444-4444-4444-444444444444\"><name>Лист</name></Subsystem>",
        )
        .unwrap();
    }
    subsystem.push_str("</Subsystem>");
    fs::write_text(root.join("Рабочий/src/Subsystems/Корень/Корень.mdo"), &subsystem).unwrap();
}

#[test]
#[ignore = "Requires a live BSL LS: BSL_LS_JAR"]
fn diff_uses_head_components_settings_for_both_revisions_with_unchanged_code() {
    let Some(jar) = std::env::var_os("BSL_LS_JAR").filter(|p| !p.is_empty()) else {
        eprintln!("Skipped: BSL_LS_JAR is not set");
        return;
    };
    for (scenario, base_settings, head_settings, suggestions, unplaced) in [
        (
            "cohesion_threshold",
            "shared_data_max_users=5",
            "shared_data_max_users=2",
            0,
            0,
        ),
        (
            "suggestion_size",
            "suggest_min_objects=4",
            "suggest_min_objects=3",
            1,
            5,
        ),
        (
            "suggestion_ignore",
            "suggest_min_objects=3\nignore_suggestions=['Заплаты']",
            "suggest_min_objects=3\nignore_suggestions=[]",
            1,
            5,
        ),
        (
            "calls_sites",
            "suggest_min_objects=3\nsuggest_min_sites=6",
            "suggest_min_objects=3\nsuggest_min_sites=5",
            1,
            4,
        ),
        ("exempt", "exempt=[]", "exempt=['*']", 0, 0),
        (
            "container_placement",
            "container_is_placement=true",
            "container_is_placement=false",
            0,
            4,
        ),
        (
            "invalid_base",
            "shared_data_max_users='прежний формат'\nunknown=1",
            "shared_data_max_users=2",
            0,
            4,
        ),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let base = directory.path().join("base");
        let head = directory.path().join("head");
        write_scene(&base, scenario);
        write_scene(&head, scenario);
        for (root, settings) in [(&base, base_settings), (&head, head_settings)] {
            fs::write_text(
                root.join("bsl-architect.toml"),
                &format!("[components]\n{settings}\n"),
            )
            .unwrap();
        }
        let out = directory.path().join("out");
        let output = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .args(["diff", "--no-cache", "--no-history", "--lsp-jobs", "1", "--repo"])
            .arg(&head)
            .arg("--base-dir")
            .arg(&base)
            .arg("--out")
            .arg(&out)
            .arg("--bsl-ls-jar")
            .arg(&jar)
            .env("TMPDIR", directory.path())
            .env("TMP", directory.path())
            .env("TEMP", directory.path())
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{scenario}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report: Report =
            serde_json::from_str(&fs::read_text(out.join("architecture.json")).unwrap()).unwrap();
        assert_eq!(report.head.unparsed, vec![], "{scenario}");
        assert_eq!(report.base.as_ref().unwrap().unparsed, vec![], "{scenario}");
        assert_eq!(
            report.base_metrics.as_ref().unwrap().components,
            report.head_metrics.components,
            "{scenario}"
        );
        assert_eq!(
            report.head_metrics.components.suggestions.len(),
            suggestions,
            "{scenario}"
        );
        assert_eq!(
            report.head_metrics.components.unplaced.len(),
            unplaced,
            "{scenario}"
        );
        if scenario.starts_with("suggestion") {
            let suggestion = &report.head_metrics.components.suggestions[0];
            assert_eq!(suggestion.name, "Заплаты");
            assert_eq!(
                suggestion.objects,
                [
                    "Рабочий:CommonModule.ЗаплатыА",
                    "Рабочий:CommonModule.ЗаплатыБ",
                    "Рабочий:CommonModule.ЗаплатыВ"
                ]
            );
            assert_eq!((suggestion.shared_callers, suggestion.internal_sites), (2, 0));
        } else if scenario == "calls_sites" {
            let suggestion = &report.head_metrics.components.suggestions[0];
            assert_eq!(
                suggestion.objects,
                [
                    "Рабочий:CommonModule.А",
                    "Рабочий:CommonModule.Б",
                    "Рабочий:CommonModule.В"
                ]
            );
            assert_eq!(suggestion.internal_sites, 10);
        }
        if scenario == "cohesion_threshold" {
            assert_eq!(
                report.head_metrics.components.components[0].groups,
                vec![
                    vec!["Рабочий:CommonModule.А", "Рабочий:CommonModule.Б"],
                    vec!["Рабочий:CommonModule.В", "Рабочий:CommonModule.Г"]
                ]
            );
        }
        assert_eq!(
            report
                .findings
                .iter()
                .filter(|f| ["subsystem-cohesion", "subsystem-suggestion", "no-subsystem"]
                    .contains(&f.rule.as_str()))
                .map(|f| f.rule.as_str())
                .collect::<Vec<_>>(),
            Vec::<&str>::new(),
            "{scenario}"
        );
        assert!(
            !report.checks.iter().any(|c| c.id == "no-subsystem"),
            "{scenario}"
        );
        let diff = report.diff.unwrap();
        assert_eq!(
            (diff.modules_added, diff.modules_removed, diff.modules_changed),
            (vec![], vec![], vec![]),
            "{scenario}"
        );
        assert_eq!(diff.sites_added, vec![], "{scenario}");
    }
}
