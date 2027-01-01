//! Rule thresholds, call sites and finding severity.
use super::*;
use crate::evaluate;
use crate::input::HistoryModules;

fn key(name: &str) -> ModuleKey {
    ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None)
}
fn module(name: &str, role: ProjectRole) -> Module {
    Module {
        key: key(name),
        name: name.into(),
        owner: format!("CommonModule.{name}"),
        project: "Рабочий".into(),
        kind: ModuleKind::CommonModule,
        role,
        path: format!("Рабочий/src/CommonModules/{name}/Module.bsl"),
        ..Default::default()
    }
}
fn snapshot(modules: &[&Module]) -> Snapshot {
    Snapshot {
        modules: modules.iter().map(|m| (*m).clone()).collect(),
        ..Default::default()
    }
}
fn callees(names: &[&str]) -> Vec<CalleeUsage> {
    names
        .iter()
        .map(|name| CalleeUsage {
            module: key(name),
            sites: 1,
        })
        .collect()
}
fn measured(module: &Module, callee_names: &[&str]) -> ModuleMetrics {
    ModuleMetrics {
        module: module.key.clone(),
        ce: u32::try_from(callee_names.len()).unwrap(),
        callees: callees(callee_names),
        ..Default::default()
    }
}
fn graph(modules: Vec<ModuleMetrics>) -> GraphMetrics {
    GraphMetrics {
        modules,
        ..Default::default()
    }
}
/// A new call from the source to a method in the target at the given line.
fn site(from: &str, to: &str, line: u32) -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Both,
        from_module: Some(key(from)),
        from_method: Some("Вызвать".into()),
        from_object: None,
        to: Target::Internal {
            module: key(to),
            method: "Метод".into(),
        },
        file: format!("Рабочий/src/CommonModules/{from}/Module.bsl"),
        line,
        col: 1,
        method_line: line,
        method_col: 8,
        method_end_col: 13,
    }
}
fn only(rule: &str) -> Settings {
    let mut settings = Settings::default();
    for (name, level) in &mut settings.rules {
        if name != rule {
            *level = RuleLevel::Off;
        }
    }
    settings
}
fn compare(
    head: (&Snapshot, &GraphMetrics),
    base: (&Snapshot, &GraphMetrics),
    diff: &DiffResult,
    settings: &Settings,
) -> crate::Evaluation {
    evaluate(&RuleInput {
        head: head.0,
        head_metrics: head.1,
        base: Some(base),
        diff: Some(diff),
        settings,
        history: None,
        history_changed_modules: None,
    })
}
fn values(findings: &[Finding]) -> Vec<(i64, i64)> {
    findings
        .iter()
        .map(|f| (f.base_value.unwrap_or(-1), f.value.unwrap_or(-1)))
        .collect()
}

/// Calculate ce for the specified role using lists of targets in base and head.
fn ce_case(
    role: ProjectRole,
    base_callees: &[&str],
    head_callees: &[&str],
    diff: &DiffResult,
) -> Vec<Finding> {
    let client = module("Клиент", role);
    let targets: Vec<_> = base_callees.iter().chain(head_callees).copied().collect();
    let target_modules: Vec<_> = targets
        .iter()
        .map(|name| module(name, ProjectRole::Production))
        .collect();
    let mut all: Vec<&Module> = vec![&client];
    all.extend(target_modules.iter());
    let head = snapshot(&all);
    let base = snapshot(&all);
    compare(
        (&head, &graph(vec![measured(&client, head_callees)])),
        (&base, &graph(vec![measured(&client, base_callees)])),
        diff,
        &only("ce"),
    )
    .findings
}
fn names(prefix: &str, count: usize) -> Vec<String> {
    (0..count).map(|i| format!("{prefix}{i}")).collect()
}
fn refs(list: &[String]) -> Vec<&str> {
    list.iter().map(String::as_str).collect()
}

