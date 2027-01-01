use super::*;

#[test]
fn near_name_uses_unicode_edit_distance_boundaries_and_unique_pairs() {
    // Eight characters and exactly two substitutions. Case changes do not count.
    for (old, new, expected) in [
        ("АБВГДЕЖЗ", "абвгдеик", true),
        ("АБВГДЕЖЗ", "АБВГДЕЖЗИК", true),
        ("АБВГДЕЖЗИК", "АБВГДЕЖЗ", true),
        (
            "ДобавитьУсловиеСцепленияГраф",
            "ДобавитьУсловиеСцепленияГрафы",
            true,
        ),
        ("ABCDEFGH", "abcdefxy", true),
        ("АБВГДЕЖЗ", "АБВГДИКЛ", false),
        ("АБВГДЕЖ", "АБВГДЕЗ", false),
        ("АБВГДЕЖЗ", "АБВГДЕЖЗИКЛ", false),
    ] {
        let matched = match_revisions(
            &snapshot(vec![module("Старый", vec![method(old, "до")])], vec![]),
            &snapshot(vec![module("Новый", vec![method(new, "после")])], vec![]),
            &[],
        );
        let moves = if expected {
            vec![MovedMethod {
                method: old.into(),
                from: key("Старый"),
                to: key("Новый"),
                to_method: new.into(),
                basis: MoveBasis::NearName,
                base_line: 1,
                line: 1,
            }]
        } else {
            vec![]
        };
        assert_eq!(matched.methods_moved, moves, "{old} -> {new}");
    }
    // Ambiguity on either side rules out NearName. Sketches are empty.
    for reverse in [false, true] {
        let one = snapshot(vec![module("Один", vec![method("АБВГДЕЖЗ", "а")])], vec![]);
        let two = snapshot(
            vec![module(
                "Два",
                vec![method("АБВГДЕЖИ", "б"), method("АБВГДЕЖК", "в")],
            )],
            vec![],
        );
        let (base, head) = if reverse { (&two, &one) } else { (&one, &two) };
        assert_eq!(match_revisions(base, head, &[]).methods_moved, vec![]);
    }
}

#[test]
fn split_has_eight_destinations_and_only_destination_topics() {
    let mut methods: Vec<_> = (0..7)
        .map(|i| method(&format!("Метод{i}"), &format!("тело{i}")))
        .collect();
    methods.push(method("ДобавитьУсловиеСцепленияГраф", "старое тело"));
    for name in ["Служебный", "Подготовить", "Общий", "БезВызовов"] {
        let mut helper = method(name, "служебное тело");
        helper.export = false;
        methods.push(helper);
    }
    let donor = module("ПадьЛуг_Заплаты", methods);
    let mut edges = vec![];
    for (from, to) in [
        ("ДобавитьУсловиеСцепленияГраф", "Служебный"),
        ("Служебный", "Подготовить"),
        ("Метод0", "Общий"),
        ("Метод1", "Общий"),
    ] {
        let mut e = edge(&donor, &donor, to, 1);
        e.from_method = Some(from.into());
        edges.push(e);
    }
    let destinations: Vec<_> = (0..8)
        .map(|i| {
            module(
                &format!("Часть{i}"),
                vec![if i == 7 {
                    method("ДобавитьУсловиеСцепленияГрафы", "полностью переписано")
                } else {
                    donor.methods[i].clone()
                }],
            )
        })
        .collect();
    let base = snapshot(vec![donor.clone()], edges);
    let head = snapshot(destinations.clone(), vec![]);
    let matched = match_revisions(&base, &head, &[]);
    assert_eq!(
        matched.modules_split,
        vec![Split {
            from: donor.key.clone(),
            into: destinations.iter().map(|m| m.key.clone()).collect(),
            methods: 8
        }]
    );
    let hints = split_topic_hints(&matched);
    let mut expected: BTreeMap<_, _> = donor.methods[..8]
        .iter()
        .zip(&destinations)
        .map(|(m, dest)| (format!("{}#{}", donor.key, m.name), dest.name.clone()))
        .collect();
    expected.insert(format!("{}#Служебный", donor.key), "Часть7".into());
    expected.insert(format!("{}#Подготовить", donor.key), "Часть7".into());
    assert_eq!(hints, expected);
    assert_eq!(
        hints.values().collect::<std::collections::BTreeSet<_>>(),
        destinations.iter().map(|m| &m.name).collect()
    );
    assert_eq!(
        matched
            .methods_moved
            .iter()
            .find(|m| m.to == key("Часть7"))
            .unwrap()
            .basis,
        MoveBasis::NearName
    );
    // Module and edge order do not affect topics or moves.
    let mut shuffled = base;
    shuffled.edges.reverse();
    let mut shuffled_head = head;
    shuffled_head.modules.reverse();
    assert_eq!(match_revisions(&shuffled, &shuffled_head, &[]), matched);
}

