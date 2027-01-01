use super::*;

fn module(project: &str, owner: &str, part: Option<&str>) -> Module {
    Module {
        key: ModuleKey::new(project, owner, part),
        project: project.into(),
        role: if project == "yaxunit" {
            ProjectRole::Test
        } else {
            ProjectRole::Production
        },
        kind: ModuleKind::CommonModule,
        owner: owner.into(),
        part: part.map(str::to_owned),
        name: owner.into(),
        ..Default::default()
    }
}

fn subsystem(path: &str, belonging: Belonging, content: &[&str]) -> Subsystem {
    let (parent, name) = path
        .rsplit_once('/')
        .map_or((None, path), |(parent, name)| (Some(parent.into()), name));
    Subsystem {
        project: "Рабочий".into(),
        path: path.into(),
        name: name.into(),
        parent,
        belonging,
        content: content.iter().map(|s| (*s).into()).collect(),
        in_command_interface: false,
        ..Default::default()
    }
}

fn sample() -> Snapshot {
    let mut modules: Vec<_> = [
        "Общий",
        "Лист",
        "Контейнер",
        "Смешанный",
        "Заимствованный",
        "Вне",
        "Расширение",
    ]
    .iter()
    .map(|name| module("Рабочий", &format!("CommonModule.{name}"), None))
    .collect();
    for part in ["ManagerModule", "ObjectModule", "Form.Основная"] {
        modules.push(module("Рабочий", "Document.Заказ", Some(part)));
    }
    let mut adopted = module("Рабочий", "CommonModule.Типовой", None);
    adopted.belonging = Belonging::Adopted;
    modules.push(adopted);
    modules.push(module("yaxunit", "CommonModule.Проверки", None));
    Snapshot {
        object_belongings: modules
            .iter()
            .map(|m| {
                (
                    format!("{}:{}", m.key.project(), m.key.owner()),
                    m.belonging.clone(),
                )
            })
            .collect(),
        revision: Revision {
            sha: None,
            dirty: false,
            label: String::new(),
        },
        projects: ["Рабочий", "yaxunit"]
            .iter()
            .map(|project| Project {
                name: (*project).into(),
                role: if *project == "yaxunit" {
                    ProjectRole::Test
                } else {
                    ProjectRole::Production
                },
                configuration_name: (*project).into(),
                uuid: String::new(),
                is_extension: true,
                name_prefix: None,
            })
            .collect(),
        modules,
        edges: vec![],
        unresolved: vec![],
        unparsed: vec![],
        discrepancies: vec![],
        unclassified_receivers: 0,
        subsystems: vec![
            subsystem(
                "Корень",
                Belonging::Own,
                &[
                    "CommonModule.Контейнер",
                    "CommonModule.Смешанный",
                    "Document.Заказ",
                ],
            ),
            subsystem(
                "Корень/Первая",
                Belonging::Own,
                &["CommonModule.Общий", "CommonModule.Лист"],
            ),
            subsystem(
                "Корень/Вторая",
                Belonging::Own,
                &["CommonModule.Общий", "Document.Заказ"],
            ),
            subsystem(
                "Базовая",
                Belonging::Adopted,
                &["CommonModule.Смешанный", "CommonModule.Заимствованный"],
            ),
            subsystem("Пустая", Belonging::Own, &[]),
            subsystem("Расширение", Belonging::Own, &["CommonModule.Расширение"]),
        ],
    }
}

fn placed(
    object: &str,
    components: &[&str],
    containers: &[&str],
    adopted: &[&str],
    placement: Placement,
) -> ObjectPlacement {
    ObjectPlacement {
        object: format!("Рабочий:{object}"),
        components: components
            .iter()
            .map(|s| ComponentKey::new("Рабочий", s))
            .collect(),
        containers: containers
            .iter()
            .map(|s| ComponentKey::new("Рабочий", s))
            .collect(),
        adopted: adopted.iter().map(|s| (*s).into()).collect(),
        placement,
    }
}

#[test]
fn nested_component_placement_does_not_inherit_container() {
    assert_eq!(
        object_placement(&sample(), "Рабочий:CommonModule.Лист"),
        placed(
            "CommonModule.Лист",
            &["Корень/Первая"],
            &[],
            &[],
            Placement::Placed
        )
    );
}

#[test]
fn two_components_are_kept_sorted_once() {
    assert_eq!(
        object_placement(&sample(), "Рабочий:CommonModule.Общий"),
        placed(
            "CommonModule.Общий",
            &["Корень/Вторая", "Корень/Первая"],
            &[],
            &[],
            Placement::Placed
        )
    );
}