#[test]
fn ce_of_a_working_module_needs_a_new_dependency_and_more_than_half_of_the_threshold() {
    let base = names("Было", 3);
    let mut head = refs(&base);
    head.push("Новая");
    let with_site = DiffResult {
        sites_added: vec![site("Клиент", "Новая", 10)],
        ..Default::default()
    };
    // 3 -> 4 at threshold 6 adds a target and site. 4 exceeds half the threshold.
    let found = ce_case(ProjectRole::Production, &refs(&base), &head, &with_site);
    assert_eq!(values(&found), vec![(3, 4)]);
    assert_eq!(
        found[0].message,
        "`Клиент` now depends on one more module (`Новая`, line 10). Outgoing coupling 3 → 4."
    );
    // 2 -> 3 leaves the value exactly at half the threshold.
    let base = names("Было", 2);
    let mut head = refs(&base);
    head.push("Новая");
    assert_eq!(
        ce_case(ProjectRole::Production, &refs(&base), &head, &with_site),
        vec![]
    );
}

#[test]
fn ce_growth_from_a_moved_target_method_without_a_site_is_not_a_new_dependency() {
    let base = names("Было", 5);
    let mut head = refs(&base);
    head.push("НоваяЦель");
    let moved_only = DiffResult {
        methods_moved: vec![MovedMethod {
            from: key("Было0"),
            to: key("НоваяЦель"),
            method: "Расчёт".into(),
            to_method: "Расчёт".into(),
            basis: MoveBasis::NameAndBody,
            base_line: 1,
            line: 1,
        }],
        ..Default::default()
    };
    // 5 -> 6 exceeds half the threshold but adds no site.
    assert_eq!(
        ce_case(ProjectRole::Production, &refs(&base), &head, &moved_only),
        vec![]
    );
}

#[test]
fn ce_new_dependency_needs_the_new_site_to_come_from_this_module() {
    // A new dependency requires a new site from this caller. Moving the target method gives the caller a
    // new target while another module adds the call.
    let base = names("Было", 5);
    let mut head = refs(&base);
    head.push("НоваяЦель");
    let moved = MovedMethod {
        from: key("Было0"),
        to: key("НоваяЦель"),
        method: "Расчёт".into(),
        to_method: "Расчёт".into(),
        basis: MoveBasis::NameAndBody,
        base_line: 1,
        line: 1,
    };
    let foreign_site = DiffResult {
        methods_moved: vec![moved.clone()],
        sites_added: vec![site("Посторонний", "НоваяЦель", 10)],
        ..Default::default()
    };
    // 5 -> 6 exceeds half the threshold. Another module adds the site, so no finding.
    assert_eq!(
        ce_case(ProjectRole::Production, &refs(&base), &head, &foreign_site),
        vec![]
    );
    // The caller itself adds the site to the new target, triggering a finding.
    let own_site = DiffResult {
        methods_moved: vec![moved],
        sites_added: vec![
            site("Посторонний", "НоваяЦель", 10),
            site("Клиент", "НоваяЦель", 20),
        ],
        ..Default::default()
    };
    let found = ce_case(ProjectRole::Production, &refs(&base), &head, &own_site);
    assert_eq!(values(&found), vec![(5, 6)]);
    assert_eq!(
        found[0].message,
        "`Клиент` now depends on one more module (`НоваяЦель`, line 20). Outgoing coupling 5 → 6."
    );
}

#[test]
fn ce_growth_of_a_test_module_gives_no_finding() {
    let base = names("Было", 4);
    let mut head = refs(&base);
    head.extend(["НоваяА", "НоваяБ"]);
    let sites = DiffResult {
        sites_added: vec![site("Клиент", "НоваяА", 10), site("Клиент", "НоваяБ", 20)],
        ..Default::default()
    };
    assert_eq!(
        ce_case(ProjectRole::Production, &refs(&base), &head, &sites).len(),
        1
    );
    assert_eq!(ce_case(ProjectRole::Test, &refs(&base), &head, &sites), vec![]);
}