#[test]
fn callers_require_all_same_production_methods_and_new_unique_target() {
    let old = module("Старый", vec![method("Удаляемый", "до")]);
    let new = module("Новый", vec![method("СовсемДругоеИмя", "после")]);
    let c1 = module("Клиент1", vec![method("Вызвать", "вызов")]);
    let c2 = module("Клиент2", c1.methods.clone());
    let base = snapshot(
        vec![old.clone(), c1.clone(), c2.clone()],
        vec![edge(&c1, &old, "Удаляемый", 1), edge(&c2, &old, "Удаляемый", 2)],
    );
    let head = snapshot(
        vec![new.clone(), c1.clone(), c2.clone()],
        vec![
            edge(&c1, &new, "СовсемДругоеИмя", 10),
            edge(&c2, &new, "СовсемДругоеИмя", 20),
        ],
    );
    let expected = vec![MovedMethod {
        method: "Удаляемый".into(),
        from: old.key.clone(),
        to: new.key.clone(),
        to_method: "СовсемДругоеИмя".into(),
        basis: MoveBasis::Callers,
        base_line: 1,
        line: 1,
    }];
    assert_eq!(match_revisions(&base, &head, &[]).methods_moved, expected);
    for failure in 0..6 {
        let mut b = base.clone();
        let mut h = head.clone();
        match failure {
            0 => {
                h.edges.pop();
            }
            1 => {
                h.edges[1].from_method = Some("ИнойМетод".into());
            }
            2 => {
                b.modules[0].methods[0].export = false;
            }
            3 => {
                for s in [&mut b, &mut h] {
                    s.modules
                        .iter_mut()
                        .filter(|m| m.key != old.key && m.key != new.key)
                        .for_each(|m| m.role = ProjectRole::Test);
                }
            }
            4 => {
                let mut retained = edge(&c1, &old, "Удаляемый", 30);
                retained.to = Target::External {
                    module: old.name.clone(),
                    method: "Удаляемый".into(),
                };
                h.edges.push(retained);
            }
            _ => {
                let rival = module("Другой", vec![method("Неоднозначный", "иное")]);
                h.edges.extend([
                    edge(&c1, &rival, "Неоднозначный", 30),
                    edge(&c2, &rival, "Неоднозначный", 40),
                ]);
                h.modules.push(rival);
            }
        }
        assert_eq!(
            match_revisions(&b, &h, &[]).methods_moved,
            vec![],
            "scenario {failure}"
        );
    }
    // A UUID-based module rename preserves caller identity.
    let mut b = base;
    let mut h = head;
    b.modules[1].uuid = Some("клиент".into());
    h.modules[1].uuid = Some("клиент".into());
    h.modules[1].key = key("ПереименованныйКлиент");
    h.edges[0].from_module = Some(h.modules[1].key.clone());
    assert_eq!(match_revisions(&b, &h, &[]).methods_moved, expected);
}

