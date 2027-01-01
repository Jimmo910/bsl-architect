use super::*;
pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    let section = "external";
    for (field, value) in reader.table(section, value)? {
        let key = format!("{section}.{field}");
        macro_rules! set {
            ($target:expr) => {
                assign!(reader, &key, value, $target)
            };
        }
        match field.as_str() {
            "modules" => set!(settings.external.modules),
            _ => return Err(reader.error(&key, "unknown key")),
        }
    }
    Ok(())
}
