use super::*;
pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    let section = "by_name";
    for (field, value) in reader.table(section, value)? {
        let key = format!("{section}.{field}");
        macro_rules! set {
            ($target:expr) => {
                assign!(reader, &key, value, $target)
            };
        }
        match field.as_str() {
            "functions" => {
                reader.array_fields(&key, value, &[("function", true), ("argument", false)])?;
                set!(settings.by_name.functions);
            }
            "properties" => set!(settings.by_name.properties),
            "any_literal" => set!(settings.by_name.any_literal),
            _ => return Err(reader.error(&key, "unknown key")),
        }
    }
    Ok(())
}
