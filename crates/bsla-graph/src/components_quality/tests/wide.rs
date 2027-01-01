use super::*;

fn words_of(items: &[&str]) -> Vec<String> {
    items.iter().map(|w| (*w).to_owned()).collect()
}
fn repeated(s: &mut Snapshot, a: usize, b: usize, times: usize) {
    for _ in 0..times {
        edge(s, a, b, EdgeKind::Call);
    }
}
fn expected_name_suggestion(
    names: &[&str],
    name: &str,
    members: &[usize],
    basis: SuggestionBasis,
    (shared_callers, internal_sites): (u32, u32),
) -> SubsystemSuggestion {
    let mut objects: Vec<_> = members
        .iter()
        .map(|&i| format!("Рабочий:CommonModule.{}", names[i]))
        .collect();
    objects.sort();
    SubsystemSuggestion {
        name: name.into(),
        objects,
        basis,
        shared_callers,
        internal_sites,
        current: vec![],
    }
}
fn hint_of(r: &ComponentsReport, owner: &str) -> Option<PlacementHint> {
    r.unplaced
        .iter()
        .find(|o| o.object == format!("Рабочий:CommonModule.{owner}"))
        .unwrap_or_else(|| panic!("object {owner} is missing from the objects without components"))
        .hint
        .clone()
}
fn suggested(target: &str, sites: u32) -> PlacementHint {
    PlacementHint {
        target: target.into(),
        kind: PlacementHintKind::Suggested,
        sites,
        basis: HintBasis::Group,
    }
}
const ORDER_NAMES: [&str; 14] = [
    "П_ЗаказКолодца",
    "П_ЗаказКолодцаВызовСервера",
    "П_ЗаказКолодцаКлиент",
    "П_ЗаказПчеловодам",
    "П_ЗаказПчеловодамВызовСервера",
    "П_ЗаказПчеловодамКлиент",
    "П_ЗаказНаПробуждение",
    "П_ЗаказНаПробуждениеКлиент",
    "П_ЗаказНаСказку",
    "П_Заказ",
    "П_ЗаказСервер",
    "П_ЗаказКлиент",
    "Первый",
    "Второй",
];

#[test]
fn next_word_joins_one_or_two_letter_words_with_the_following_word() {
    let next = crate::suggestions::next_word;
    assert_eq!(
        next(&words_of(&["Заказ", "На", "Пробуждение"]), 1).as_deref(),
        Some("напробуждение")
    );
    assert_eq!(next(&words_of(&["Заказ", "На"]), 1).as_deref(), Some("на"));
    assert_eq!(
        next(&words_of(&["Заказ", "Колодца"]), 1).as_deref(),
        Some("колодца")
    );
    assert_eq!(next(&words_of(&["Заказ"]), 1), None);
    assert_eq!(
        next(&words_of(&["Номенклатура", "Для", "Эмулятора"]), 1).as_deref(),
        Some("для")
    );
    assert_eq!(next(&words_of(&["Заплаты", "А"]), 1).as_deref(), Some("а"));
    assert_eq!(
        next(&words_of(&["Обмен", "С", "Сараем"]), 1).as_deref(),
        Some("ссараем")
    );
}

#[test]
fn wide_name_group_splits_into_self_sufficient_parts_by_the_next_word() {
    let mut s = snapshot(&ORDER_NAMES, &[]);
    calls(
        &mut s,
        &[
            (2, 1),
            (1, 0),
            (5, 4),
            (4, 3),
            (7, 6),
            (11, 10),
            (10, 9),
            (12, 0),
            (12, 3),
            (13, 1),
            (13, 4),
        ],
    );
    let r = report(&s, &test_settings());
    assert_eq!(
        r.suggestions,
        vec![
            expected_name_suggestion(
                &ORDER_NAMES,
                "ЗаказКолодца",
                &[0, 1, 2],
                SuggestionBasis::NameStem,
                (0, 2)
            ),
            expected_name_suggestion(
                &ORDER_NAMES,
                "ЗаказПчеловодам",
                &[3, 4, 5],
                SuggestionBasis::NameStem,
                (0, 2)
            ),
        ]
    );
    let sites = [1, 2, 1, 1, 2, 1];
    for (i, count) in sites.iter().enumerate() {
        let target = if i < 3 {
            "ЗаказКолодца"
        } else {
            "ЗаказПчеловодам"
        };
        assert_eq!(
            hint_of(&r, ORDER_NAMES[i]),
            Some(suggested(target, *count)),
            "object {i}"
        );
    }
    for name in &ORDER_NAMES[6..] {
        assert_eq!(hint_of(&r, name), None, "{name}");
    }
}