#[test]
fn ce_growth_caused_by_a_split_is_reported_without_brackets_and_with_the_cause() {
    let donor = module("Донор", ProjectRole::Production);
    let parts = [
        module("ЧастьА", ProjectRole::Production),
        module("ЧастьБ", ProjectRole::Production),
    ];
    let other = module("Другой", ProjectRole::Production);
    let client = module("Клиент", ProjectRole::Production);
    let base = snapshot(&[&client, &donor, &other]);
    let head = snapshot(&[&client, &parts[0], &parts[1], &other]);
    let diff = DiffResult {
        modules_split: vec![Split {
            from: donor.key.clone(),
            into: parts.iter().map(|m| m.key.clone()).collect(),
            methods: 2,
        }],
        ..Default::default()
    };
    let found = compare(
        (
            &head,
            &graph(vec![measured(&client, &["ЧастьА", "ЧастьБ", "Другой"])]),
        ),
        (&base, &graph(vec![measured(&client, &["Донор", "Другой"])])),
        &diff,
        &only("ce"),
    )
    .findings;
    // 2 -> 3 reaches only half the threshold. A split explains all growth and triggers a finding.
    assert_eq!(values(&found), vec![(2, 3)]);
    assert_eq!(
        found[0].message,
        "`Клиент` now depends on one more module. Outgoing coupling 2 → 3. Reason for the increase: module `Донор` split and the caller now uses 2 parts."
    );
    assert_eq!(
        found[0].cause,
        Some(FindingCause::ModuleSplit {
            donor: donor.key,
            parts: 2
        })
    );
    assert_eq!(found[0].sites, vec![]);
}

#[test]
fn ce_of_a_new_module_keeps_the_absolute_threshold() {
    let client = module("Клиент", ProjectRole::Production);
    let head = snapshot(&[&client]);
    let base = snapshot(&[]);
    let mut metric = measured(&client, &[]);
    metric.ce = 7;
    let found = compare(
        (&head, &graph(vec![metric.clone()])),
        (&base, &graph(vec![])),
        &DiffResult::default(),
        &only("ce"),
    )
    .findings;
    assert_eq!(
        found
            .iter()
            .map(|f| (f.base_value, f.value, f.threshold))
            .collect::<Vec<_>>(),
        vec![(None, Some(7), Some(6))]
    );
    assert_eq!(
        found[0].message,
        "`Клиент` depends on 7 modules. Outgoing coupling exceeds the threshold of 6."
    );
    metric.ce = 6;
    assert_eq!(
        compare(
            (&head, &graph(vec![metric])),
            (&base, &graph(vec![])),
            &DiffResult::default(),
            &only("ce")
        )
        .findings,
        vec![]
    );
}

#[test]
fn ce_partial_growth_names_the_dependency_with_a_site_and_counts_the_rest_without_sites() {
    let base = names("Было", 4);
    let mut head = refs(&base);
    head.extend(["НоваяЦель", "ПереехавшаяЦель"]);
    let diff = DiffResult {
        sites_added: vec![site("Клиент", "НоваяЦель", 10)],
        ..Default::default()
    };
    let found = ce_case(ProjectRole::Production, &refs(&base), &head, &diff);
    assert_eq!(values(&found), vec![(4, 6)]);
    assert_eq!(
        found[0].message,
        "`Клиент` now depends on 2 more modules (`НоваяЦель`, line 10, 1 more without new call sites). Outgoing coupling 4 → 6."
    );
}

#[test]
fn ce_finds_a_new_dependency_even_when_edges_added_is_empty() {
    // Edge comparisons cover production modules only. A first call may appear in sites_added without an
    // entry in edges_added.
    let base = names("Было", 3);
    let mut head = refs(&base);
    head.push("Новая");
    let diff = DiffResult {
        edges_added: vec![],
        sites_added: vec![site("Клиент", "Новая", 1383)],
        ..Default::default()
    };
    let found = ce_case(ProjectRole::Production, &refs(&base), &head, &diff);
    assert_eq!(values(&found), vec![(3, 4)]);
    assert_eq!(
        found[0].message,
        "`Клиент` now depends on one more module (`Новая`, line 1383). Outgoing coupling 3 → 4."
    );
    assert_eq!(
        found[0].sites,
        vec![SiteRef {
            file: "Рабочий/src/CommonModules/Клиент/Module.bsl".into(),
            line: 1383
        }]
    );
}