#[test]
fn direct_container_only_object() {
    assert_eq!(
        object_placement(&sample(), "Рабочий:CommonModule.Контейнер"),
        placed(
            "CommonModule.Контейнер",
            &[],
            &["Корень"],
            &[],
            Placement::ContainerOnly
        )
    );
    assert_eq!(
        object_containers(&sample(), "Рабочий:CommonModule.Контейнер"),
        [ComponentKey::new("Рабочий", "Корень")]
    );
}

#[test]
fn container_takes_priority_over_adopted() {
    assert_eq!(
        object_placement(&sample(), "Рабочий:CommonModule.Смешанный"),
        placed(
            "CommonModule.Смешанный",
            &[],
            &["Корень"],
            &["Базовая"],
            Placement::ContainerOnly
        )
    );
}

#[test]
fn adopted_only_object() {
    assert_eq!(
        object_placement(&sample(), "Рабочий:CommonModule.Заимствованный"),
        placed(
            "CommonModule.Заимствованный",
            &[],
            &[],
            &["Базовая"],
            Placement::AdoptedOnly
        )
    );
}

#[test]
fn object_outside_subsystems() {
    assert_eq!(
        object_placement(&sample(), "Рабочий:CommonModule.Вне"),
        placed("CommonModule.Вне", &[], &[], &[], Placement::None)
    );
    assert_eq!(
        object_placement(&sample(), "invalid key").placement,
        Placement::None
    );
}

#[test]
fn empty_subsystem_counts_as_component() {
    let mut data = sample();
    data.modules.clear();
    data.subsystems = vec![subsystem("Пустая", Belonging::Own, &[])];
    assert_eq!(
        coverage(&data),
        SubsystemCoverage {
            subsystems: 1,
            components: 1,
            ..Default::default()
        }
    );
}

#[test]
fn every_coverage_field_uses_objects_and_modules_separately() {
    assert_eq!(
        coverage(&sample()),
        SubsystemCoverage {
            subsystems: 5,
            components: 4,
            containers: 1,
            objects: 8,
            objects_in_own: 6,
            objects_placed: 4,
            objects_multi: 1,
            objects_container_only: 2,
            objects_adopted_only: 1,
            objects_none: 1,
            modules: 10,
            modules_in_own: 8,
            modules_placed: 6,
            modules_multi: 1,
        }
    );
    let result = placements(&sample());
    assert_eq!(result.len(), 8);
    assert_eq!(
        result
            .iter()
            .filter(|p| p.object == "Рабочий:Document.Заказ")
            .collect::<Vec<_>>(),
        [&placed(
            "Document.Заказ",
            &["Корень/Вторая"],
            &["Корень"],
            &[],
            Placement::Placed
        )]
    );
}

#[test]
fn no_subsystems_means_no_coverage_and_none_for_every_object() {
    let mut data = sample();
    data.subsystems.clear();
    assert_eq!(
        coverage(&data),
        SubsystemCoverage {
            objects: 8,
            objects_none: 8,
            modules: 10,
            ..Default::default()
        }
    );
    assert_eq!(
        placements(&data)
            .iter()
            .map(|p| p.placement.clone())
            .collect::<Vec<_>>(),
        vec![Placement::None; 8]
    );
    assert_eq!(
        coverage(&Snapshot {
            modules: vec![],
            ..data
        }),
        SubsystemCoverage::default()
    );
}

#[test]
fn common_component_excludes_common_container_and_other_projects() {
    let mut data = sample();
    assert_eq!(
        common_components(&data, "Рабочий:CommonModule.Лист", "Рабочий:CommonModule.Общий"),
        [ComponentKey::new("Рабочий", "Корень/Первая")]
    );
    assert!(share_component(
        &data,
        "Рабочий:CommonModule.Лист",
        "Рабочий:CommonModule.Общий"
    ));
    assert!(!share_component(
        &data,
        "Рабочий:CommonModule.Контейнер",
        "Рабочий:CommonModule.Смешанный"
    ));
    assert!(!share_component(
        &data,
        "Рабочий:CommonModule.Вне",
        "Рабочий:CommonModule.Лист"
    ));
    let mut other = subsystem("Корень/Первая", Belonging::Own, &["CommonModule.Лист"]);
    other.project = "yaxunit".into();
    data.subsystems.push(other);
    assert_eq!(
        common_components(&data, "Рабочий:CommonModule.Лист", "yaxunit:CommonModule.Лист"),
        vec![]
    );
    assert_eq!(coverage(&data).subsystems, 5);
}

