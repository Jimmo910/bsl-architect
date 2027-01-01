use super::*;

#[test]
fn confirmed_core_excludes_strangers_keeps_tied_largest_parts_and_recomputes_name() {
    let mut s = snapshot(
        &[
            "П_ОбъединениеПродажА",
            "П_ОбъединениеПродажБ",
            "П_ОбъединениеПродажВ",
            "П_ОбъединениеПрофилей",
        ],
        &[],
    );
    edge(&mut s, 0, 1, EdgeKind::Call);
    edge(&mut s, 1, 2, EdgeKind::Call);
    let r = report(&s, &test_settings());
    assert_eq!(
        r.suggestions
            .iter()
            .map(|p| (p.name.as_str(), p.objects.len(), p.internal_sites))
            .collect::<Vec<_>>(),
        [("ОбъединениеПродаж", 3, 2)]
    );
    assert_eq!(
        r.unplaced
            .iter()
            .find(|o| o.object.ends_with(".П_ОбъединениеПрофилей"))
            .unwrap()
            .hint,
        None
    );
    let mut s = snapshot(
        &[
            "ЗаплатыВторойА",
            "ЗаплатыВторойБ",
            "ЗаплатыПервыйА",
            "ЗаплатыПервыйБ",
        ],
        &[],
    );
    edge(&mut s, 0, 1, EdgeKind::Call);
    edge(&mut s, 2, 3, EdgeKind::ByName);
    let r = report(&s, &test_settings());
    assert_eq!(
        (r.suggestions[0].objects.len(), r.suggestions[0].name.as_str()),
        (4, "Заплаты")
    );
    assert_eq!(
        r.suggestions[0].objects,
        s.modules[..4]
            .iter()
            .map(|m| object_key(&m.key))
            .collect::<Vec<_>>()
    );
}

#[test]
fn generic_stems_replace_defaults_and_precede_existing_component() {
    for stem in ["Выгрузка", "ВыгрузкаВоВнешнийКаталогТест"] {
        let names: Vec<_> = ["А", "Б", "В"].map(|suffix| format!("П_{stem}{suffix}")).into();
        let refs: Vec<_> = names.iter().map(String::as_str).collect();
        let mut s = snapshot(&refs, &[]);
        edge(&mut s, 0, 1, EdgeKind::Call);
        edge(&mut s, 1, 2, EdgeKind::Call);
        let settings = test_settings();
        let r = report(&s, &settings);
        assert_eq!(r.suggestions.len(), usize::from(stem != "Выгрузка"));
        let mut settings = settings;
        settings.components.generic_stems.clear();
        assert_eq!(report(&s, &settings).suggestions[0].name, stem);
        if stem != "Выгрузка" {
            settings.components.generic_stems = vec![stem.into()];
            assert_eq!(report(&s, &settings).suggestions[0].name, stem);
        }
        settings.components.generic_stems = vec!["вЫгРуЗкА".into()];
        s.subsystems = snapshot(&[], &[("П_Выгрузка", &[])]).subsystems;
        if stem == "Выгрузка" {
            let r = report(&s, &settings);
            assert_eq!(r.suggestions, []);
            assert_eq!(
                r.unplaced.iter().map(|o| &o.hint).collect::<Vec<_>>(),
                [&None, &None, &None]
            );
        }
    }
}

#[test]
fn same_named_component_replaces_suggestion_without_site_threshold_and_is_project_scoped() {
    let mut s = snapshot(&["П_ЗаплатыА", "П_ЗаплатыБ", "П_ЗаплатыВ"], &[("П_заплаты", &[])]);
    edge(&mut s, 0, 1, EdgeKind::ByName);
    edge(&mut s, 1, 2, EdgeKind::ByName);
    let r = report(&s, &test_settings());
    assert_eq!(r.suggestions, []);
    assert_eq!(
        r.unplaced.iter().map(|o| o.hint.clone()).collect::<Vec<_>>(),
        vec![
            Some(PlacementHint {
                target: "Рабочий:П_заплаты".into(),
                kind: PlacementHintKind::Existing,
                basis: HintBasis::Name,
                sites: 0,
            });
            3
        ]
    );
    s.subsystems[0].project = "Другой".into();
    s.projects.push(Project {
        name: "Другой".into(),
        name_prefix: Some("П_".into()),
        ..Default::default()
    });
    assert!(
        ComponentIndex::new(&s)
            .component_keys()
            .contains(&ComponentKey::new("Другой", "П_заплаты"))
    );
    assert_eq!(report(&s, &test_settings()).suggestions[0].name, "Заплаты");
}

