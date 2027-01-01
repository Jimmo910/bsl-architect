use super::*;

/// Make the caller long enough to contain all call sites.
fn client() -> Module {
    let mut caller = method("Вызвать", "вызов");
    caller.line_end = 10;
    module("Клиент", vec![caller])
}

/// Comparison input with independently derived expectations.
struct Case {
    name: &'static str,
    base: Snapshot,
    head: Snapshot,
    /// Counts of moves, local renames and parts of a split.
    moves: usize,
    local_renames: usize,
    module_renames: usize,
    splits: usize,
    /// Counts of new sites in head and missing sites in base.
    sites_added: usize,
    sites_removed: usize,
}

fn calls(from: &Module, to: &Module, target_method: &str, lines: &[u32]) -> Vec<Edge> {
    lines
        .iter()
        .map(|&line| edge(from, to, target_method, line))
        .collect()
}

/// The method moves unchanged and head adds a third call.
fn moved_method() -> Case {
    let (client, other) = (client(), module("Прочее", vec![method("Другой", "иное")]));
    let source = module(
        "Источник",
        vec![method("Метод", "тело"), method("Остаток", "остаток")],
    );
    let target = module("Приёмник", vec![method("Метод", "тело")]);
    let remainder = module("Источник", vec![method("Остаток", "остаток")]);
    Case {
        name: "method move (NameAndBody)",
        base: snapshot(
            vec![client.clone(), other.clone(), source.clone()],
            calls(&client, &source, "Метод", &[2, 3]),
        ),
        head: snapshot(
            vec![client.clone(), other, remainder, target.clone()],
            calls(&client, &target, "Метод", &[2, 3, 4]),
        ),
        moves: 1,
        local_renames: 0,
        module_renames: 0,
        splits: 0,
        sites_added: 1,
        sites_removed: 0,
    }
}

/// A local NearName rename changes one letter. One call disappears.
fn local_rename() -> Case {
    let client = client();
    let old = module("Расчёты", vec![method("РассчитатьСумму", "1")]);
    let new = module("Расчёты", vec![method("РассчитатьСуммы", "2")]);
    Case {
        name: "local rename (NearName)",
        base: snapshot(
            vec![client.clone(), old.clone()],
            calls(&client, &old, "РассчитатьСумму", &[2, 3]),
        ),
        head: snapshot(
            vec![client.clone(), new.clone()],
            calls(&client, &new, "РассчитатьСуммы", &[2]),
        ),
        moves: 0,
        local_renames: 1,
        module_renames: 0,
        splits: 0,
        sites_added: 0,
        sites_removed: 1,
    }
}

/// Both methods move when the module splits in two. Calls follow them.
fn split_module() -> Case {
    let client = client();
    let big = module("Большой", vec![method("Первый", "п"), method("Второй", "в")]);
    let (first, second) = (
        module("ЧастьА", vec![method("Первый", "п")]),
        module("ЧастьБ", vec![method("Второй", "в")]),
    );
    let mut base_edges = calls(&client, &big, "Первый", &[2]);
    base_edges.extend(calls(&client, &big, "Второй", &[3]));
    let mut head_edges = calls(&client, &first, "Первый", &[2]);
    head_edges.extend(calls(&client, &second, "Второй", &[3]));
    Case {
        name: "module split into two parts",
        base: snapshot(vec![client.clone(), big], base_edges),
        head: snapshot(vec![client, first, second], head_edges),
        moves: 2,
        local_renames: 0,
        module_renames: 0,
        splits: 1,
        sites_added: 0,
        sites_removed: 0,
    }
}

/// The module changes name but keeps its UUID. One of two call sites disappears.
fn renamed_module() -> Case {
    let client = client();
    let mut old = module("Старый", vec![method("Метод", "тело")]);
    old.uuid = Some("общий-uuid".into());
    let mut new = module("Новый", vec![method("Метод", "тело")]);
    new.uuid = old.uuid.clone();
    Case {
        name: "module rename by UUID",
        base: snapshot(
            vec![client.clone(), old.clone()],
            calls(&client, &old, "Метод", &[2, 3]),
        ),
        head: snapshot(
            vec![client.clone(), new.clone()],
            calls(&client, &new, "Метод", &[2]),
        ),
        moves: 0,
        local_renames: 0,
        module_renames: 1,
        splits: 0,
        sites_added: 0,
        sites_removed: 1,
    }
}

/// Two conditional declarations share a name. The second moves to another module.
fn same_name_branches() -> Case {
    let client = client();
    let mut first = method("Одноимённый", "первое");
    first.line_start = 1;
    first.line_end = 3;
    first.name_line = 1;
    let mut second = method("Одноимённый", "второе");
    second.line_start = 5;
    second.line_end = 8;
    second.name_line = 5;
    let both = module("Ветки", vec![first.clone(), second.clone()]);
    let kept = module("Ветки", vec![first]);
    let target = module("Приёмник", vec![second]);
    let mut head_edges = calls(&client, &kept, "Одноимённый", &[2]);
    head_edges.extend(calls(&client, &target, "Одноимённый", &[3]));
    Case {
        name: "same name in two branches, one declaration moved",
        base: snapshot(
            vec![client.clone(), both.clone()],
            calls(&client, &both, "Одноимённый", &[2, 3]),
        ),
        head: snapshot(vec![client, kept, target], head_edges),
        moves: 1,
        local_renames: 0,
        module_renames: 0,
        splits: 0,
        sites_added: 0,
        sites_removed: 0,
    }
}

