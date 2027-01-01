use super::*;
pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    let section = "rules";
    for (field, value) in reader.table(section, value)? {
        let key = format!("{section}.{field}");
        macro_rules! set {
            ($target:expr) => {
                assign!(reader, &key, value, $target)
            };
        }
        {
            let Some(level) = settings.rules.get_mut(field) else {
                return Err(reader.error(&key, "unknown rule"));
            };
            let text = value
                .as_str()
                .ok_or_else(|| reader.error(&key, level.expected()))?;
            if !["off", "info", "warn", "block"].contains(&text) {
                return Err(reader.error(
                    &key,
                    format!(
                        "invalid severity {}, expected off, info, warn or block",
                        quoted(text)
                    ),
                ));
            }
            set!(*level);
        }
    }
    Ok(())
}