#[test]
fn confident_hint_requires_name_or_both_directions_and_exact_dominance() {
    let settings = test_settings();
    let mut s = snapshot(
        &["П_ЛавкиЛЛЛ", "ОбщаяСлужба", "Цель", "ВтораяЦель"],
        &[("П_ЧекЛЛЛ", &["Цель"]), ("Другая", &["ВтораяЦель"])],
    );
    let hint = |s: &Snapshot, suffix: &str| {
        report(s, &settings)
            .unplaced
            .into_iter()
            .find(|o| o.object.ends_with(suffix))
            .unwrap()
            .hint
    };
    for _ in 0..2 {
        edge(&mut s, 2, 0, EdgeKind::Call);
    }
    assert_eq!(hint(&s, ".П_ЛавкиЛЛЛ"), None);
    edge(&mut s, 2, 0, EdgeKind::Call);
    assert_eq!(hint(&s, ".П_ЛавкиЛЛЛ").unwrap().basis, HintBasis::Name);
    for _ in 0..3 {
        edge(&mut s, 2, 1, EdgeKind::Call);
    }
    assert_eq!(hint(&s, ".ОбщаяСлужба"), None);
    for _ in 0..2 {
        edge(&mut s, 1, 2, EdgeKind::Call);
    }
    assert_eq!(hint(&s, ".ОбщаяСлужба"), None);
    edge(&mut s, 1, 2, EdgeKind::Call);
    assert_eq!(hint(&s, ".ОбщаяСлужба").unwrap().basis, HintBasis::Mutual);
    for _ in 0..2 {
        edge(&mut s, 0, 3, EdgeKind::Call);
    }
    assert_eq!(hint(&s, ".П_ЛавкиЛЛЛ"), None);
    edge(&mut s, 2, 0, EdgeKind::Call);
    assert_eq!(hint(&s, ".П_ЛавкиЛЛЛ").unwrap().sites, 4);
    for _ in 0..2 {
        edge(&mut s, 0, 3, EdgeKind::Call);
    }
    assert_eq!(hint(&s, ".П_ЛавкиЛЛЛ"), None);
    // Member names cannot confirm a match with the subsystem name.
    s.subsystems[0].path = "П_ДругаяФункция".into();
    s.subsystems[0].name = "П_ДругаяФункция".into();
    s.edges.truncate(3);
    assert_eq!(hint(&s, ".П_ЛавкиЛЛЛ"), None);
}

#[test]
fn part_users_count_only_production_calls_to_exports_and_all_other_memberships() {
    let mut s = snapshot(
        &[
            "А",
            "АКлиент",
            "Б",
            "БКлиент",
            "Первый",
            "Второй",
            "БезПодсистемы",
            "Тест",
        ],
        &[
            ("Части", &["А", "АКлиент", "Б", "БКлиент"]),
            ("Первый", &["Первый"]),
            ("Второй", &["Второй"]),
            ("Дополнительный", &["Первый"]),
            ("Тестовый", &["Тест"]),
        ],
    );
    s.modules[0].methods = vec![Method {
        name: "Выполнить".into(),
        export: true,
        ..Default::default()
    }];
    s.modules[2].methods = s.modules[0].methods.clone();
    for (a, b) in [(4, 0), (4, 0), (5, 2), (6, 0), (7, 0), (0, 0), (5, 1), (5, 0)] {
        edge(&mut s, a, b, EdgeKind::Call);
    }
    edge(&mut s, 5, 0, EdgeKind::ByName);
    s.modules[7].role = ProjectRole::Test;
    let r = report(&s, &test_settings());
    let c = r.components.iter().find(|c| c.key.0 == "Рабочий:Части").unwrap();
    assert_eq!(
        c.groups,
        vec![
            vec!["Рабочий:CommonModule.А", "Рабочий:CommonModule.АКлиент"],
            vec!["Рабочий:CommonModule.Б", "Рабочий:CommonModule.БКлиент"]
        ]
    );
    assert_eq!(
        c.group_users,
        vec![
            vec![
                expected_user(ComponentKey::new("Рабочий", "Дополнительный"), 2),
                expected_user(ComponentKey::new("Рабочий", "Первый"), 2),
                expected_user(ComponentKey::new("Рабочий", "Второй"), 1)
            ],
            vec![expected_user(ComponentKey::new("Рабочий", "Второй"), 1)]
        ]
    );
}