#[test]
fn narrow_name_group_with_one_self_sufficient_part_stays_whole() {
    let names = [&ORDER_NAMES[..6], &ORDER_NAMES[12..]].concat();
    let mut s = snapshot(&names, &[]);
    calls(&mut s, &[(2, 1), (1, 0), (6, 0), (6, 3), (7, 1), (7, 4)]);
    let r = report(&s, &test_settings());
    assert_eq!(
        r.suggestions,
        vec![expected_name_suggestion(
            &names,
            "Заказ",
            &[0, 1, 2, 3, 4, 5],
            SuggestionBasis::NameStem,
            (2, 2)
        )]
    );
    // The two-object subgroup falls below the minimum of three, keeping all five objects together.
    let names = [&ORDER_NAMES[..5], &ORDER_NAMES[12..]].concat();
    let mut s = snapshot(&names, &[]);
    calls(&mut s, &[(2, 1), (1, 0), (4, 3), (5, 0), (5, 3), (6, 1), (6, 4)]);
    let r = report(&s, &test_settings());
    assert_eq!(
        r.suggestions,
        vec![expected_name_suggestion(
            &names,
            "Заказ",
            &[0, 1, 2, 3, 4],
            SuggestionBasis::NameStem,
            (2, 3)
        )]
    );
}

#[test]
fn split_applies_again_to_each_part_and_names_it_by_the_longest_common_words() {
    let names = [
        "П_ЗаказКолодцаОпт",
        "П_ЗаказКолодцаОптКлиент",
        "П_ЗаказКолодцаОптСервер",
        "П_ЗаказКолодцаРозница",
        "П_ЗаказКолодцаРозницаКлиент",
        "П_ЗаказКолодцаРозницаСервер",
        "П_ЗаказПчеловодамСрочный",
        "П_ЗаказПчеловодамСрочныйКлиент",
        "П_ЗаказПчеловодамСрочныйСервер",
        "Первый",
        "Второй",
    ];
    let mut s = snapshot(&names, &[]);
    calls(
        &mut s,
        &[
            (1, 0),
            (2, 1),
            (4, 3),
            (5, 4),
            (7, 6),
            (8, 7),
            (9, 0),
            (9, 6),
            (10, 3),
            (10, 7),
        ],
    );
    let r = report(&s, &test_settings());
    assert_eq!(
        r.suggestions,
        vec![
            expected_name_suggestion(
                &names,
                "ЗаказКолодцаОпт",
                &[0, 1, 2],
                SuggestionBasis::NameStem,
                (0, 2)
            ),
            expected_name_suggestion(
                &names,
                "ЗаказКолодцаРозница",
                &[3, 4, 5],
                SuggestionBasis::NameStem,
                (0, 2)
            ),
            expected_name_suggestion(
                &names,
                "ЗаказПчеловодамСрочный",
                &[6, 7, 8],
                SuggestionBasis::NameStem,
                (0, 2)
            ),
        ]
    );
}

#[test]
fn generic_one_word_group_can_give_suggestions_of_its_parts() {
    let names = [
        "П_ОбменССараем",
        "П_ОбменССараемКлиент",
        "П_ОбменССараемСервер",
        "П_ОбменЭксель",
        "П_ОбменЭксельКлиент",
        "П_ОбменЭксельСервер",
        "Первый",
        "Второй",
    ];
    let edges = [(1, 0), (2, 1), (4, 3), (5, 4), (6, 0), (6, 3), (7, 1), (7, 4)];
    let mut s = snapshot(&names, &[]);
    calls(&mut s, &edges);
    let r = report(&s, &test_settings());
    assert_eq!(
        r.suggestions,
        vec![
            expected_name_suggestion(
                &names,
                "ОбменССараем",
                &[0, 1, 2],
                SuggestionBasis::NameStem,
                (0, 2)
            ),
            expected_name_suggestion(
                &names,
                "ОбменЭксель",
                &[3, 4, 5],
                SuggestionBasis::NameStem,
                (0, 2)
            ),
        ]
    );
    // Without splitting, the generic stem alone yields no suggestion.
    let names = [
        "П_ОбменА",
        "П_ОбменБ",
        "П_ОбменВ",
        names[3],
        names[4],
        names[5],
        "Первый",
        "Второй",
    ];
    let mut s = snapshot(&names, &[]);
    calls(&mut s, &edges);
    assert_eq!(report(&s, &test_settings()).suggestions, vec![]);
}

