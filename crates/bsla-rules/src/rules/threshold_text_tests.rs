//! Wording for new cycles, export usage and interceptor annotations.
use super::*;

fn cycle_of(names: &[&str]) -> Cycle {
    let mut modules: Vec<_> = names.iter().map(|name| key(name)).collect();
    modules.sort();
    Cycle {
        modules,
        edges: vec![],
    }
}
/// Compare base cycles, the head cycle and new call sites.
fn cycle_messages(base_cycles: &[&[&str]], head_cycle: &[&str], sites: Vec<Edge>) -> Vec<String> {
    let all: BTreeSet<&str> = base_cycles
        .iter()
        .flat_map(|c| c.iter())
        .chain(head_cycle)
        .copied()
        .collect();
    let modules: Vec<_> = all
        .iter()
        .map(|name| module(name, ProjectRole::Production))
        .collect();
    let snapshot = snapshot(&modules.iter().collect::<Vec<_>>());
    let base_metrics = GraphMetrics {
        cycles: base_cycles.iter().map(|c| cycle_of(c)).collect(),
        ..Default::default()
    };
    let diff = DiffResult {
        cycles_added: vec![cycle_of(head_cycle)],
        sites_added: sites,
        ..Default::default()
    };
    compare(
        (&snapshot, &graph(vec![])),
        (&snapshot, &base_metrics),
        &diff,
        &only("new-cycle"),
    )
    .findings
    .into_iter()
    .map(|f| f.message)
    .collect()
}
const NO_CALLS: &str = "No new call sites in the cycle. Calls moved in this MR closed the loop.";

#[test]
fn new_cycle_that_grew_an_old_cycle_names_the_entrants_and_the_new_calls() {
    let sites = vec![
        site("Альфа", "Дельта", 20),
        site("Альфа", "Дельта", 10),
        site("Дельта", "Бета", 5),
    ];
    assert_eq!(
        cycle_messages(
            &[&["Альфа", "Бета", "Гамма"]],
            &["Альфа", "Бета", "Гамма", "Дельта"],
            sites
        ),
        vec![
            "A cycle of 3 modules grew to 4. `Дельта` has joined. New calls in the cycle: `Альфа` → `Дельта`, line 10; `Дельта` → `Бета`, line 5."
        ]
    );
}

#[test]
fn new_cycle_without_an_old_cycle_inside_keeps_the_former_beginning() {
    // The head cycle excludes the base cycle. Append new calls to the usual description.
    let sites = vec![
        site("Альфа", "Бета", 3),
        site("Бета", "Дельта", 4),
        site("Дельта", "Альфа", 6),
    ];
    assert_eq!(
        cycle_messages(&[&["Вега", "Гамма"]], &["Альфа", "Бета", "Дельта"], sites),
        vec![
            "New dependency cycle involving 3 modules: `Альфа`, `Бета`, `Дельта`. New calls in the cycle: `Альфа` → `Бета`, line 3; `Бета` → `Дельта`, line 4; `Дельта` → `Альфа`, line 6."
        ]
    );
}

#[test]
fn new_cycle_without_new_sites_says_that_moved_calls_closed_it() {
    // The only cycle edge comes from a moved method without a site. Ignore the unrelated non-call site.
    let outside = site("Альфа", "Вега", 8);
    let by_name = Edge {
        kind: EdgeKind::ByName,
        ..site("Альфа", "Бета", 9)
    };
    assert_eq!(
        cycle_messages(&[], &["Альфа", "Бета"], vec![outside, by_name]),
        vec![format!(
            "New dependency cycle involving 2 modules: `Альфа`, `Бета`. {NO_CALLS}"
        )]
    );
}

#[test]
fn new_cycle_lists_at_most_three_pairs_with_the_first_place_of_each_pair() {
    let sites = vec![
        site("Бета", "Альфа", 5),
        site("Альфа", "Бета", 9),
        site("Альфа", "Бета", 1),
        site("Вега", "Альфа", 7),
        site("Бета", "Вега", 2),
        site("Альфа", "Вега", 4),
    ];
    assert_eq!(
        cycle_messages(&[], &["Альфа", "Бета", "Вега"], sites),
        vec![
            "New dependency cycle involving 3 modules: `Альфа`, `Бета`, `Вега`. New calls in the cycle: `Альфа` → `Бета`, line 1; `Альфа` → `Вега`, line 4; `Бета` → `Альфа`, line 5 and 2 more."
        ]
    );
}

#[test]
fn grown_cycle_with_several_entrants_lists_three_names_and_the_remainder() {
    assert_eq!(
        cycle_messages(
            &[&["Альфа", "Бета"]],
            &["Альфа", "Бета", "Вега", "Гамма", "Дельта", "Эпсилон"],
            vec![]
        ),
        vec![format!(
            "A cycle of 2 modules grew to 6. `Вега`, `Гамма`, `Дельта` and 1 more have joined. {NO_CALLS}"
        )]
    );
}

#[test]
fn grown_cycle_uses_plural_for_twenty_one_entrants() {
    // 21 modules join the cycle. List the first three labels in lexical order (suffixes 0, 1, 10) and count
    // the remaining 18.
    let entrants = names("Вега", 21);
    let mut head = vec!["Альфа", "Бета"];
    head.extend(entrants.iter().map(String::as_str));
    assert_eq!(
        cycle_messages(&[&["Альфа", "Бета"]], &head, vec![]),
        vec![format!(
            "A cycle of 2 modules grew to 23. `Вега0`, `Вега1`, `Вега10` and 18 more have joined. {NO_CALLS}"
        )]
    );
}

