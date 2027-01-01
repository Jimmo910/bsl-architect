#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]
use bsla_core::{Belonging, Settings, fs};

#[test]
fn xml_nested_subsystems_keep_distinct_object_keys_and_belonging() {
    let root = tempfile::tempdir().unwrap();
    let put = |path: &str, text: &str| fs::write_text(root.path().join(path), text).unwrap();
    put(
        "П/src/Configuration/Configuration.mdo",
        "<Configuration uuid=\"p\"><name>П</name><subsystems>Subsystem.Раздел</subsystems></Configuration>",
    );
    put(
        "П/src/Subsystems/Раздел.xml",
        "<MetaDataObject><Subsystem uuid=\"parent\"><Properties><Name>Раздел</Name></Properties><ChildObjects><Subsystem>Раздел</Subsystem></ChildObjects></Subsystem></MetaDataObject>",
    );
    put(
        "П/src/Subsystems/Раздел/Subsystems/Раздел.xml",
        "<MetaDataObject><Subsystem uuid=\"child\"><Properties><Name>Раздел</Name><ObjectBelonging>Adopted</ObjectBelonging></Properties></Subsystem></MetaDataObject>",
    );
    let model = bsla_model::load(root.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model
            .objects
            .iter()
            .filter(|o| o.kind.starts_with("Subsystem"))
            .map(|o| (o.kind.as_str(), o.name.as_str(), o.uuid.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Subsystem", "Раздел", "parent"),
            ("Subsystem.Раздел/Subsystem", "Раздел", "child")
        ]
    );
    let owners = model.object_belongings();
    assert_eq!(owners["П:Subsystem.Раздел"], Belonging::Own);
    assert_eq!(owners["П:Subsystem.Раздел/Subsystem.Раздел"], Belonging::Adopted);
}

#[test]
fn xml_extension_case_preserves_parent_and_child() {
    let root = tempfile::tempdir().unwrap();
    let put = |path: &str, text: &str| fs::write_text(root.path().join(path), text).unwrap();
    put(
        "П/src/Configuration/Configuration.mdo",
        "<Configuration uuid=\"p\"><name>П</name><subsystems>Subsystem.Родитель</subsystems></Configuration>",
    );
    put(
        "П/src/Subsystems/Родитель.XML",
        "<MetaDataObject><Subsystem uuid=\"parent\"><Properties><Name>Родитель</Name></Properties><ChildObjects><Subsystem>Лист</Subsystem></ChildObjects></Subsystem></MetaDataObject>",
    );
    put(
        "П/src/Subsystems/Родитель/Subsystems/Лист.Xml",
        "<MetaDataObject><Subsystem uuid=\"child\"><Properties><Name>Лист</Name></Properties></Subsystem></MetaDataObject>",
    );
    let model = bsla_model::load(root.path(), &Settings::default());
    assert_eq!(model.unparsed, []);
    assert_eq!(
        model
            .subsystems
            .iter()
            .map(|s| (s.path.as_str(), s.parent.as_deref(), s.uuid.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Родитель", None, "parent"),
            ("Родитель/Лист", Some("Родитель"), "child")
        ]
    );
}