#[test]
fn wide_group_leftovers_stay_available_for_calls_grouping() {
    let names = [
        ORDER_NAMES[0],
        ORDER_NAMES[1],
        ORDER_NAMES[2],
        ORDER_NAMES[3],
        ORDER_NAMES[4],
        ORDER_NAMES[5],
        "П_ЗаказНаПробуждение",
        "П_ЗаказНаПробуждениеКлиент",
        "П_Склад",
        "Первый",
        "Второй",
    ];
    let mut s = snapshot(&names, &[]);
    calls(
        &mut s,
        &[(2, 1), (1, 0), (5, 4), (4, 3), (9, 0), (9, 3), (10, 1), (10, 4)],
    );
    repeated(&mut s, 7, 6, 5);
    repeated(&mut s, 7, 8, 5);
    let r = report(&s, &test_settings());
    assert_eq!(
        r.suggestions,
        vec![
            expected_name_suggestion(
                &names,
                "ЗаказКолодца",
                &[0, 1, 2],
                SuggestionBasis::NameStem,
                (0, 2)
            ),
            expected_name_suggestion(
                &names,
                "ЗаказНаПробуждение",
                &[6, 7, 8],
                SuggestionBasis::Calls,
                (0, 10)
            ),
            expected_name_suggestion(
                &names,
                "ЗаказПчеловодам",
                &[3, 4, 5],
                SuggestionBasis::NameStem,
                (0, 2)
            ),
        ]
    );
    for (owner, sites) in [(names[6], 5), (names[7], 10), (names[8], 5)] {
        assert_eq!(
            hint_of(&r, owner),
            Some(suggested("ЗаказНаПробуждение", sites)),
            "{owner}"
        );
    }
}

fn mutual_service_snapshot(extra_helper_calls: usize) -> Snapshot {
    let mut s = snapshot(&["Служба", "Цель", "Помощник"], &[("Прикладная", &["Цель"])]);
    repeated(&mut s, 0, 1, 3);
    repeated(&mut s, 1, 0, 3);
    repeated(&mut s, 0, 2, extra_helper_calls);
    s
}
fn mutual(target: &str, sites: u32) -> PlacementHint {
    PlacementHint {
        target: target.into(),
        kind: PlacementHintKind::Existing,
        sites,
        basis: HintBasis::Mutual,
    }
}

#[test]
fn mutual_hint_requires_at_least_half_of_the_object_sites_with_the_component() {
    let settings = test_settings();
    // Six of twelve sites reach the subsystem, exactly half.
    let r = report(&mutual_service_snapshot(6), &settings);
    assert_eq!(hint_of(&r, "Служба"), Some(mutual("Рабочий:Прикладная", 6)));
    // Six of thirteen is below half.
    let r = report(&mutual_service_snapshot(7), &settings);
    assert_eq!(hint_of(&r, "Служба"), None);
}

#[test]
fn mutual_share_counts_adopted_objects_of_the_same_project_only() {
    let settings = test_settings();
    let mut s = mutual_service_snapshot(7);
    s.object_belongings
        .insert("Рабочий:CommonModule.Помощник".into(), Belonging::Adopted);
    assert_eq!(hint_of(&report(&s, &settings), "Служба"), None);
    // Exclude objects in another project, leaving six of six sites.
    let mut s = snapshot(&["Служба", "Цель", "Помощник"], &[("Прикладная", &["Цель"])]);
    s.projects.push(Project {
        name: "Другой".into(),
        ..Default::default()
    });
    s.object_belongings.remove("Рабочий:CommonModule.Помощник");
    s.modules[2].project = "Другой".into();
    s.modules[2].key = ModuleKey::new("Другой", "CommonModule.Помощник", None);
    s.object_belongings
        .insert("Другой:CommonModule.Помощник".into(), Belonging::Own);
    repeated(&mut s, 0, 1, 3);
    repeated(&mut s, 1, 0, 3);
    repeated(&mut s, 0, 2, 7);
    assert_eq!(
        hint_of(&report(&s, &settings), "Служба"),
        Some(mutual("Рабочий:Прикладная", 6))
    );
}

#[test]
fn name_hint_is_not_limited_by_the_share_of_sites() {
    let mut s = snapshot(&["П_ЛавкиЛЛЛ", "Цель", "Помощник"], &[("П_ЧекЛЛЛ", &["Цель"])]);
    repeated(&mut s, 1, 0, 3);
    repeated(&mut s, 0, 2, 7);
    // Three of ten sites fall below half. The shared word in the name supplies the evidence.
    assert_eq!(
        hint_of(&report(&s, &test_settings()), "П_ЛавкиЛЛЛ"),
        Some(PlacementHint {
            target: "Рабочий:П_ЧекЛЛЛ".into(),
            kind: PlacementHintKind::Existing,
            sites: 3,
            basis: HintBasis::Name,
        })
    );
}