#[test]
fn confirmed_members_use_working_callers_outside_candidate_and_confirm_the_resulting_group() {
    let mut s = snapshot(
        &[
            "ЗаплатыА",
            "ЗаплатыБ",
            "ЗаплатыВ",
            "ЗаплатыГ",
            "ЗаплатыД",
            "ЗаплатыЕ",
            "Вызывающий",
            "Другой",
        ],
        &[],
    );
    for caller in [6, 7] {
        for target in 0..4 {
            edge(&mut s, caller, target, EdgeKind::Call);
        }
    }
    let r = report(&s, &test_settings());
    assert_eq!(
        (
            r.suggestions[0].objects.len(),
            r.suggestions[0].shared_callers,
            r.suggestions[0].internal_sites
        ),
        (6, 2, 0)
    );
    assert_eq!(
        r.suggestions[0].objects,
        s.modules[..6]
            .iter()
            .map(|m| object_key(&m.key))
            .collect::<Vec<_>>()
    );
    s.object_belongings
        .insert(object_key(&s.modules[6].key), Belonging::Adopted);
    s.modules[6].belonging = Belonging::Adopted;
    // Adopted and own production objects provide equal evidence for the core and group.
    assert_eq!(report(&s, &test_settings()).suggestions, r.suggestions);
    s.modules[6].role = ProjectRole::Test;
    assert_eq!(report(&s, &test_settings()).suggestions, []);
    // Three equal pairs qualify, but none covers half the group.
    for (a, b) in [(0, 1), (2, 3), (4, 5)] {
        edge(&mut s, a, b, EdgeKind::ByName);
    }
    assert_eq!(report(&s, &test_settings()).suggestions, []);
    s.modules[6].role = ProjectRole::Production;
    let r = report(&s, &test_settings());
    assert_eq!(
        (r.suggestions[0].objects.len(), r.suggestions[0].shared_callers),
        (6, 2)
    );
}

#[test]
fn adopted_shared_callers_confirm_the_core_and_are_counted_once_per_object() {
    let mut s = snapshot(&["ЗаплатыА", "ЗаплатыБ", "ЗаплатыВ", "Первый", "Второй"], &[]);
    for caller in [3, 4] {
        s.modules[caller].belonging = Belonging::Adopted;
        s.object_belongings
            .insert(object_key(&s.modules[caller].key), Belonging::Adopted);
        // Repeated calls to one target add no objects or callers.
        for target in [0, 0, 1] {
            edge(&mut s, caller, target, EdgeKind::Call);
        }
    }
    // Two shared callers confirm the first pair. The third object rejoins by core name.
    let expected = vec![SubsystemSuggestion {
        name: "Заплаты".into(),
        objects: s.modules[..3].iter().map(|m| object_key(&m.key)).collect(),
        basis: SuggestionBasis::NameStem,
        shared_callers: 2,
        internal_sites: 0,
        ..Default::default()
    }];
    assert_eq!(report(&s, &test_settings()).suggestions, expected);
    let working = s.clone();
    // One caller falls below the threshold of two, leaving the isolated group unconfirmed.
    s.modules[4].role = ProjectRole::Test;
    assert_eq!(report(&s, &test_settings()).suggestions, []);
    // Calls from a separate test project cannot confirm the core.
    let key = s.modules[3].key.clone();
    s.modules[3].project = "Тесты".into();
    s.modules[3].key = ModuleKey::new("Тесты", key.owner(), None);
    s.modules[3].role = ProjectRole::Test;
    s.object_belongings.remove(&object_key(&key));
    s.object_belongings
        .insert(object_key(&s.modules[3].key), Belonging::Adopted);
    s.projects.push(Project {
        name: "Тесты".into(),
        role: ProjectRole::Test,
        ..Default::default()
    });
    for e in &mut s.edges {
        if e.from_module.as_ref() == Some(&key) {
            e.from_module = Some(s.modules[3].key.clone());
        }
    }
    assert_eq!(report(&s, &test_settings()).suggestions, []);
    // Two production callers of a single target are not shared callers.
    s = working;
    s.edges
        .retain(|e| !matches!(&e.to, Target::Internal { module, .. } if module == &s.modules[1].key));
    assert_eq!(report(&s, &test_settings()).suggestions, []);
}