/// Extracting a local method preserves the site on the second pass.
fn extracted_method() -> Case {
    let target = module("Цель", vec![method("Метод", "цель")]);
    let old = client();
    let mut extracted = method("Вынесенное", "вынесено");
    extracted.line_start = 11;
    extracted.line_end = 20;
    extracted.name_line = 11;
    let mut head_client = client();
    head_client.methods.push(extracted);
    let mut moved_call = edge(&head_client, &target, "Метод", 12);
    moved_call.from_method = Some("Вынесенное".into());
    Case {
        name: "extract a local method",
        base: snapshot(
            vec![old.clone(), target.clone()],
            calls(&old, &target, "Метод", &[2]),
        ),
        head: snapshot(vec![head_client, target], vec![moved_call]),
        moves: 0,
        local_renames: 0,
        module_renames: 0,
        splits: 0,
        sites_added: 0,
        sites_removed: 0,
    }
}

fn cases() -> Vec<Case> {
    vec![
        moved_method(),
        local_rename(),
        split_module(),
        renamed_module(),
        same_name_branches(),
        extracted_method(),
    ]
}

#[test]
fn revision_match_from_diff_restores_the_common_table() {
    for case in cases() {
        let matched = match_revisions(&case.base, &case.head, &[]);
        let diff = compare(&case.base, &case.head);
        let restored = RevisionMatch::from_diff(&case.base, &case.head, &diff);
        let name = case.name;
        // Derive counts independently of matching.
        assert_eq!(diff.methods_moved.len(), case.moves, "{name}");
        assert_eq!(diff.methods_renamed.len(), case.local_renames, "{name}");
        assert_eq!(diff.modules_renamed.len(), case.module_renames, "{name}");
        assert_eq!(diff.modules_split.len(), case.splits, "{name}");
        // Reconstructing the table must reproduce the original matches.
        assert_eq!(restored.modules_matched, matched.modules_matched, "{name}");
        assert_eq!(restored.methods_matched, matched.methods_matched, "{name}");
        assert_eq!(restored.modules_split, matched.modules_split, "{name}");
        assert_eq!(restored.modules_added, matched.modules_added, "{name}");
        assert_eq!(restored.modules_removed, matched.modules_removed, "{name}");
        assert_eq!(restored.modules_renamed, matched.modules_renamed, "{name}");
        assert_eq!(restored.methods_moved, matched.methods_moved, "{name}");
        assert_eq!(restored.methods_renamed, matched.methods_renamed, "{name}");
    }
}

#[test]
fn site_partners_reproduce_sites_added_and_removed() {
    for case in cases() {
        let diff = compare(&case.base, &case.head);
        let partners = site_partners(&case.base, &case.head, &diff);
        let name = case.name;
        assert_eq!(partners.len(), case.head.edges.len(), "{name}");
        let mut added: Vec<_> = case
            .head
            .edges
            .iter()
            .zip(&partners)
            .filter(|(_, partner)| partner.is_none())
            .map(|(edge, _)| edge.clone())
            .collect();
        let mut paired = vec![false; case.base.edges.len()];
        for partner in partners.iter().flatten() {
            assert!(!paired[*partner], "{name}: base site matched twice");
            paired[*partner] = true;
        }
        let mut removed: Vec<_> = case
            .base
            .edges
            .iter()
            .zip(&paired)
            .filter(|(_, paired)| !**paired)
            .map(|(edge, _)| edge.clone())
            .collect();
        assert_eq!(added.len(), case.sites_added, "{name}");
        assert_eq!(removed.len(), case.sites_removed, "{name}");
        let (mut expected_added, mut expected_removed) = (diff.sites_added, diff.sites_removed);
        added.sort();
        removed.sort();
        expected_added.sort();
        expected_removed.sort();
        assert_eq!(added, expected_added, "{name}");
        assert_eq!(removed, expected_removed, "{name}");
    }
    moved_caller_keeps_the_pairs_of_its_base_sites();
}

fn moved_caller_keeps_the_pairs_of_its_base_sites() {
    // The caller moves with two calls to the same target. Head has three calls. Lines shift, so
    // multiplicity determines the pairs.
    let other = module("Прочее", vec![method("Иное", "иное")]);
    let mut base_caller = method("Вызвать", "вызов");
    base_caller.line_end = 10;
    let source = module(
        "Исполнитель",
        vec![base_caller.clone(), method("Другое", "другое")],
    );
    let target = module("Цель", vec![method("Метод", "цель")]);
    let remainder = module("Исполнитель", vec![method("Другое", "другое")]);
    let mut moved_caller = base_caller;
    moved_caller.line_start = 4;
    moved_caller.line_end = 9;
    moved_caller.name_line = 4;
    let destination = module("Новый", vec![moved_caller]);
    // Base sites occur on lines 3 and 2 in that order. Indices differ from line order.
    let mut base_edges = calls(&source, &target, "Метод", &[3]);
    base_edges.extend(calls(&source, &target, "Метод", &[2]));
    let base = snapshot(vec![other.clone(), source, target.clone()], base_edges);
    let head = snapshot(
        vec![other, remainder, target.clone(), destination.clone()],
        calls(&destination, &target, "Метод", &[5, 6, 7]),
    );
    let diff = compare(&base, &head);
    assert_eq!(diff.methods_moved.len(), 1);
    assert_eq!(
        diff.sites_added,
        vec![head.edges[2].clone()],
        "only the last of three sites is new"
    );
    // Head sites 5 and 6 match base sites 2 and 3 (indices 1 and 0). Site 7 is new.
    assert_eq!(site_partners(&base, &head, &diff), vec![Some(1), Some(0), None]);
}
