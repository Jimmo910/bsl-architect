use super::*;

#[test]
fn ambiguous_removed_receiver_does_not_claim_a_base_target() {
    let first = module("Сервис", vec![method("Метод", "тело")]);
    let mut second = first.clone();
    second.project = "Другой".into();
    second.key = ModuleKey::new("Другой", &second.owner, None);
    let mut caller = module("Клиент", vec![]);
    caller.project = "Тесты".into();
    caller.key = ModuleKey::new("Тесты", &caller.owner, None);
    caller.role = ProjectRole::Test;
    let base = snapshot(vec![first, second, caller.clone()], vec![]);
    let head = snapshot(vec![caller.clone()], vec![]);
    let call = unbound(&caller, "Сервис", "Метод", false, 2);
    let result = diff(&base, &metrics(vec![]), &head, &metrics(vec![]), &[call]);
    assert_eq!(
        result.removed_calls,
        vec![RemovedCall {
            kind: RemovedKind::Module,
            module: "Сервис".into(),
            method: "Метод".into(),
            file: caller.path,
            line: 2,
            from_module: caller.key,
            from_method: Some("Обработать".into()),
            target: None,
        }]
    );
}

#[test]
fn removed_method_resolves_receiver_independently_in_each_revision() {
    let caller = module("Форма", Vec::new());
    let local = module("Расчёты", vec![method("Итог", "возврат-1")]);
    let mut other = module("Расчёты", Vec::new());
    other.project = "Другой".into();
    other.key = ModuleKey::new(&other.project, &other.owner, None);
    let base = snapshot(vec![caller.clone(), local, other.clone()], Vec::new());
    let head = snapshot(vec![caller.clone(), other], Vec::new());
    let call = unbound(&caller, "Расчёты", "Итог", true, 20);
    let result = diff(&base, &metrics(Vec::new()), &head, &metrics(Vec::new()), &[call]);
    // Base prefers the caller's project. Head finds a module with the same name in another production
    // project where the export is missing.
    assert_eq!(
        result.removed_calls,
        vec![RemovedCall {
            kind: RemovedKind::Method,
            module: "Расчёты".into(),
            target: Some(key("Расчёты")),
            method: "Итог".into(),
            file: caller.path,
            line: 20,
            from_module: caller.key,
            from_method: Some("Обработать".into()),
        }]
    );
}

fn conditional_api() -> (Module, Module) {
    // Two exported function declarations in alternate branches.
    let mut first = method("Итог", "возврат-1");
    first.kind = MethodKind::Function;
    first.line_start = 2;
    let mut second = first.clone();
    second.body_hash = "возврат-3".into();
    second.line_start = 6;
    (
        module("Расчёты", vec![first, second]),
        module("Клиент", Vec::new()),
    )
}

#[test]
fn identical_conditional_declarations_do_not_change_exports() {
    let (api, caller) = conditional_api();
    let base = snapshot(
        vec![api.clone(), caller.clone()],
        vec![edge(&caller, &api, "Итог", 20)],
    );
    let mut head = base.clone();
    head.modules[0].methods.reverse();
    for after in [&base, &head] {
        let result = compare(&base, after);
        assert_eq!(result.exports_changed, Vec::<ExportChange>::new());
        assert_eq!(result.modules_changed, Vec::<ModuleKey>::new());
    }
}