#[test]
fn hint_name_precedes_mutual_and_generic_words_do_not_confirm_affinity() {
    let mut s = snapshot(
        &["П_СервисЛЛЛ", "Чек", "ТолькоСервис"],
        &[("П_СервисЛЛЛ", &["Чек"])],
    );
    for _ in 0..3 {
        edge(&mut s, 0, 1, EdgeKind::Call);
        edge(&mut s, 1, 0, EdgeKind::Call);
        edge(&mut s, 1, 2, EdgeKind::Call);
    }
    let r = report(&s, &test_settings());
    assert_eq!(
        r.unplaced
            .iter()
            .find(|o| o.object.ends_with(".П_СервисЛЛЛ"))
            .unwrap()
            .hint
            .as_ref()
            .unwrap()
            .basis,
        HintBasis::Name
    );
    assert_eq!(
        r.unplaced
            .iter()
            .find(|o| o.object.ends_with(".ТолькоСервис"))
            .unwrap()
            .hint,
        None
    );
    s.subsystems[0].path = "П_Сервис".into();
    s.subsystems[0].name = "П_Сервис".into();
    s.edges
        .retain(|e| e.from_module.as_ref() != Some(&s.modules[0].key));
    assert_eq!(
        report(&s, &test_settings())
            .unplaced
            .iter()
            .find(|o| o.object.ends_with(".П_СервисЛЛЛ"))
            .unwrap()
            .hint,
        None
    );
}

#[test]
fn affinity_uses_the_component_name_and_not_the_names_of_its_objects() {
    let mut s = snapshot(
        &["П_ЛавкиЛЛЛ", "П_ЧекЛЛЛ"],
        &[("П_РезиновыеПродажи", &["П_ЧекЛЛЛ"])],
    );
    for _ in 0..3 {
        edge(&mut s, 0, 1, EdgeKind::Call);
    }
    assert_eq!(
        report(&s, &test_settings()).unplaced,
        vec![UnplacedObject {
            object: "Рабочий:CommonModule.П_ЛавкиЛЛЛ".into(),
            ..Default::default()
        }]
    );
}

#[test]
fn name_stem_shared_callers_stay_outside_the_original_candidate_after_pruning() {
    let mut names: Vec<String> = (0..10).map(|n| format!("ЗаплатыДанныхЧасть{n}")).collect();
    names.extend(
        [
            "ЗаплатыПоставщик",
            "ЗаплатыДанныхЦельА",
            "ЗаплатыДанныхЦельБ",
            "Внешний",
        ]
        .map(str::to_owned),
    );
    let refs: Vec<_> = names.iter().map(String::as_str).collect();
    let mut s = snapshot(&refs, &[]);
    for n in 0..9 {
        edge(&mut s, n, n + 1, EdgeKind::Call);
    }
    for b in [11, 12] {
        edge(&mut s, 10, b, EdgeKind::Call);
        edge(&mut s, 13, b, EdgeKind::Call);
    }
    let r = report(&s, &test_settings());
    let proposal = &r.suggestions[0];
    assert_eq!(
        (
            proposal.name.as_str(),
            proposal.objects.len(),
            proposal.shared_callers,
            proposal.internal_sites
        ),
        ("ЗаплатыДанных", 12, 1, 9)
    );
    assert!(!proposal.objects.contains(&object_key(&s.modules[10].key)));
}