#[test]
fn a_dependency_renamed_in_head_is_not_new() {
    // Renaming the target adds a site but preserves the dependency.
    let client = module("Клиент", ProjectRole::Production);
    let old = module("Старая", ProjectRole::Production);
    let new = module("Новая", ProjectRole::Production);
    let extra = names("Было", 3);
    let extras: Vec<_> = extra.iter().map(|n| module(n, ProjectRole::Production)).collect();
    let mut base_modules = vec![&client, &old];
    base_modules.extend(extras.iter());
    let mut head_modules = vec![&client, &new];
    head_modules.extend(extras.iter());
    let mut base_callees = refs(&extra);
    base_callees.push("Старая");
    let mut head_callees = refs(&extra);
    head_callees.push("Новая");
    let (head, base) = (snapshot(&head_modules), snapshot(&base_modules));
    let diff = DiffResult {
        modules_renamed: vec![Renamed {
            from: old.key,
            to: new.key,
            uuid: "uuid".into(),
        }],
        sites_added: vec![site("Клиент", "Новая", 10)],
        ..Default::default()
    };
    let (head_metrics, base_metrics) = (
        graph(vec![measured(&client, &head_callees)]),
        graph(vec![measured(&client, &base_callees)]),
    );
    let input = RuleInput {
        head: &head,
        head_metrics: &head_metrics,
        base: Some((&base, &base_metrics)),
        diff: Some(&diff),
        settings: &only("ce"),
        history: None,
        history_changed_modules: None,
    };
    let dependencies = coupling::new_dependencies(
        &input,
        &client.key,
        &base_metrics.modules[0],
        &head_metrics.modules[0],
    );
    assert_eq!(dependencies, BTreeSet::new());
}

fn size_case(role_lines: (u32, u32)) -> Vec<(i64, i64)> {
    let client = module("Клиент", ProjectRole::Production);
    let (before, after) = role_lines;
    let (mut old, mut new) = (measured(&client, &[]), measured(&client, &[]));
    old.lines = before;
    new.lines = after;
    let (head, base) = (snapshot(&[&client]), snapshot(&[&client]));
    values(
        &compare(
            (&head, &graph(vec![new])),
            (&base, &graph(vec![old])),
            &DiffResult::default(),
            &only("module-size"),
        )
        .findings,
    )
}

#[test]
fn module_size_needs_a_crossing_or_growth_of_a_tenth_of_the_threshold() {
    // One tenth of the 1000-line threshold is 100 lines.
    assert_eq!(size_case((1107, 1116)), vec![], "already oversized, +9");
    assert_eq!(
        size_case((955, 1113)),
        vec![(955, 1113)],
        "crossing the threshold"
    );
    assert_eq!(size_case((1772, 1872)), vec![(1772, 1872)], "exactly +100");
    assert_eq!(size_case((1772, 1871)), vec![], "+99");
    assert_eq!(
        size_case((900, 1000)),
        vec![],
        "up to and including the threshold"
    );
}

#[test]
fn module_size_of_a_new_module_uses_the_absolute_threshold() {
    let client = module("Клиент", ProjectRole::Production);
    let mut metric = measured(&client, &[]);
    metric.lines = 1013;
    let (head, base) = (snapshot(&[&client]), snapshot(&[]));
    let found = compare(
        (&head, &graph(vec![metric.clone()])),
        (&base, &graph(vec![])),
        &DiffResult::default(),
        &only("module-size"),
    )
    .findings;
    assert_eq!(
        found.iter().map(|f| (f.base_value, f.value)).collect::<Vec<_>>(),
        vec![(None, Some(1013))]
    );
    metric.lines = 1000;
    assert_eq!(
        compare(
            (&head, &graph(vec![metric])),
            (&base, &graph(vec![])),
            &DiffResult::default(),
            &only("module-size")
        )
        .findings,
        vec![]
    );
}

fn god_base() -> ModuleMetrics {
    ModuleMetrics {
        module: key("Большой"),
        lines: 1200,
        exports: 20,
        lcom4: 5,
        ce: 4,
        callees: callees(&["А", "Б", "В", "Г"]),
        god: true,
        ..Default::default()
    }
}
fn god_findings(change: impl FnOnce(&mut ModuleMetrics), diff: &DiffResult, base_god: bool) -> usize {
    let big = module("Большой", ProjectRole::Production);
    let targets: Vec<_> = ["А", "Б", "В", "Г", "Новая"]
        .map(|n| module(n, ProjectRole::Production))
        .into();
    let mut all = vec![&big];
    all.extend(targets.iter());
    let (head, base) = (snapshot(&all), snapshot(&all));
    let mut old = god_base();
    old.god = base_god;
    let mut new = god_base();
    change(&mut new);
    compare(
        (&head, &graph(vec![new])),
        (&base, &graph(vec![old])),
        diff,
        &only("god-module"),
    )
    .findings
    .len()
}

