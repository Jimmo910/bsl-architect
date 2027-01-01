//! List objects without hints together first.
//! Then give each object with a hint its own entry.
use super::*;

const LEAD: &str = "no clear candidate. Choose a subsystem based on the purpose of the object: ";

fn bare(name: &str) -> UnplacedObject {
    UnplacedObject {
        object: format!("П:CommonModule.{name}"),
        ..Default::default()
    }
}

fn hinted(name: &str) -> UnplacedObject {
    UnplacedObject {
        hint: Some(PlacementHint {
            target: "П:Цель".into(),
            kind: PlacementHintKind::Existing,
            basis: HintBasis::Name,
            ..Default::default()
        }),
        ..bare(name)
    }
}

fn listing(objects: Vec<UnplacedObject>) -> Vec<String> {
    let mut report = Report::default();
    report.head_metrics.components.unplaced = objects;
    let rows = rows(&report);
    rows.iter()
        .find(|row| row.starts_with("Objects without components:"))
        .map(|row| row.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

#[test]
fn six_hinted_and_three_bare_objects_give_one_bare_record_first_and_the_remainder() {
    // Key order differs from label order. With name::fold, "арбуз" comes first.
    let mut objects: Vec<_> = (1..=6).map(|n| hinted(&format!("Объект{n}"))).collect();
    objects.extend([bare("Бета"), bare("арбуз"), bare("Вега")]);
    objects.sort();
    assert_eq!(
        listing(objects),
        vec![
            "Objects without components:".to_string(),
            format!("- {LEAD}`арбуз`, `Бета`, `Вега`."),
            "- `Объект1`: add to existing subsystem `Цель` (by name).".to_string(),
            "- `Объект2`: add to existing subsystem `Цель` (by name).".to_string(),
            "- `Объект3`: add to existing subsystem `Цель` (by name).".to_string(),
            "- `Объект4`: add to existing subsystem `Цель` (by name).".to_string(),
            "- and 2 more - see the full architecture map".to_string(),
        ]
    );
}

#[test]
fn the_bare_record_names_three_objects_then_the_rest_by_count() {
    let objects: Vec<_> = ["Д", "Г", "В", "Б", "А"].into_iter().map(bare).collect();
    assert_eq!(
        listing(objects),
        vec![
            "Objects without components:".to_string(),
            format!("- {LEAD}`А`, `Б`, `В` and 2 more."),
        ]
    );
}

#[test]
fn without_bare_objects_there_is_no_bare_record_and_hinted_ones_keep_their_order() {
    assert_eq!(
        listing(vec![hinted("Второй"), hinted("Первый")]),
        vec![
            "Objects without components:".to_string(),
            "- `Второй`: add to existing subsystem `Цель` (by name).".to_string(),
            "- `Первый`: add to existing subsystem `Цель` (by name).".to_string(),
        ]
    );
    assert_eq!(listing(vec![]), Vec::<String>::new());
}

#[test]
fn a_single_bare_object_is_named_without_a_remainder() {
    assert_eq!(
        listing(vec![bare("Один")]),
        vec![
            "Objects without components:".to_string(),
            format!("- {LEAD}`Один`."),
        ]
    );
}

#[test]
fn the_bare_record_stays_within_300_characters_and_keeps_a_name_and_the_remainder() {
    let long = |letter: &str| letter.repeat(100);
    let objects = vec![bare(&long("А")), bare(&long("Б")), bare(&long("В"))];
    let lines = listing(objects);
    assert_eq!(lines.len(), 2);
    let record = &lines[1];
    assert!(record.chars().count() <= 300, "{record}");
    assert_eq!(
        record,
        &format!("- {LEAD}`{}`, `{}` and 1 more.", long("А"), long("Б"))
    );
}