#[test]
fn calls_group_precedes_same_named_component_when_name_proposal_is_suppressed() {
    let mut s = snapshot(
        &["ЗаказА", "ЗаказБ", "ЗаказВ", "Печать", "Архив"],
        &[("Заказ", &[])],
    );
    edge(&mut s, 0, 1, EdgeKind::Call);
    edge(&mut s, 1, 2, EdgeKind::Call);
    for _ in 0..5 {
        edge(&mut s, 0, 3, EdgeKind::Call);
        edge(&mut s, 3, 4, EdgeKind::Call);
    }
    let r = report(&s, &test_settings());
    assert_eq!(r.suggestions.len(), 1);
    let group = &r.suggestions[0];
    assert_eq!(group.basis, SuggestionBasis::Calls);
    let mut expected: Vec<_> = [0, 3, 4].map(|i| object_key(&s.modules[i].key)).into();
    expected.sort();
    assert_eq!(group.objects, expected);
    for o in &r.unplaced {
        let h = o.hint.as_ref().unwrap();
        if group.objects.contains(&o.object) {
            assert_eq!(h.kind, PlacementHintKind::Suggested);
            assert_eq!(h.basis, HintBasis::Group);
        } else {
            assert_eq!(h.target, "Рабочий:Заказ");
            assert_eq!(h.basis, HintBasis::Name);
        }
    }
}

#[test]
fn mutual_hint_at_zero_threshold_still_requires_both_directions() {
    let mut s = snapshot(&["Служба", "Цель"], &[("Подсистема", &["Цель"])]);
    let mut settings = test_settings();
    settings.components.hint_min_sites = 0;
    assert_eq!(report(&s, &settings).unplaced[0].hint, None);
    edge(&mut s, 1, 0, EdgeKind::Call);
    assert_eq!(report(&s, &settings).unplaced[0].hint, None);
    edge(&mut s, 0, 1, EdgeKind::Call);
    let hint = report(&s, &settings).unplaced[0].hint.clone().unwrap();
    assert_eq!(hint.basis, HintBasis::Mutual);
    assert_eq!(hint.sites, 2);
    s.edges.remove(0);
    assert_eq!(report(&s, &settings).unplaced[0].hint, None);
}

#[test]
fn generic_stem_filter_uses_original_word_sequence_before_concatenation() {
    let mut s = snapshot(&["Об_мен_А", "Об_мен_Б", "Об_мен_В"], &[]);
    edge(&mut s, 0, 1, EdgeKind::Call);
    edge(&mut s, 1, 2, EdgeKind::Call);
    let r = report(&s, &test_settings());
    assert_eq!(r.suggestions.len(), 1);
    assert_eq!(r.suggestions[0].name, "Обмен");
    assert_eq!(r.suggestions[0].basis, SuggestionBasis::NameStem);
    assert_eq!(r.suggestions[0].objects.len(), 3);
}

#[test]
fn part_user_index_visits_each_edge_once_regardless_of_part_count() {
    let names: Vec<_> = (0..128)
        .map(|i| format!("Объект{i}"))
        .chain(["Вход".into()])
        .collect();
    let refs: Vec<_> = names.iter().map(String::as_str).collect();
    let mut s = snapshot(&refs, &[("Части", &refs[..128]), ("Пользователь", &refs[128..])]);
    for to in 0..128 {
        s.modules[to].methods.push(Method {
            name: "Выполнить".into(),
            export: true,
            ..Default::default()
        });
        edge(&mut s, 128, to, EdgeKind::Call);
    }
    EXPORT_EDGE_VISITS.with(|visits| visits.set(0));
    let r = report(&s, &test_settings());
    assert_eq!(EXPORT_EDGE_VISITS.with(std::cell::Cell::get), 128);
    let parts = r
        .components
        .iter()
        .find(|c| c.key == ComponentKey::new("Рабочий", "Части"))
        .unwrap();
    assert_eq!(parts.groups.len(), 128);
    assert_eq!(
        parts.group_users,
        vec![vec![expected_user(ComponentKey::new("Рабочий", "Пользователь"), 1)]; 128]
    );
}

