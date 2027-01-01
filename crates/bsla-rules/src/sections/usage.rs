use super::*;

pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    for (field, value) in reader.table("usage", value)? {
        let key = format!("usage.{field}");
        match field.as_str() {
            "min_exports" => assign!(reader, &key, value, settings.usage.min_exports),
            "min_callers" => assign!(reader, &key, value, settings.usage.min_callers),
            "exclude" => assign!(reader, &key, value, settings.usage.exclude),
            _ => return Err(reader.error(&key, "unknown key")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn signal_settings_decode_defaults_deviations_and_reject_invalid_values() {
        let parsed = crate::load::parse("[usage]\nmin_exports=5\nmin_callers=2\nexclude=['*Константы*']\n[thresholds]\nsdp_gap=0.25\ngod_lines=1200\ngod_exports=25\ngod_cohesion=6\ngod_ce=7", "bsl-architect.toml".into()).unwrap();
        assert_eq!(
            (
                parsed.settings.usage.min_exports,
                parsed.settings.usage.min_callers,
                parsed.settings.usage.exclude
            ),
            (5, 2, vec!["*Константы*".into()])
        );
        let t = parsed.settings.thresholds;
        assert_eq!(
            (t.sdp_gap, t.god_lines, t.god_exports, t.god_cohesion, t.god_ce),
            (0.25, 1200, 25, 6, 7)
        );
        assert_eq!(
            parsed
                .deviations
                .iter()
                .map(|d| d.key.as_str())
                .collect::<Vec<_>>(),
            vec![
                "thresholds.god_ce",
                "thresholds.god_cohesion",
                "thresholds.god_exports",
                "thresholds.god_lines",
                "thresholds.sdp_gap",
                "usage.exclude",
                "usage.min_callers",
                "usage.min_exports"
            ]
        );
        assert_eq!(crate::load::parse("[usage]\nmin_exports=8\nmin_callers=3\nexclude=[]\n[thresholds]\nsdp_gap=0.1\ngod_lines=1000\ngod_exports=20\ngod_cohesion=5\ngod_ce=4", "bsl-architect.toml".into()).unwrap().deviations,vec![]);
        for (text, key) in [
            ("[usage]\nunknown=1", "usage.unknown"),
            ("[usage]\nmin_callers=-1", "usage.min_callers"),
            ("[usage]\nexclude=1", "usage.exclude"),
            ("[thresholds]\nsdp_gap=-0.1", "thresholds.sdp_gap"),
            ("[thresholds]\nsdp_gap=1.1", "thresholds.sdp_gap"),
            ("[thresholds]\nsdp_gap=nan", "thresholds.sdp_gap"),
            ("[thresholds]\nsdp_gap='0.1'", "thresholds.sdp_gap"),
            ("[thresholds]\ngod_lines=-1", "thresholds.god_lines"),
        ] {
            assert_eq!(
                crate::load::parse(text, "bsl-architect.toml".into())
                    .unwrap_err()
                    .key,
                key
            );
        }
    }
}