#[test]
fn god_module_counts_lines_from_a_tenth_of_the_threshold() {
    let diff = DiffResult::default();
    assert_eq!(god_findings(|m| m.lines += 99, &diff, true), 0);
    assert_eq!(god_findings(|m| m.lines += 100, &diff, true), 1);
}

#[test]
fn god_module_counts_any_growth_of_exports() {
    assert_eq!(god_findings(|m| m.exports += 1, &DiffResult::default(), true), 1);
}

#[test]
fn god_module_counts_outgoing_coupling_only_with_a_new_dependency() {
    let grow = |m: &mut ModuleMetrics| {
        m.ce += 1;
        m.callees.extend(callees(&["Новая"]));
    };
    let with_site = DiffResult {
        sites_added: vec![site("Большой", "Новая", 7)],
        ..Default::default()
    };
    assert_eq!(god_findings(grow, &with_site, true), 1);
    // The target method moves to another module and the caller site matches an existing site.
    let moved = DiffResult {
        methods_moved: vec![MovedMethod {
            from: key("А"),
            to: key("Новая"),
            method: "Расчёт".into(),
            to_method: "Расчёт".into(),
            basis: MoveBasis::NameAndBody,
            base_line: 1,
            line: 1,
        }],
        ..Default::default()
    };
    assert_eq!(god_findings(grow, &moved, true), 0);
}

#[test]
fn god_module_new_overload_is_reported_even_without_growth() {
    assert_eq!(god_findings(|_| {}, &DiffResult::default(), false), 1);
    assert_eq!(god_findings(|_| {}, &DiffResult::default(), true), 0);
}

fn unparsed(file: &str) -> UnparsedFile {
    UnparsedFile {
        file: file.into(),
        line: Some(3),
        reason: "Parse error".into(),
    }
}

#[test]
fn unparsed_file_in_diff_is_only_the_file_that_the_mr_made_unparsed() {
    let client = module("Клиент", ProjectRole::Production);
    let (mut head, mut base) = (snapshot(&[&client]), snapshot(&[&client]));
    let metrics = graph(vec![]);
    let settings = only("unparsed-file");
    let run = |head: &Snapshot, base: &Snapshot| {
        compare(
            (head, &metrics),
            (base, &metrics),
            &DiffResult::default(),
            &settings,
        )
    };
    // The same path fails in base and head. No finding or parse assertion applies.
    head.unparsed = vec![unparsed("Рабочий/Старый.bsl")];
    base.unparsed = vec![unparsed("Рабочий/Старый.bsl")];
    let result = run(&head, &base);
    assert_eq!(result.findings, vec![]);
    assert!(
        !result.checks.iter().any(|c| c.id == "parse"),
        "{:?}",
        result.checks
    );
    // Only head has the file. Use its reason and line in the finding.
    head.unparsed = vec![unparsed("Рабочий/Новый.bsl")];
    let result = run(&head, &base);
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| f.message.as_str())
            .collect::<Vec<_>>(),
        vec!["Could not parse file `Рабочий/Новый.bsl`, line 3: Parse error."]
    );
    // Report only the new failure when the old one persists.
    head.unparsed = vec![unparsed("Рабочий/Старый.bsl"), unparsed("Рабочий/Новый.bsl")];
    assert_eq!(run(&head, &base).findings.len(), 1);
}

#[test]
fn unparsed_file_without_a_base_is_reported_for_every_file() {
    let client = module("Клиент", ProjectRole::Production);
    let mut head = snapshot(&[&client]);
    head.unparsed = vec![unparsed("Рабочий/Старый.bsl"), unparsed("Рабочий/Новый.bsl")];
    let metrics = graph(vec![]);
    let found = evaluate(&RuleInput {
        head: &head,
        head_metrics: &metrics,
        base: None,
        diff: None,
        settings: &only("unparsed-file"),
        history: None,
        history_changed_modules: None,
    });
    assert_eq!(found.findings.len(), 2);
}