#[test]
fn name_stem_expands_six_confirmed_queries_to_eight_and_counts_the_group() {
    let names = [
        "ЗаплатыА",
        "ЗаплатыБ",
        "ЗаплатыВ",
        "ЗаплатыГ",
        "ЗаплатыД",
        "ЗаплатыЕ",
        "ЗаплатыЖ",
        "ЗаплатыЗ",
        "Первый",
        "Второй",
    ];
    let mut s = snapshot(&names, &[]);
    for caller in [8, 9] {
        for target in 0..6 {
            edge(&mut s, caller, target, EdgeKind::Call);
        }
    }
    // The last two unconfirmed objects start with the core name.
    let expected = SubsystemSuggestion {
        name: "Заплаты".into(),
        basis: SuggestionBasis::NameStem,
        objects: names[..8]
            .iter()
            .map(|n| format!("Рабочий:CommonModule.{n}"))
            .collect(),
        shared_callers: 2,
        ..Default::default()
    };
    assert_eq!(
        report(&s, &Settings::default()).suggestions.as_slice(),
        std::slice::from_ref(&expected)
    );
    // Apply the minimum to the whole group. A core of four suffices for eight objects.
    s.edges.clear();
    for caller in [8, 9] {
        for target in 0..4 {
            edge(&mut s, caller, target, EdgeKind::Call);
        }
    }
    assert_eq!(report(&s, &Settings::default()).suggestions, [expected]);
    // Internal sites include the smaller unconfirmed pair.
    s.edges.clear();
    for a in 0..5 {
        edge(&mut s, a, a + 1, EdgeKind::Call);
    }
    edge(&mut s, 6, 7, EdgeKind::Call);
    let r = report(&s, &Settings::default());
    assert_eq!(
        (
            r.suggestions[0].objects.len(),
            r.suggestions[0].shared_callers,
            r.suggestions[0].internal_sites
        ),
        (8, 0, 6)
    );
    // Check the fraction after expansion. A cohesive core of 2/2 covers only 2/8 of the group.
    s.edges.clear();
    edge(&mut s, 0, 1, EdgeKind::ByName);
    assert_eq!(report(&s, &Settings::default()).suggestions, []);
}

#[test]
fn name_stem_only_returns_candidates_starting_with_the_two_word_core_name() {
    let names = [
        "ЗаменыНоменклатурыА",
        "ЗаменыНоменклатурыБ",
        "ЗаменыНоменклатурыВ",
        "ЗаменыНоменклатурыГ",
        "ЗаменыВЗаказеКлиентаА",
        "ЗаменыВЗаказеКлиентаБ",
    ];
    let mut s = snapshot(&names, &[]);
    for a in 0..3 {
        edge(&mut s, a, a + 1, EdgeKind::Call);
    }
    let mut settings = Settings::default();
    settings.components.suggest_min_objects = 4;
    let expected = SubsystemSuggestion {
        name: "ЗаменыНоменклатуры".into(),
        basis: SuggestionBasis::NameStem,
        objects: names[..4]
            .iter()
            .map(|n| format!("Рабочий:CommonModule.{n}"))
            .collect(),
        internal_sites: 3,
        ..Default::default()
    };
    assert_eq!(
        report(&s, &settings).suggestions.as_slice(),
        std::slice::from_ref(&expected)
    );
    // The third core word differs. Sharing the first word alone cannot restore an unrelated object.
    let extra = snapshot(&["ЗаменыДругойТемы"], &[]);
    s.modules.extend(extra.modules);
    s.object_belongings.extend(extra.object_belongings);
    assert_eq!(report(&s, &settings).suggestions, [expected]);
    // A candidate without a core yields no suggestion even at zero thresholds.
    s.edges.clear();
    settings.components.suggest_min_objects = 0;
    settings.components.suggest_min_shared_callers = 0;
    assert_eq!(
        report(&s, &settings)
            .suggestions
            .into_iter()
            .filter(|p| p.basis == SuggestionBasis::NameStem)
            .collect::<Vec<_>>(),
        []
    );
    // Two groups differ by their second word and lack links or shared callers. A one-letter prefix joins
    // the second word, so both groups would receive names and suggestions without the empty core check.
    let names = [
        "ВЗаказеА",
        "ВЗаказеБ",
        "ВЗаказеВ",
        "ВОтчётеА",
        "ВОтчётеБ",
        "ВОтчётеВ",
    ];
    let s = snapshot(&names, &[]);
    let mut settings = Settings::default();
    settings.components.suggest_min_objects = 3;
    settings.components.suggest_min_shared_callers = 0;
    assert_eq!(report(&s, &settings).suggestions, []);
}