#[test]
fn conditional_method_multisets_preserve_changes_and_multiplicity() {
    let (api, caller) = conditional_api();
    let base = snapshot(
        vec![api.clone(), caller.clone()],
        vec![edge(&caller, &api, "Итог", 20)],
    );
    for change in 0..4 {
        let mut head = base.clone();
        match change {
            0 => head.modules[0].methods[0].body_hash = "возврат-2".into(),
            1 => head.modules[0].methods[0].signature_hash = "другие-параметры".into(),
            2 => head.modules[0].methods.push(api.methods[1].clone()),
            _ => {
                head.modules[0].methods.remove(0);
            }
        }
        // Line count stays constant. The first declaration and multiplicity change.
        assert_eq!(compare(&base, &head).modules_changed, vec![api.key.clone()]);
        let result = compare(&base, &head);
        let expected = match change {
            0 => vec![(
                ExportChangeKind::BodyChanged,
                Compatibility::BodyOnly,
                vec![SiteRef {
                    file: caller.path.clone(),
                    line: 20,
                }],
            )],
            1 => vec![(
                ExportChangeKind::SignatureChanged,
                Compatibility::Compatible,
                vec![SiteRef {
                    file: caller.path.clone(),
                    line: 20,
                }],
            )],
            2 => vec![],
            _ => vec![(
                ExportChangeKind::BodyChanged,
                Compatibility::BodyOnly,
                vec![SiteRef {
                    file: caller.path.clone(),
                    line: 20,
                }],
            )],
        };
        assert_eq!(
            result
                .exports_changed
                .iter()
                .map(|c| (c.change.clone(), c.compatibility.clone(), c.callers_head.clone()))
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn site_surplus_keeps_exact_sites_before_matching_shifted_sites() {
    let a = module("А", Vec::new());
    let b = module("Б", Vec::new());
    let old = edge(&a, &b, "М", 20);
    let extra = edge(&a, &b, "М", 10);
    let base = snapshot(vec![a.clone(), b.clone()], vec![old.clone()]);
    let head = snapshot(base.modules.clone(), vec![extra.clone(), old.clone()]);
    assert_eq!(compare(&base, &head).sites_added, vec![extra.clone()]);
    assert_eq!(compare(&head, &base).sites_removed, vec![extra.clone()]);
    let mut shifted = edge(&a, &b, "М", 30);
    shifted.source = EdgeSource::Own;
    let expanded = snapshot(base.modules.clone(), vec![shifted.clone(), extra, old]);
    // Both unchanged lines cancel out, leaving only the new site.
    assert_eq!(compare(&head, &expanded).sites_added, vec![shifted]);
    assert_eq!(compare(&head, &expanded).sites_removed, Vec::<Edge>::new());
}

#[test]
fn revision_match_json_roundtrip_preserves_splits_hints_and_diff() {
    let donor = module("Донор", vec![method("Первый", "а"), method("Второй", "б")]);
    let a = module("А", vec![donor.methods[0].clone()]);
    let b = module("Б", vec![donor.methods[1].clone()]);
    let mut old = module("Старый", Vec::new());
    old.uuid = Some("uuid".into());
    let mut new = module("Новый", Vec::new());
    new.uuid = old.uuid.clone();
    let base = snapshot(vec![donor.clone(), old.clone()], Vec::new());
    let head = snapshot(vec![a.clone(), b.clone(), new.clone()], Vec::new());
    let matched = match_revisions(&base, &head, &[]);
    let json = serde_json::to_string(&matched).unwrap();
    let restored: RevisionMatch = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, matched);
    assert_eq!(
        restored.modules_matched,
        vec![ModuleMatch {
            base: old.key,
            head: new.key
        }]
    );
    assert_eq!(
        restored.modules_split,
        vec![Split {
            from: donor.key.clone(),
            into: vec![a.key.clone(), b.key.clone()],
            methods: 2,
        }]
    );
    assert_eq!(
        split_topic_hints(&restored),
        BTreeMap::from([
            (format!("{}#Первый", donor.key), "А".into()),
            (format!("{}#Второй", donor.key), "Б".into()),
        ])
    );
    assert_eq!(
        diff_with_match(
            &restored,
            &base,
            &metrics(Vec::new()),
            &head,
            &metrics(Vec::new()),
            &[]
        ),
        compare(&base, &head),
    );
}

#[test]
fn unresolved_surplus_reports_new_line_before_unchanged_line() {
    let a = module("А", Vec::new());
    let mut base = snapshot(vec![a.clone()], Vec::new());
    base.unresolved = vec![unresolved(&a, 20)];
    let mut head = base.clone();
    let extra = unresolved(&a, 10);
    head.unresolved.insert(0, extra.clone());
    assert_eq!(compare(&base, &head).unresolved_added, vec![extra]);
    assert_eq!(
        compare(&head, &base).unresolved_added,
        Vec::<UnresolvedCall>::new()
    );
}

#[test]
fn uuid_case_is_normalized_before_matching_and_ambiguity_checks() {
    let mut old = module("Старый", Vec::new());
    old.uuid = Some("a0b1c2d3-1111-2222-3333-444455556666".into());
    let mut new = module("Новый", Vec::new());
    new.uuid = Some("A0B1C2D3-1111-2222-3333-444455556666".into());
    let base = snapshot(vec![old.clone()], Vec::new());
    let head = snapshot(vec![new.clone()], Vec::new());
    let matched = match_revisions(&base, &head, &[]);
    assert_eq!(
        matched.modules_renamed,
        vec![Renamed {
            from: old.key.clone(),
            to: new.key.clone(),
            uuid: old.uuid.clone().unwrap(),
        }]
    );
    assert_eq!(matched.modules_added, Vec::<ModuleKey>::new());
    assert_eq!(matched.modules_removed, Vec::<ModuleKey>::new());
    let mut duplicate = module("Дубль", Vec::new());
    duplicate.uuid = old.uuid.clone();
    for (before, after) in [
        (snapshot(vec![old.clone(), duplicate.clone()], Vec::new()), head),
        (base, snapshot(vec![new, duplicate], Vec::new())),
    ] {
        // Case variants of a single UUID form an ambiguous group on each side.
        assert_eq!(
            match_revisions(&before, &after, &[]).modules_matched,
            Vec::<ModuleMatch>::new()
        );
    }
}
