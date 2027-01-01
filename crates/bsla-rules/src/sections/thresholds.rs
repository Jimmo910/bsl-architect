use super::*;
pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    let section = "thresholds";
    for (field, value) in reader.table(section, value)? {
        let key = format!("{section}.{field}");
        macro_rules! set {
            ($target:expr) => {
                assign!(reader, &key, value, $target)
            };
        }
        match field.as_str() {
            "server_calls" => set!(settings.thresholds.server_calls),
            "complexity" => set!(settings.thresholds.complexity),
            "god_lines" => set!(settings.thresholds.god_lines),
            "god_exports" => set!(settings.thresholds.god_exports),
            "god_cohesion" => set!(settings.thresholds.god_cohesion),
            "god_ce" => set!(settings.thresholds.god_ce),
            "sdp_gap" => {
                let gap: f64 = decode!(reader, &key, value, "expected a number between 0 and 1");
                if !gap.is_finite() || !(0.0..=1.0).contains(&gap) {
                    return Err(reader.error(&key, "expected a number between 0 and 1"));
                }
                set!(settings.thresholds.sdp_gap);
            }
            "ce" => set!(settings.thresholds.ce),
            "module_lines" => set!(settings.thresholds.module_lines),
            "topics" => set!(settings.thresholds.topics),
            "test" => {
                for (field, value) in reader.table(&key, value)? {
                    let key = format!("{key}.{field}");
                    match field.as_str() {
                        "ce" => reader.set_override(&key, value, &mut settings.thresholds_test.ce)?,
                        "module_lines" => {
                            reader.set_override(&key, value, &mut settings.thresholds_test.module_lines)?
                        }
                        "topics" => reader.set_override(&key, value, &mut settings.thresholds_test.topics)?,
                        _ => return Err(reader.error(&key, "unknown key")),
                    }
                }
            }
            "cohesion_yellow" => set!(settings.thresholds.cohesion_yellow),
            "cohesion_red" => set!(settings.thresholds.cohesion_red),
            _ => return Err(reader.error(&key, "unknown key")),
        }
    }
    Ok(())
}
