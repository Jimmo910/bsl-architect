#![forbid(unsafe_code)]

use bsla_core::*;

fn module(name: &str, methods: &[&str]) -> Module {
    Module {
        key: ModuleKey::new("П", &format!("CommonModule.{name}"), None),
        project: "П".into(),
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        path: format!("П/src/CommonModules/{name}/Module.bsl"),
        methods: methods
            .iter()
            .map(|name| Method {
                name: (*name).into(),
                export: true,
                visibility: Visibility::Public,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn interface_shares_count_distinct_methods_and_modules_independently() {
    // The target has four public methods across two modules. One caller uses two in one module and another
    // uses one in the other. Repeat calls do not expand the interface.
    let modules = vec![
        module("КлиентА", &[]),
        module("КлиентВ", &[]),
        module("Один", &["Первый", "Второй"]),
        module("Другой", &["Третий", "Четвёртый"]),
    ];
    let snapshot = Snapshot {
        projects: vec![Project {
            name: "П".into(),
            ..Default::default()
        }],
        object_belongings: modules
            .iter()
            .map(|m| (m.key.0.clone(), Belonging::Own))
            .collect(),
        subsystems: [
            ("А", vec!["КлиентА"]),
            ("Б", vec!["Один", "Другой"]),
            ("В", vec!["КлиентВ"]),
        ]
        .into_iter()
        .map(|(name, objects)| Subsystem {
            project: "П".into(),
            path: name.into(),
            name: name.into(),
            uuid: name.into(),
            content: objects
                .into_iter()
                .map(|name| format!("CommonModule.{name}"))
                .collect(),
            ..Default::default()
        })
        .collect(),
        edges: [
            (0, 2, "Первый", 3),
            (0, 2, "Второй", 4),
            (0, 2, "Первый", 5),
            (1, 3, "Третий", 8),
        ]
        .into_iter()
        .map(|(from, to, method, line)| Edge {
            from_module: Some(modules[from].key.clone()),
            file: modules[from].path.clone(),
            line,
            method_line: line,
            to: Target::Internal {
                module: modules[to].key.clone(),
                method: method.into(),
            },
            ..Default::default()
        })
        .collect(),
        modules,
        ..Default::default()
    };
    let report = bsla_graph::components::report(&snapshot);
    assert_eq!(
        report
            .edges
            .iter()
            .map(|e| (
                &*e.from.0,
                &*e.to.0,
                e.sites,
                e.interface_methods,
                e.used_methods,
                e.interface_modules,
                e.used_modules
            ))
            .collect::<Vec<_>>(),
        [("П:А", "П:Б", 3, 4, 2, 2, 1), ("П:В", "П:Б", 1, 4, 1, 2, 1)]
    );
    let mut reordered = snapshot;
    reordered.modules.reverse();
    reordered.edges.reverse();
    reordered.subsystems.reverse();
    assert_eq!(bsla_graph::components::report(&reordered), report);
}
