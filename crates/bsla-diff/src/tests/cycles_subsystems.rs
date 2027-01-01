use super::*;

#[test]
fn cycles_shrink_split_grow_and_join_follow_containment() {
    let base = Snapshot::default();
    let cycle = |names: &[&str]| Cycle {
        modules: names.iter().map(|s| key(s)).collect(),
        edges: vec![],
    };
    let bm = GraphMetrics {
        cycles: vec![cycle(&["А", "Б", "В", "Г"])],
        ..Default::default()
    };
    for (groups, expected) in [
        (vec![vec!["А", "Б", "В"]], 0),
        (vec![vec!["А", "Б"], vec!["В", "Г"]], 0),
        (vec![vec!["А", "Б", "В", "Г", "Д"]], 1),
        (vec![vec!["А", "Д"]], 1),
    ] {
        let hm = GraphMetrics {
            cycles: groups.iter().map(|g| cycle(g)).collect(),
            ..Default::default()
        };
        let r = diff(&base, &bm, &base, &hm, &[]);
        assert_eq!(r.cycles_added.len(), expected, "{groups:?}");
    }
}

#[test]
fn subsystem_uuid_rename_and_key_fallback_are_sorted_and_project_scoped() {
    let sub = |project: &str, path: &str, uuid: &str| Subsystem {
        project: project.into(),
        path: path.into(),
        uuid: uuid.into(),
        ..Default::default()
    };
    let b = Snapshot {
        subsystems: vec![
            sub("П", "Старое", "abcdef00-1234-4321-8765-abcdefabcdef"),
            sub("П", "Й", ""),
            sub("Другой", "Старое", "1"),
        ],
        ..Default::default()
    };
    let h = Snapshot {
        subsystems: vec![
            sub("П", "Родитель/Новое", "ABCDEF00-1234-4321-8765-ABCDEFABCDEF"),
            sub("П", "и\u{306}", ""),
            sub("Другой", "Старое", "1"),
        ],
        ..Default::default()
    };
    assert_eq!(
        bsla_core::component_match::matching(&b, &h),
        [
            (
                ComponentKey::new("П", "Старое"),
                ComponentKey::new("П", "Родитель/Новое"),
            ),
            (ComponentKey::new("П", "Й"), ComponentKey::new("П", "и\u{306}")),
            (
                ComponentKey::new("Другой", "Старое"),
                ComponentKey::new("Другой", "Старое"),
            ),
        ]
        .into_iter()
        .collect()
    );
    let r = diff(&b, &GraphMetrics::default(), &h, &GraphMetrics::default(), &[]);
    assert_eq!(
        r.subsystems_renamed,
        [SubsystemRenamed {
            from: ComponentKey::new("П", "Старое"),
            to: ComponentKey::new("П", "Родитель/Новое"),
        }]
    );
}
