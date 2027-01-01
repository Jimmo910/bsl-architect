use super::*;
pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    reader.array_fields(
        "topics",
        value,
        &[("name", true), ("modules", false), ("methods", false)],
    )?;
    assign!(reader, "topics", value, settings.topics);
    Ok(())
}
