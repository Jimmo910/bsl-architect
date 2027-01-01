//! Parse named groups and four types of contracts.
use super::*;
use std::collections::BTreeSet;

fn validate_record(reader: &Reader, section: &str, key: &str, record: &Value) -> Result<(), SettingsError> {
    let fields: &[(&str, bool, bool)] = match section {
        "groups" => &[
            ("name", true, true),
            ("modules", false, false),
            ("subsystems", false, false),
        ],
        "layers" => &[("name", true, true), ("order", false, true)],
        "forbidden" => &[("name", true, true), ("from", true, true), ("to", true, true)],
        "independent" => &[("name", true, true), ("groups", false, true)],
        "only_through" => &[
            ("name", true, true),
            ("group", true, true),
            ("modules", false, true),
        ],
        _ => return Err(reader.error(key, "unknown section")),
    };
    let table = reader.table(key, record)?;
    for (field, value) in table {
        let key = format!("{key}.{field}");
        let Some((_, string, _)) = fields.iter().find(|(name, _, _)| name == field) else {
            return Err(reader.error(&key, "unknown key"));
        };
        if *string {
            let _: String = decode!(reader, &key, value, "expected a string");
        } else {
            let _: Vec<String> = decode!(reader, &key, value, "expected a list of strings");
        }
    }
    for (field, _, required) in fields {
        if *required && !table.contains_key(*field) {
            return Err(reader.error(&format!("{key}.{field}"), "required key missing"));
        }
    }
    Ok(())
}

pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    let table = reader.table("architecture", value)?;
    let mut decoded = ArchitectureSettings::default();
    for (section, value) in table {
        let key = format!("architecture.{section}");
        if !matches!(
            section.as_str(),
            "groups" | "layers" | "forbidden" | "independent" | "only_through"
        ) {
            return Err(reader.error(&key, "unknown section"));
        }
        let records = value
            .as_array()
            .ok_or_else(|| reader.error(&key, "expected a list of records"))?;
        for (index, record) in records.iter().enumerate() {
            let record_key = format!(
                "{key}[{index}]{}",
                record
                    .get("name")
                    .and_then(Value::as_str)
                    .map_or(String::new(), |name| format!(" \"{name}\""))
            );
            validate_record(reader, section, &record_key, record)?;
            macro_rules! record {
                ($field:ident) => {
                    decoded.$field.push(
                        record
                            .clone()
                            .try_into()
                            .map_err(|e: toml::de::Error| reader.error(&record_key, e.to_string()))?,
                    )
                };
            }
            match section.as_str() {
                "groups" => {
                    // Expand the short TOML form only while reading configuration.
                    let mut record = record.clone();
                    if let Some(table) = record.as_table_mut() {
                        for field in ["modules", "subsystems"] {
                            table.entry(field).or_insert_with(|| Value::Array(Vec::new()));
                        }
                    }
                    decoded.groups.push(
                        record
                            .try_into()
                            .map_err(|e: toml::de::Error| reader.error(&record_key, e.to_string()))?,
                    );
                }
                "layers" => record!(layers),
                "forbidden" => record!(forbidden),
                "independent" => record!(independent),
                "only_through" => record!(only_through),
                _ => return Err(reader.error(&key, "unknown section")),
            }
        }
    }
    let mut groups = BTreeSet::new();
    for group in &decoded.groups {
        if group.name.trim().is_empty() || !groups.insert(name::fold(&group.name)) {
            return Err(reader.error(
                "architecture.groups",
                format!("empty or duplicate name \"{}\"", group.name),
            ));
        }
    }
    let mut names = BTreeSet::new();
    let mut check = |section: &str, record: &str, references: Vec<&str>| -> Result<(), SettingsError> {
        let key = format!("architecture.{section} \"{record}\"");
        if record.trim().is_empty() || !names.insert(name::fold(record)) {
            return Err(reader.error(&key, "empty or duplicate contract name"));
        }
        let mut seen = BTreeSet::new();
        for group in references {
            if !groups.contains(&name::fold(group)) {
                return Err(reader.error(&key, format!("unknown group \"{group}\"")));
            }
            if matches!(section, "layers" | "independent") && !seen.insert(name::fold(group)) {
                return Err(reader.error(&key, format!("duplicate group \"{group}\"")));
            }
        }
        Ok(())
    };
    for c in &decoded.layers {
        check("layers", &c.name, c.order.iter().map(String::as_str).collect())?;
        if c.order.len() < 2 {
            return Err(reader.error(
                &format!("architecture.layers \"{}\"", c.name),
                "at least two groups required",
            ));
        }
    }
    for c in &decoded.forbidden {
        check("forbidden", &c.name, vec![&c.from, &c.to])?;
    }
    for c in &decoded.independent {
        check(
            "independent",
            &c.name,
            c.groups.iter().map(String::as_str).collect(),
        )?;
        if c.groups.len() < 2 {
            return Err(reader.error(
                &format!("architecture.independent \"{}\"", c.name),
                "at least two groups required",
            ));
        }
    }
    for c in &decoded.only_through {
        check("only_through", &c.name, vec![&c.group])?;
    }
    if decoded != ArchitectureSettings::default() {
        reader.deviations.push(Deviation {
            key: "architecture".into(),
            default: compact(
                &Value::try_from(ArchitectureSettings::default())
                    .map_err(|e| reader.error("architecture", e.to_string()))?,
            ),
            value: compact(
                &Value::try_from(&decoded).map_err(|e| reader.error("architecture", e.to_string()))?,
            ),
        });
    }
    settings.architecture = decoded;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::parse;
    #[test]
    fn duplicate_base_architecture_keys_are_skipped_but_lsp_errors_are_not() {
        let base =
            "[lsp]\npipeline=1\n[[architecture.forbidden]]\nname='Запрет'\nfrom='А'\nfrom='Б'\nto='В'\n";
        assert!(parse(base, "base.toml".into()).is_err());
        let loaded = super::super::parse_settings(base, "base.toml".into(), true, None).unwrap();
        assert_eq!(
            loaded.settings.architecture,
            bsla_core::ArchitectureSettings::default()
        );
        assert_eq!(loaded.settings.lsp.pipeline, 1);
        let error = super::super::parse_settings(
            &base.replace("pipeline=1", "pipeline=1\npipeline=2"),
            "base.toml".into(),
            true,
            None,
        )
        .unwrap_err();
        assert_eq!(error.key, "<TOML>");
        assert!(error.reason.contains("duplicate key"), "{error}");
    }

    #[test]
    fn invalid_base_contracts_are_skipped_before_decoding() {
        let _head = parse("[[architecture.groups]]\nname='Данные'\nmodules=['Данные']\n[[architecture.forbidden]]\nname='Запрет'\nfrom='Данные'\nto='Данные'", "head.toml".into()).unwrap();
        let base = "[projects]\ntest_masks=['Проверки']\n[lsp]\npipeline=1\n[[architecture.forbidden]]\nname='Запрет'\nfrom='Данные'\nto='Даные'";
        assert!(parse(base, "base.toml".into()).is_err());
        let result = super::super::parse_settings(base, "base.toml".into(), true, None).unwrap();
        assert_eq!(
            result.settings.architecture,
            bsla_core::ArchitectureSettings::default()
        );
        assert_eq!(result.settings.projects.test_masks, ["Проверки"]);
        assert_eq!(result.settings.lsp.pipeline, 1);
        let error = super::super::parse_settings(
            &base.replace("pipeline=1", "pipeline=0"),
            "base.toml".into(),
            true,
            None,
        )
        .unwrap_err();
        assert_eq!(error.key, "lsp.pipeline");
    }
    #[test]
    fn structural_errors_identify_only_the_bad_record_and_field() {
        let text = "[[architecture.groups]]\nname='А'\nmodules=['А']\n[[architecture.forbidden]]\nname='Верная'\nfrom='А'\nto='А'\n[[architecture.forbidden]]\nname='Ошибочная'\nfrom='А'\n";
        let error = parse(text, "rules.toml".into()).unwrap_err();
        assert_eq!(error.key, "architecture.forbidden[1] \"Ошибочная\".to");
        assert_eq!(error.reason, "required key missing");
        assert!(!error.to_string().contains("Верная"), "{error}");
        let error = parse(&text.replace("name='Ошибочная'\n", ""), "rules.toml".into()).unwrap_err();
        assert_eq!(error.key, "architecture.forbidden[1].name");
        assert_eq!(error.reason, "required key missing");
    }
    #[test]
    fn names_references_and_shapes_are_validated_with_record_names() {
        let groups = "[[architecture.groups]]\nname='А'\nmodules=['А']\n[[architecture.groups]]\nname='Б'\nmodules=['Б']\n";
        for (tail, name) in [
            ("[[architecture.groups]]\nname='а'", "а"),
            ("[[architecture.layers]]\nname='Слои'\norder=['А','Нет']", "Слои"),
            (
                "[[architecture.forbidden]]\nname='Запрет'\nfrom='Нет'\nto='Б'",
                "Запрет",
            ),
            (
                "[[architecture.independent]]\nname='Раздел'\ngroups=['А','Нет']",
                "Раздел",
            ),
            (
                "[[architecture.only_through]]\nname='Вход'\ngroup='Нет'\nmodules=['А']",
                "Вход",
            ),
            (
                "[[architecture.layers]]\nname='Слои'\norder=['А','Б']\n[[architecture.independent]]\nname='Слои'\ngroups=['А','Б']",
                "Слои",
            ),
            (
                "[[architecture.only_through]]\nname='Вход'\ngroup='А'\nmodules=1",
                "Вход",
            ),
            ("[[architecture.layers]]\nname='Слои'\norder=['А','А']", "Слои"),
            ("[[architecture.forbidden]]\nname='Запрет'\nfrom='А'", "Запрет"),
            (
                "[[architecture.forbidden]]\nname='Запрет'\nfrom='А'\nto='Б'\nextra=true",
                "Запрет",
            ),
        ] {
            let error = parse(&format!("{groups}{tail}"), "rules.toml".into()).unwrap_err();
            assert!(error.to_string().contains(name), "{error}");
        }
        let private = parse(&format!("{groups}[[architecture.only_through]]\nname='Закрытая'\ngroup='А'\nmodules=[]\n[[architecture.forbidden]]\nname='Внутри'\nfrom='А'\nto='А'"), "rules.toml".into()).unwrap();
        assert_eq!(
            private.settings.architecture.only_through[0].modules,
            Vec::<String>::new()
        );
        assert_eq!(private.settings.architecture.forbidden[0].from, "А");
        let valid = format!(
            "{groups}[[architecture.layers]]\nname='Слои'\norder=['А','Б']\n[[architecture.forbidden]]\nname='Запрет'\nfrom='А'\nto='Б'\n[[architecture.independent]]\nname='Раздел'\ngroups=['А','Б']\n[[architecture.only_through]]\nname='Вход'\ngroup='А'\nmodules=['А']"
        );
        let loaded = parse(&valid, "rules.toml".into()).unwrap();
        assert_eq!(loaded.settings.architecture.layers[0].order, ["А", "Б"]);
        assert_eq!(loaded.deviations.len(), 1);
        assert_eq!(loaded.deviations[0].key, "architecture");
        assert!(loaded.deviations[0].value.contains("Запрет"));
        assert_eq!(
            parse("[architecture]", "rules.toml".into()).unwrap().deviations,
            []
        );
    }
}