#[test]
fn adopted_child_does_not_turn_own_leaf_into_container() {
    let mut data = sample();
    data.subsystems = vec![
        subsystem("Лист", Belonging::Own, &["CommonModule.Лист"]),
        subsystem("Лист/Типовой", Belonging::Adopted, &["CommonModule.Лист"]),
    ];
    assert_eq!(
        object_placement(&data, "Рабочий:CommonModule.Лист"),
        placed(
            "CommonModule.Лист",
            &["Лист"],
            &[],
            &["Лист/Типовой"],
            Placement::Placed
        )
    );
    assert_eq!((coverage(&data).components, coverage(&data).containers), (1, 0));
}

#[test]
fn case_unicode_and_input_order_do_not_change_membership() {
    let mut data = sample();
    let expected = report(&data);
    data.subsystems.reverse();
    data.projects.reverse();
    data.modules.reverse();
    for subsystem in &mut data.subsystems {
        subsystem.content.reverse();
    }
    assert_eq!(report(&data), expected);
    data.subsystems = vec![subsystem("Й", Belonging::Own, &["commonmodule.и\u{306}"])];
    data.modules = vec![module("Рабочий", "CommonModule.Й", None)];
    data.object_belongings = BTreeMap::from([("Рабочий:CommonModule.Й".into(), Belonging::Own)]);
    assert_eq!(
        placements(&data),
        [placed("CommonModule.Й", &["Й"], &[], &[], Placement::Placed)]
    );
}

#[test]
fn project_paths_remain_distinct_when_metadata_names_match_without_case() {
    let mut data = sample();
    let mut other = data.projects[0].clone();
    other.name = "рабочий".into();
    data.projects.push(other);
    data.object_belongings
        .insert("рабочий:CommonModule.Лист".into(), Belonging::Own);
    data.modules = vec![
        module("Рабочий", "CommonModule.Лист", None),
        module("рабочий", "CommonModule.Лист", None),
    ];
    assert_eq!(coverage(&data).objects, 2);
    assert_eq!(
        placements(&data),
        [
            placed(
                "CommonModule.Лист",
                &["Корень/Первая"],
                &[],
                &[],
                Placement::Placed
            ),
            ObjectPlacement {
                object: "рабочий:CommonModule.Лист".into(),
                components: vec![],
                containers: vec![],
                adopted: vec![],
                placement: Placement::None
            },
        ]
    );
    let index = ComponentIndex::new(&data);
    assert_eq!(
        index.object_components("Рабочий:commonmodule.лист"),
        [ComponentKey::new("Рабочий", "Корень/Первая")]
    );
    assert_eq!(
        index.object_containers("Рабочий:Document.Заказ"),
        [ComponentKey::new("Рабочий", "Корень")]
    );
    assert!(!index.share_component("Рабочий:CommonModule.Лист", "рабочий:CommonModule.Лист"));
}

#[test]
fn own_form_of_adopted_owner_counts_only_as_module() {
    for (content, covered) in [(&[][..], 0), (&["Document.Типовой"][..], 1)] {
        let mut data = sample();
        data.modules = vec![module("Рабочий", "Document.Типовой", Some("Form.Своя"))];
        data.object_belongings = BTreeMap::from([("Рабочий:Document.Типовой".into(), Belonging::Adopted)]);
        data.subsystems = vec![subsystem("Лист", Belonging::Own, content)];
        assert_eq!(
            report(&data),
            ComponentsReport {
                coverage: SubsystemCoverage {
                    subsystems: 1,
                    components: 1,
                    modules: 1,
                    modules_in_own: covered,
                    modules_placed: covered,
                    ..Default::default()
                },
                placements: vec![],
                components: vec![ComponentMetrics {
                    key: ComponentKey::new("Рабочий", "Лист"),
                    objects: covered,
                    modules: covered,
                    ..Default::default()
                }],
                ..Default::default()
            }
        );
    }
}

#[test]
fn unresolved_content_is_not_indexed_but_declared_objects_without_modules_are() {
    let mut data = sample();
    data.subsystems = vec![subsystem(
        "Лист",
        Belonging::Own,
        &["Document.Нет", "Catalog.БезМодуля"],
    )];
    data.object_belongings
        .insert("Рабочий:Catalog.БезМодуля".into(), Belonging::Own);
    assert_eq!(
        object_placement(&data, "Рабочий:Document.Нет"),
        placed("Document.Нет", &[], &[], &[], Placement::None)
    );
    assert_eq!(
        object_placement(&data, "Рабочий:Catalog.БезМодуля"),
        placed("Catalog.БезМодуля", &["Лист"], &[], &[], Placement::Placed)
    );
    assert_eq!(data.subsystems[0].content, ["Document.Нет", "Catalog.БезМодуля"]);
}