#[test]
fn grown_cycle_picks_the_largest_old_cycle_then_the_one_with_the_earlier_first_label() {
    let head = ["Альфа", "Бета", "Вега", "Гамма", "Дельта", "Эпсилон"];
    // The largest base cycle has three modules.
    assert_eq!(
        cycle_messages(&[&["Альфа", "Бета"], &["Вега", "Гамма", "Дельта"]], &head, vec![]),
        vec![format!(
            "A cycle of 3 modules grew to 6. `Альфа`, `Бета`, `Эпсилон` have joined. {NO_CALLS}"
        )]
    );
    // Break ties by the first member label.
    assert_eq!(
        cycle_messages(&[&["Бета", "Гамма"], &["Альфа", "Дельта"]], &head[..5], vec![]),
        vec![format!(
            "A cycle of 2 modules grew to 5. `Бета`, `Вега`, `Гамма` have joined. {NO_CALLS}"
        )]
    );
}

#[test]
fn new_cycle_without_a_base_keeps_the_text_of_the_project_mode() {
    let (a, b) = (
        module("Альфа", ProjectRole::Production),
        module("Бета", ProjectRole::Production),
    );
    let head = snapshot(&[&a, &b]);
    let metrics = GraphMetrics {
        cycles: vec![cycle_of(&["Альфа", "Бета"])],
        ..Default::default()
    };
    let found = evaluate(&RuleInput {
        head: &head,
        head_metrics: &metrics,
        base: None,
        diff: None,
        settings: &only("new-cycle"),
        history: None,
        history_changed_modules: None,
    });
    assert_eq!(
        found
            .findings
            .iter()
            .map(|f| f.message.as_str())
            .collect::<Vec<_>>(),
        vec!["Dependency cycle involving 2 modules: `Альфа`, `Бета`."]
    );
}

#[test]
fn export_usage_parts_are_shortened_by_whole_parts_and_end_with_the_remainder() {
    const GROUPS: usize = 27;
    let method_name = |i: usize| format!("ОченьДлинноеИмяЭкспортногоМетодаДляПроверкиСокращенияНомер{i:02}");
    let caller_name = |i: usize| format!("ОченьДлинноеИмяВызывающегоМодуляДляПроверкиСокращенияНомер{i:02}");
    let mut service = module("Сервис", ProjectRole::Production);
    service.methods = vec![Method {
        name: "Новый".into(),
        export: true,
        name_line: 1,
        ..Default::default()
    }];
    let callers: Vec<_> = (0..GROUPS)
        .map(|i| module(&caller_name(i), ProjectRole::Production))
        .collect();
    let mut all = vec![&service];
    all.extend(callers.iter());
    let snapshot = snapshot(&all);
    let metric = ModuleMetrics {
        module: service.key.clone(),
        exports: u32::try_from(GROUPS).unwrap(),
        ca_files: u32::try_from(GROUPS).unwrap(),
        caller_groups: (0..GROUPS)
            .map(|i| CallerGroup {
                methods: vec![method_name(i)],
                callers: vec![key(&caller_name(i))],
            })
            .collect(),
        ..Default::default()
    };
    let diff = DiffResult {
        methods_added: vec![MethodRef {
            module: service.key,
            method: "Новый".into(),
            line: 1,
        }],
        ..Default::default()
    };
    let found = compare(
        (&snapshot, &graph(vec![metric])),
        (&snapshot, &graph(vec![])),
        &diff,
        &only("export-usage"),
    )
    .findings;
    assert_eq!(found.len(), 1);
    // Include as many whole parts as fit in 600 characters, up to three.
    let part = |i: usize| {
        format!(
            "part {}: methods 1 (`{}`), callers 1 (`{}`), group share: 1/27 (3.7%)",
            i + 1,
            method_name(i),
            caller_name(i)
        )
    };
    let prefix = "`Сервис` expanded its interface. Production callers use 27 parts: ";
    let expected = |shown: usize| {
        let parts: Vec<_> = (0..shown).map(part).collect();
        format!("{prefix}{} and {} more.", parts.join("; "), GROUPS - shown)
    };
    let shown = (1..=3)
        .rev()
        .find(|k| expected(*k).chars().count() <= 600)
        .unwrap();
    assert_eq!(shown, 2, "exactly two parts should fit");
    assert_eq!(found[0].message, expected(shown));
    assert!(!found[0].message.contains("..."), "{}", found[0].message);
}

fn hook_message(rule: &str, kind: HookKind, proceeds: bool) -> String {
    let hook = module("Перехват", ProjectRole::Production);
    let head = snapshot(&[&hook]);
    let diff = DiffResult {
        hooks_changed: vec![HookChange {
            module: hook.key,
            method: "Обёртка".into(),
            line: 5,
            base: None,
            head: HookState {
                kind,
                target: Some("типовой".into()),
                proceeds,
            },
        }],
        ..Default::default()
    };
    let found = compare(
        (&head, &graph(vec![])),
        (&head, &graph(vec![])),
        &diff,
        &only(rule),
    )
    .findings;
    assert_eq!(
        found.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(),
        vec![rule]
    );
    found[0].message.clone()
}

#[test]
fn hook_texts_print_the_annotation_as_code() {
    let replace = hook_message("hook-replace", HookKind::Around, false);
    assert!(replace.contains("`&Around` without ProceedWithCall"), "{replace}");
    assert!(!replace.replace("`&Around`", "").contains("&Around"), "{replace}");
    let around = hook_message("hook-modifying", HookKind::Around, true);
    assert!(around.contains("`&Around` for standard method"), "{around}");
    let validate = hook_message("hook-modifying", HookKind::ChangeAndValidate, false);
    assert!(
        validate.contains("`&ChangeAndValidate` for standard method"),
        "{validate}"
    );
}
