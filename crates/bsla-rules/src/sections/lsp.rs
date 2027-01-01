use super::*;
pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    let section = "lsp";
    for (field, value) in reader.table(section, value)? {
        let key = format!("{section}.{field}");
        macro_rules! set {
            ($target:expr) => {
                assign!(reader, &key, value, $target)
            };
        }
        match field.as_str() {
            "jvm_args" => set!(settings.lsp.jvm_args),
            "startup_timeout_s" => set!(settings.lsp.startup_timeout_s),
            "request_timeout_s" => set!(settings.lsp.request_timeout_s),
            "pipeline" => {
                set!(settings.lsp.pipeline);
                if settings.lsp.pipeline == 0 {
                    return Err(reader.error("lsp.pipeline", "expected a positive number"));
                }
            }
            "max_passes" => set!(settings.lsp.max_passes),
            _ => return Err(reader.error(&key, "unknown key")),
        }
    }
    Ok(())
}
