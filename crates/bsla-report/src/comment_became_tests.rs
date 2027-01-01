//! Existing calls that become violations after an MR.
use super::*;

/// Check each rule with one and two sites in both findings and rendered comments.
/// After a period, capitalize the list without changing code labels.
/// Only overridable-call includes calls from test projects.
#[test]
fn became_violation_texts_pass_the_text_guard() {
    const API: &str = "Internal method `Обмен.Внутренний` is in region `СлужебныеПроцедурыИФункции`. ";
    const ARCHITECTURE: &str = "Contract `Запрет` violated: forbidden direction: `Низ` must not call `Верх` (call from `Второй` to `Первый`). ";
    let texts = [
        ("api-visibility", format!("{API}An existing call from another module became a violation in this MR. A caller or callee moved, a module was renamed, or a method region or subsystem membership changed."), 1),
        ("api-visibility", format!("{API}Existing calls from other modules became violations in this MR. A caller or callee moved, a module was renamed, or a method region or subsystem membership changed."), 2),
        ("overridable-call", "Only its own library should call an overridable module. Here, an existing call to `ОбменПереопределяемый.Дополнить` from another library became a violation in this MR because a caller or callee moved or a module was renamed.".into(), 1),
        ("overridable-call", "Only its own library should call an overridable module. Here, existing calls to `ОбменПереопределяемый.Дополнить`, `ОбменПереопределяемый.Получить` from other libraries became violations in this MR because a caller or callee moved or a module was renamed.".into(), 2),
        ("architecture", format!("{ARCHITECTURE}An existing call became a violation in this MR because a caller or callee moved or subsystem membership changed."), 1),
        ("architecture", format!("{ARCHITECTURE}Existing calls became violations in this MR because a caller or callee moved or subsystem membership changed."), 2),
    ];
    let production = module("Обмен");
    let mut test_module = module("ОМ_Обмен");
    test_module.role = ProjectRole::Test;
    let mut report = Report {
        mode: ReportMode::Diff,
        head: Snapshot {
            modules: vec![production.clone(), test_module.clone()],
            ..Default::default()
        },
        ..Default::default()
    };
    for (rule, message, sites) in &texts {
        let file = if *rule == "overridable-call" {
            &test_module.path
        } else {
            &production.path
        };
        report.findings.push(Finding {
            rule: (*rule).into(),
            level: Level::Warn,
            module: Some(production.key.clone()),
            title: "title".into(),
            message: message.clone(),
            advice: Some("advice.".into()),
            sites: (0..*sites)
                .map(|line| SiteRef {
                    file: file.clone(),
                    line: line + 1,
                })
                .collect(),
            ..Default::default()
        });
    }
    for finding in &report.findings {
        super::super::comment_text_guard::assert_finding(finding, false);
    }
    let output = render(&report);
    for line in output.lines().take_while(|l| !l.contains("<summary>Details")) {
        assert_eq!(violations(line, 600), BTreeSet::new(), "{line}");
    }
    let places = [
        "`Обмен`, line 1",
        "`Обмен`, line 1; `Обмен`, line 2",
        "Tests `ОМ_Обмен`, line 1",
        "Tests `ОМ_Обмен`, lines 1 and 2",
        "`Обмен`, line 1",
        "`Обмен`, line 1; `Обмен`, line 2",
    ];
    for ((_, message, _), places) in texts.iter().zip(places) {
        let line = format!("- 🟡 {message} {places}\n");
        assert!(output.contains(&line), "{line}\n{output}");
    }
}
