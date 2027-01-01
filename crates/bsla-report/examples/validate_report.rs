#![forbid(unsafe_code)]
//! Validate saved reports against embedded JSON Schema 2020-12 without analysis or Java.

use bsla_core::{SCHEMA_VERSION, fs};
use serde_json::Value;

fn validate(validator: &jsonschema::Validator, text: &str) -> Result<(), String> {
    let value: Value = serde_json::from_str(text).map_err(|error| format!("Invalid JSON: {error}"))?;
    bsla_report::validate_report_version(&value)?;
    let mut errors: Vec<_> = validator
        .iter_errors(&value)
        .map(|error| format!("{}: {error}", error.instance_path()))
        .collect();
    if errors.is_empty() {
        bsla_report::parse_report(text).map(|_| ())
    } else {
        if let Some(field) = bsla_report::missing_required_report_field(&value) {
            errors.push(format!("Missing required field {field}"));
        }
        Err(errors.join("\n"))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths: Vec<_> = std::env::args_os().skip(1).collect();
    if paths.is_empty() {
        return Err("Specify one or more architecture.json files".into());
    }
    let schema: Value = serde_json::from_str(bsla_report::schema())?;
    let validator = jsonschema::validator_for(&schema)?;
    for path in paths {
        validate(&validator, &fs::read_text(&path)?).map_err(|error| {
            format!(
                "Report {} does not match the schema: {error}",
                fs::display_path(&path)
            )
        })?;
        println!("{}: schema {SCHEMA_VERSION} OK", fs::display_path(path));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;

#[cfg(test)]
mod tests {
    use super::*;
    use bsla_core::ReportMode;

    #[test]
    fn rejects_misaligned_part_users_even_when_json_schema_accepts_the_arrays()
    -> Result<(), Box<dyn std::error::Error>> {
        let schema: Value = serde_json::from_str(bsla_report::schema())?;
        let validator = jsonschema::validator_for(&schema)?;
        let mut report = common::report(ReportMode::Project);
        report
            .head_metrics
            .components
            .components
            .push(bsla_core::ComponentMetrics {
                groups: vec![vec!["А".into()], vec!["Б".into(), "В".into()]],
                group_users: vec![vec![]],
                ..Default::default()
            });
        let text = bsla_report::render_json(&report);
        assert!(validator.is_valid(&serde_json::from_str::<Value>(&text)?));
        let error = validate(&validator, &text)
            .err()
            .ok_or("Accepted inconsistent parts and users")?;
        assert!(
            error.contains("group_users must have the same length as groups"),
            "{error}"
        );
        Ok(())
    }

    #[test]
    fn accepts_each_mode_and_empty_project() -> Result<(), Box<dyn std::error::Error>> {
        let schema: Value = serde_json::from_str(bsla_report::schema())?;
        let validator = jsonschema::validator_for(&schema)?;
        for mode in [ReportMode::Project, ReportMode::Diff, ReportMode::Query] {
            assert_eq!(
                validate(&validator, &bsla_report::render_json(&common::report(mode))),
                Ok(())
            );
        }
        let mut empty = common::report(ReportMode::Project);
        empty.head.modules.clear();
        empty.head.edges.clear();
        assert_eq!(validate(&validator, &bsla_report::render_json(&empty)), Ok(()));
        Ok(())
    }

    #[test]
    fn rejects_invalid_json_missing_fields_and_unknown_schema() -> Result<(), Box<dyn std::error::Error>> {
        let schema: Value = serde_json::from_str(bsla_report::schema())?;
        let validator = jsonschema::validator_for(&schema)?;
        for input in ["{", "{}", "null"] {
            assert!(validate(&validator, input).is_err(), "Accepted {input}");
        }
        let mut report = serde_json::to_value(common::report(ReportMode::Diff))?;
        report["schema_version"] = "2.0.0".into();
        let error = validate(&validator, &report.to_string())
            .err()
            .ok_or("Accepted a different version")?;
        assert_eq!(
            error,
            "Unsupported report schema version: found 2.0.0, expected 1.1.0"
        );
        report["schema_version"] = SCHEMA_VERSION.into();
        report["base"] = Value::Null;
        let error = validate(&validator, &report.to_string())
            .err()
            .ok_or("Accepted diff without base")?;
        assert!(error.contains("/base"), "{error}");
        Ok(())
    }
}
