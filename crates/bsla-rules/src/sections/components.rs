use super::*;
pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    for (field, value) in reader.table("components", value)? {
        let key = format!("components.{field}");
        macro_rules! fields {($($name:ident),*)=>{match field.as_str() {$(stringify!($name)=>assign!(reader,&key,value,settings.components.$name),)* _=>return Err(reader.error(&key,"unknown key")),}};}
        fields!(
            shared_data_max_users,
            min_objects,
            min_group,
            cohesive_share,
            dump_share,
            interface_only,
            suggest_min_objects,
            suggest_min_shared_callers,
            suggest_min_sites,
            suggest_min_share,
            suggest_covered_share,
            ignore_suggestions,
            generic_stems,
            hint_min_sites,
            exempt,
            container_is_placement
        );
        if matches!(
            field.as_str(),
            "cohesive_share" | "dump_share" | "suggest_min_share" | "suggest_covered_share"
        ) {
            let number = value
                .as_float()
                .or_else(|| value.as_integer().map(|n| n as f64))
                .unwrap_or(f64::NAN);
            if !number.is_finite() || !(0.0..=1.0).contains(&number) {
                return Err(reader.error(&key, "expected a fraction between 0 and 1"));
            }
        }
        if matches!(
            field.as_str(),
            "min_objects" | "min_group" | "suggest_min_objects"
        ) && value.as_integer().is_some_and(|n| n < 2)
        {
            return Err(reader.error(&key, "expected an integer of at least 2"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn component_settings_validate_types_ranges_unknown_keys_and_deviations() {
        let loaded=crate::load::parse("[components]\nshared_data_max_users=3\ndump_share=0.5\nexempt=['*Тест*']\ncontainer_is_placement=true", "bsl-architect.toml".into()).unwrap();
        assert_eq!(
            (
                loaded.settings.components.shared_data_max_users,
                loaded.settings.components.dump_share,
                loaded.settings.components.container_is_placement
            ),
            (3, 0.5, true)
        );
        assert_eq!(
            loaded
                .deviations
                .iter()
                .map(|d| d.key.as_str())
                .collect::<Vec<_>>(),
            [
                "components.container_is_placement",
                "components.dump_share",
                "components.exempt",
                "components.shared_data_max_users"
            ]
        );
        for (assignment, key) in [
            ("unknown=1", "unknown"),
            ("min_objects=-1", "min_objects"),
            ("min_group=1", "min_group"),
            ("dump_share=nan", "dump_share"),
            ("cohesive_share=1.01", "cohesive_share"),
            ("suggest_min_share=-0.1", "suggest_min_share"),
            ("exempt=1", "exempt"),
            ("container_is_placement='yes'", "container_is_placement"),
        ] {
            assert_eq!(
                crate::load::parse(&format!("[components]\n{assignment}"), "bsl-architect.toml".into())
                    .unwrap_err()
                    .key,
                format!("components.{key}")
            );
        }
    }
}

#[cfg(test)]
mod generic_tests {
    #[test]
    fn generic_stems_are_replaced_including_empty_and_reported_as_deviation() {
        for value in ["[]", "['Чужое']"] {
            let loaded = crate::load::parse(
                &format!("[components]\ngeneric_stems={value}"),
                "bsl-architect.toml".into(),
            )
            .unwrap();
            let wanted = if value == "[]" {
                vec![]
            } else {
                vec!["Чужое".to_owned()]
            };
            assert_eq!(loaded.settings.components.generic_stems, wanted);
            assert_eq!(
                loaded
                    .deviations
                    .iter()
                    .map(|d| d.key.as_str())
                    .collect::<Vec<_>>(),
                ["components.generic_stems"]
            );
        }
        assert_eq!(
            crate::load::parse("[components]\ngeneric_stems=3", "bsl-architect.toml".into())
                .unwrap_err()
                .key,
            "components.generic_stems"
        );
    }
}
