//! Parse history source settings.
use super::{Expected, Reader, SettingsError, compact};
use bsla_core::{Deviation, Settings};
use toml::Value;

pub(super) fn parse(
    reader: &mut Reader,
    value: &Value,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    let settings = &mut settings.history;
    for (field, value) in reader.table("history", value)? {
        let key = format!("history.{field}");
        match field.as_str() {
            "coupling_min_shared" => assign!(reader, &key, value, settings.coupling_min_shared),
            "coupling_min_degree" => assign!(
                reader,
                &key,
                value,
                settings.coupling_min_degree,
                "expected a floating-point number"
            ),
            "coupling_same_family" => assign!(reader, &key, value, settings.coupling_same_family),
            "wide_commit_objects" => assign!(reader, &key, value, settings.wide_commit_objects),
            "hotspot_min_commits" => assign!(reader, &key, value, settings.hotspot_min_commits),
            "hotspot_min_lines" => assign!(reader, &key, value, settings.hotspot_min_lines),
            "pain_min_callers" => assign!(reader, &key, value, settings.pain_min_callers),
            "pain_min_commits" => assign!(reader, &key, value, settings.pain_min_commits),
            "enabled" => assign!(reader, &key, value, settings.enabled),
            "months" => assign!(reader, &key, value, settings.months),
            "max_files_per_commit" => assign!(reader, &key, value, settings.max_files_per_commit),
            "max_objects_per_commit" => assign!(reader, &key, value, settings.max_objects_per_commit),
            "task_digits_min" => assign!(reader, &key, value, settings.task_digits_min),
            "task_digits_max" => assign!(reader, &key, value, settings.task_digits_max),
            _ => return Err(reader.error(&key, "unknown key")),
        }
    }
    if !settings.coupling_min_degree.is_finite() || !(0.0..=1.0).contains(&settings.coupling_min_degree) {
        return Err(reader.error("history.coupling_min_degree", "expected a number between 0 and 1"));
    }
    if settings.task_digits_min == 0 || settings.task_digits_min > settings.task_digits_max {
        return Err(reader.error(
            "history.task_digits_min",
            "expected 1 <= task_digits_min <= task_digits_max",
        ));
    }
    if settings.months > 119987 {
        return Err(reader.error("history.months", "window exceeds calendar range 0001-9999"));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::parse;
    use bsla_core::HistorySettings;

    #[test]
    fn history_settings_defaults_overrides_and_deviations() {
        let defaults = parse("[history]\n", "rules.toml".into()).unwrap();
        assert_eq!(defaults.settings.history, HistorySettings::default());
        assert_eq!(defaults.deviations, vec![]);
        let loaded = parse("[history]\nenabled=false\nmonths=6\nmax_files_per_commit=12\nmax_objects_per_commit=3\ntask_digits_min=7\ntask_digits_max=9\n", "rules.toml".into()).unwrap();
        assert_eq!(
            loaded.settings.history,
            HistorySettings {
                enabled: false,
                months: 6,
                max_files_per_commit: 12,
                max_objects_per_commit: 3,
                task_digits_min: 7,
                task_digits_max: 9,
                ..Default::default()
            }
        );
        assert_eq!(
            loaded
                .deviations
                .iter()
                .map(|d| (d.key.as_str(), d.default.as_str(), d.value.as_str()))
                .collect::<Vec<_>>(),
            [
                ("history.enabled", "true", "false"),
                ("history.max_files_per_commit", "50", "12"),
                ("history.max_objects_per_commit", "20", "3"),
                ("history.months", "12", "6"),
                ("history.task_digits_max", "6", "9"),
                ("history.task_digits_min", "4", "7"),
            ]
        );
    }

    #[test]
    fn invalid_history_keys_types_and_digit_ranges_have_english_errors() {
        for (text, key, reason) in [
            ("history=[]", "history", "expected a TOML section"),
            ("[history]\nunknown=1", "history.unknown", "unknown key"),
            (
                "[history]\nmonths=-1",
                "history.months",
                "expected an integer from 0 to 4294967295",
            ),
            (
                "[history]\nenabled=1",
                "history.enabled",
                "expected a boolean (true or false)",
            ),
            (
                "[history]\ntask_digits_min=0",
                "history.task_digits_min",
                "expected 1 <= task_digits_min <= task_digits_max",
            ),
            (
                "[history]\ntask_digits_min=7",
                "history.task_digits_min",
                "expected 1 <= task_digits_min <= task_digits_max",
            ),
            (
                "[history]\nmonths=4294967295",
                "history.months",
                "window exceeds calendar range 0001-9999",
            ),
        ] {
            let error = parse(text, "rules.toml".into()).unwrap_err();
            assert_eq!((error.key.as_str(), error.reason.as_str()), (key, reason));
        }
    }
}

#[cfg(test)]
mod signal_tests {
    use super::super::parse;
    #[test]
    fn history_and_sdp_keep_their_numeric_type_error_messages() {
        for (text, key, reason) in [
            (
                "[history]\ncoupling_min_degree=\"error\"",
                "history.coupling_min_degree",
                "expected a floating-point number",
            ),
            (
                "[thresholds]\nsdp_gap=\"error\"",
                "thresholds.sdp_gap",
                "expected a number between 0 and 1",
            ),
        ] {
            let error = parse(text, "rules.toml".into()).unwrap_err();
            assert_eq!((error.key.as_str(), error.reason.as_str()), (key, reason));
        }
    }

    #[test]
    fn all_signal_thresholds_are_configurable_and_validated() {
        let loaded=parse("[history]\ncoupling_min_shared=6\ncoupling_min_degree=0.75\ncoupling_same_family=true\nwide_commit_objects=6\nhotspot_min_commits=41\nhotspot_min_lines=1001\npain_min_callers=11\npain_min_commits=11\n", "rules.toml".into()).unwrap();
        let h = &loaded.settings.history;
        assert_eq!(
            (
                h.coupling_min_shared,
                h.coupling_min_degree,
                h.coupling_same_family,
                h.wide_commit_objects,
                h.hotspot_min_commits,
                h.hotspot_min_lines,
                h.pain_min_callers,
                h.pain_min_commits
            ),
            (6, 0.75, true, 6, 41, 1001, 11, 11)
        );
        assert_eq!(
            loaded
                .deviations
                .iter()
                .map(|d| d.key.as_str())
                .collect::<Vec<_>>(),
            vec![
                "history.coupling_min_degree",
                "history.coupling_min_shared",
                "history.coupling_same_family",
                "history.hotspot_min_commits",
                "history.hotspot_min_lines",
                "history.pain_min_callers",
                "history.pain_min_commits",
                "history.wide_commit_objects"
            ]
        );
        for value in ["-0.1", "1.1", "nan", "inf"] {
            let error = parse(
                &format!("[history]\ncoupling_min_degree={value}"),
                "rules.toml".into(),
            )
            .unwrap_err();
            assert_eq!(error.key, "history.coupling_min_degree");
            assert_eq!(error.reason, "expected a number between 0 and 1");
        }
        for value in ["0.0", "1.0"] {
            assert_eq!(
                parse(
                    &format!("[history]\ncoupling_min_degree={value}"),
                    "rules.toml".into()
                )
                .unwrap()
                .settings
                .history
                .coupling_min_degree,
                value.parse::<f64>().unwrap()
            );
        }
        assert_eq!(
            parse("[history]\nwide_commit_objects=-1", "rules.toml".into())
                .unwrap_err()
                .key,
            "history.wide_commit_objects"
        );
    }
}