#[test]
fn name_stem_name_starts_at_the_first_word_even_when_a_longer_shared_tail_exists() {
    let mut s = snapshot(
        &[
            "ЗаплатыПервыйОбщийДлинныйХвост",
            "ЗаплатыВторойОбщийДлинныйХвост",
            "ЗаплатыТретийОбщийДлинныйХвост",
        ],
        &[],
    );
    edge(&mut s, 0, 1, EdgeKind::Call);
    edge(&mut s, 1, 2, EdgeKind::Call);
    let r = report(&s, &test_settings());
    assert_eq!(
        (r.suggestions[0].name.as_str(), r.suggestions[0].objects.len()),
        ("Заплаты", 3)
    );
}

#[test]
fn existing_name_hints_precede_ignore_and_covered_share_filters() {
    let names = [
        "П_ЗаплатыА",
        "П_ЗаплатыБ",
        "П_ЗаплатыВ",
        "П_ЗаплатыГ",
        "П_ЗаплатыД",
    ];
    let mut s = snapshot(&names, &[("П_Заплаты", &names[..4])]);
    for a in 0..4 {
        edge(&mut s, a, a + 1, EdgeKind::ByName);
    }
    let mut settings = Settings::default();
    settings.components.ignore_suggestions = vec!["заплаты".into()];
    let r = report(&s, &settings);
    assert_eq!(r.suggestions, []);
    assert_eq!(
        r.unplaced,
        [UnplacedObject {
            object: "Рабочий:CommonModule.П_ЗаплатыД".into(),
            hint: Some(PlacementHint {
                target: "Рабочий:П_Заплаты".into(),
                kind: PlacementHintKind::Existing,
                basis: HintBasis::Name,
                ..Default::default()
            }),
            ..Default::default()
        }]
    );
}

// A member matching the core name prefix with no sites of its own gets a suggestion hint with sites = 0.
#[test]
fn name_group_confirmation_can_leave_an_isolated_member_with_zero_hint_sites() {
    let mut s = snapshot(&["П_ПечатьА", "П_ПечатьБ", "П_ПечатьВ"], &[]);
    edge(&mut s, 0, 1, EdgeKind::Call);
    let r = report(&s, &test_settings());
    assert_eq!(
        (
            r.suggestions.len(),
            r.suggestions[0].name.as_str(),
            r.suggestions[0].objects.len(),
            r.suggestions[0].internal_sites
        ),
        (1, "Печать", 3, 1)
    );
    let hint = r
        .unplaced
        .iter()
        .find(|o| o.object.ends_with(".П_ПечатьВ"))
        .unwrap()
        .hint
        .as_ref()
        .unwrap();
    assert_eq!(
        (&hint.target, &hint.kind, hint.sites, hint.basis),
        (
            &"Печать".into(),
            &PlacementHintKind::Suggested,
            0,
            HintBasis::Group
        )
    );
    // A generic stem produces neither a suggestion nor a hint.
    let mut s = snapshot(&["П_ОбменА", "П_ОбменБ", "П_ОбменВ"], &[]);
    edge(&mut s, 0, 1, EdgeKind::Call);
    let r = report(&s, &test_settings());
    assert_eq!(r.suggestions, vec![]);
    assert_eq!(r.unplaced.len(), 3);
    assert!(r.unplaced.iter().all(|o| o.hint.is_none()));
}