#[test]
fn callers_include_internal_production_calls_and_match_one_caller() {
    // An internal production call still targets the same method.
    let old = module("До", vec![method("Удаляемый", "до"), method("Вызвать", "вызов")]);
    let new = module("После", vec![method("СовсемДругоеИмя", "после")]);
    let caller = module("До", vec![old.methods[1].clone()]);
    let base = snapshot(vec![old.clone()], vec![edge(&old, &old, "Удаляемый", 1)]);
    let head = snapshot(
        vec![caller.clone(), new.clone()],
        vec![edge(&caller, &new, "СовсемДругоеИмя", 2)],
    );
    assert_eq!(
        match_revisions(&base, &head, &[]).methods_moved,
        vec![MovedMethod {
            method: "Удаляемый".into(),
            from: old.key,
            to: new.key,
            to_method: "СовсемДругоеИмя".into(),
            basis: MoveBasis::Callers,
            base_line: 1,
            line: 1,
        }]
    );
}

#[test]
fn topic_propagation_skips_retained_and_locally_matched_helpers() {
    // Two exports move. One helper retains its name and another matches by similarity within the same
    // module. Neither receives a hint from the calling export.
    let mut local = method("Бывший", "до");
    local.export = false;
    local.body_sketch = vec![1, 2, 3];
    let mut retained = method("Оставшийся", "то же тело");
    retained.export = false;
    let donor = module(
        "Донор",
        vec![
            method("Первый", "один"),
            method("Второй", "два"),
            local,
            retained.clone(),
        ],
    );
    let a = module("ЧастьА", vec![donor.methods[0].clone()]);
    let b = module("ЧастьБ", vec![donor.methods[1].clone()]);
    let mut renamed = donor.methods[2].clone();
    renamed.name = "Иной".into();
    renamed.body_hash = "после".into();
    let remaining = module("Донор", vec![renamed, retained]);
    let edges = ["Бывший", "Оставшийся"]
        .iter()
        .map(|target| {
            let mut e = edge(&donor, &donor, target, 2);
            e.from_method = Some("Первый".into());
            e
        })
        .collect();
    let matched = match_revisions(
        &snapshot(vec![donor.clone()], edges),
        &snapshot(vec![remaining, a, b], vec![]),
        &[],
    );
    assert_eq!(
        matched.modules_split,
        vec![Split {
            from: donor.key.clone(),
            into: vec![key("ЧастьА"), key("ЧастьБ")],
            methods: 2
        }]
    );
    assert_eq!(
        split_topic_hints(&matched),
        BTreeMap::from([
            (format!("{}#Первый", donor.key), "ЧастьА".into()),
            (format!("{}#Второй", donor.key), "ЧастьБ".into()),
        ])
    );
}

#[test]
fn callers_reject_retained_manager_calls_in_both_dialects() {
    let old = object_module("Заказ", ModuleKind::ManagerModule);
    let new = module("Новый", vec![method("СовсемДругоеИмя", "полностью новое")]);
    let caller = module("Клиент", vec![method("Вызвать", "вызов")]);
    let base = snapshot(
        vec![old.clone(), caller.clone()],
        vec![edge(&caller, &old, "Обработать", 2)],
    );
    let mut head = snapshot(
        vec![new.clone(), caller.clone()],
        vec![edge(&caller, &new, "СовсемДругоеИмя", 3)],
    );
    assert_eq!(
        match_revisions(&base, &head, &[]).methods_moved,
        vec![MovedMethod {
            method: "Обработать".into(),
            from: old.key.clone(),
            to: new.key.clone(),
            to_method: "СовсемДругоеИмя".into(),
            basis: MoveBasis::Callers,
            base_line: 1,
            line: 1,
        }]
    );
    // For a removed manager, External names the collection and object. The module display name uses a
    // different format.
    for receiver in ["Документы.Заказ", "Documents.Заказ"] {
        let mut retained = edge(&caller, &old, "Обработать", 4);
        retained.to = Target::External {
            module: receiver.into(),
            method: "Обработать".into(),
        };
        head.edges.push(retained);
        assert_eq!(match_revisions(&base, &head, &[]).methods_moved, vec![]);
        head.edges.pop();
    }
}
