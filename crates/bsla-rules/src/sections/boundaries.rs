use super::*;

pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    for (field, value) in reader.table("boundaries", value)? {
        let key = format!("boundaries.{field}");
        match field.as_str() {
            "internal_modules" => assign!(reader, &key, value, settings.boundaries.internal_modules),
            "allowed" => assign!(reader, &key, value, settings.boundaries.allowed),
            _ => return Err(reader.error(&key, "unknown key")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_replace_defaults_and_deviations_are_explicit() {
        let loaded = crate::load::parse(
            "[boundaries]\ninternal_modules = ['X*']\nallowed = ['X.Получить', 'Y*']\n",
            "bsl-architect.toml".into(),
        )
        .unwrap();
        assert_eq!(
            loaded.settings.boundaries,
            BoundariesSettings {
                internal_modules: vec!["X*".into()],
                allowed: vec!["X.Получить".into(), "Y*".into()]
            }
        );
        assert_eq!(
            loaded.deviations,
            vec![
                Deviation {
                    key: "boundaries.allowed".into(),
                    default: "[]".into(),
                    value: "[\"X.Получить\", \"Y*\"]".into()
                },
                Deviation {
                    key: "boundaries.internal_modules".into(),
                    default: "[\"*Служебный*\", \"*Internal*\"]".into(),
                    value: "[\"X*\"]".into()
                },
            ]
        );
        assert_eq!(
            crate::load::parse(
                "[boundaries]\ninternal_modules = ['*Служебный*', '*Internal*']\nallowed = []",
                "cfg".into()
            )
            .unwrap()
            .deviations,
            vec![]
        );
        assert_eq!(
            crate::load::parse("[boundaries]\ninternal_modules = []", "cfg".into())
                .unwrap()
                .settings
                .boundaries
                .internal_modules,
            Vec::<String>::new()
        );
    }

    #[test]
    fn invalid_sections_fields_and_types_are_rejected() {
        for (input, key, reason) in [
            ("boundaries = false", "boundaries", "expected a TOML section"),
            ("[boundaries]\nunknown = []", "boundaries.unknown", "unknown key"),
            (
                "[boundaries]\nallowed = 'X'",
                "boundaries.allowed",
                "expected a list of strings",
            ),
            (
                "[boundaries]\ninternal_modules = [1]",
                "boundaries.internal_modules",
                "expected a list of strings",
            ),
        ] {
            let error = crate::load::parse(input, "cfg".into()).unwrap_err();
            assert_eq!((error.key.as_str(), error.reason.as_str()), (key, reason));
        }
    }
}