#[test]
fn defaults_make_unused_export_informational_and_change_coupling_off() {
    let defaults = Settings::default();
    assert_eq!(defaults.rules["unused-export"], RuleLevel::Info);
    assert_eq!(defaults.rules["change-coupling"], RuleLevel::Off);
    // Default unused-export severity is info and does not make the verdict yellow.
    let mut client = module("Клиент", ProjectRole::Production);
    client.methods = vec![Method {
        name: "Лишний".into(),
        export: true,
        name_line: 4,
        ..Default::default()
    }];
    let mut metric = measured(&client, &[]);
    metric.unused_exports = vec![UnusedExport {
        method: "Лишний".into(),
        state: UnusedState::NoCalls,
    }];
    let head = snapshot(&[&client]);
    let metrics = graph(vec![metric]);
    let found = evaluate(&RuleInput {
        head: &head,
        head_metrics: &metrics,
        base: None,
        diff: None,
        settings: &defaults,
        history: None,
        history_changed_modules: None,
    });
    assert_eq!(
        found
            .findings
            .iter()
            .map(|f| (f.rule.as_str(), f.level.clone()))
            .collect::<Vec<_>>(),
        vec![("unused-export", Level::Info)]
    );
}

#[test]
fn change_coupling_is_silent_by_default_and_given_with_an_explicit_info() {
    let (a, b) = (
        module("А", ProjectRole::Production),
        module("Б", ProjectRole::Production),
    );
    let snapshot = snapshot(&[&a, &b]);
    let metrics = graph(vec![measured(&a, &[]), measured(&b, &[])]);
    let history = HistoryInfo {
        modules: vec![ModuleHistory {
            module: a.key.clone(),
            commits: 8,
            tasks: 3,
            ..Default::default()
        }],
        pairs: vec![ChangePair {
            a: a.key.clone(),
            b: b.key,
            shared: 6,
            degree: 0.75,
            ..Default::default()
        }],
        ..Default::default()
    };
    let diff = DiffResult {
        modules_changed: vec![a.key.clone()],
        ..Default::default()
    };
    let changed = HistoryModules::from(BTreeSet::from([a.key]));
    let run = |settings: &Settings| {
        evaluate(&RuleInput {
            head: &snapshot,
            head_metrics: &metrics,
            base: Some((&snapshot, &metrics)),
            diff: Some(&diff),
            settings,
            history: Some(&history),
            history_changed_modules: Some(&changed),
        })
        .findings
        .into_iter()
        .filter(|f| f.rule == "change-coupling")
        .map(|f| f.level)
        .collect::<Vec<_>>()
    };
    assert_eq!(run(&Settings::default()), vec![]);
    let mut explicit = Settings::default();
    explicit.rules.insert("change-coupling".into(), RuleLevel::Info);
    assert_eq!(run(&explicit), vec![Level::Info]);
}

#[test]
fn ce_size_and_topics_growth_are_each_detected_below_their_thresholds() {
    // Check ce growth with a new dependency above half the threshold (5 > 3), size growth of one tenth of
    // the threshold (100 lines) and any topic growth.
    let module_under_test = module("Модуль", ProjectRole::Production);
    let (first, second) = (
        module("Первая", ProjectRole::Production),
        module("Вторая", ProjectRole::Production),
    );
    let head = snapshot(&[&module_under_test, &first, &second]);
    let mut old = measured(&module_under_test, &[]);
    old.ce = 3;
    old.lines = 1295;
    old.topic_count = 2;
    old.topic_source = TopicSource::Settings;
    let mut new = measured(&module_under_test, &["Первая", "Вторая"]);
    new.ce = 5;
    new.lines = 1395;
    new.topic_count = 3;
    new.topic_source = TopicSource::Settings;
    let diff = DiffResult {
        sites_added: vec![site("Модуль", "Первая", 10), site("Модуль", "Вторая", 20)],
        ..Default::default()
    };
    let mut settings = Settings::default();
    settings.thresholds.topics = 10;
    let findings = compare(
        (&head, &graph(vec![new])),
        (&head, &graph(vec![old])),
        &diff,
        &settings,
    )
    .findings;
    assert_eq!(
        findings
            .iter()
            .map(|f| (f.rule.as_str(), f.value, f.base_value, f.threshold))
            .collect::<Vec<_>>(),
        vec![
            ("ce", Some(5), Some(3), Some(6)),
            ("module-size", Some(1395), Some(1295), Some(1000)),
            ("topics", Some(3), Some(2), Some(10)),
        ]
    );
    assert_eq!(
        findings[0].message,
        "`Модуль` now depends on 2 more modules (`Вторая`, line 20; `Первая`, line 10). Outgoing coupling 3 → 5."
    );
}

#[path = "threshold_text_tests.rs"]
mod texts;
