#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use bsla_core::*;
use serde_json::{Value, json};

fn validator() -> jsonschema::Validator {
    jsonschema::validator_for(&serde_json::from_str::<Value>(bsla_report::schema()).unwrap()).unwrap()
}

#[test]
fn saved_report_requires_non_null_sections_for_its_mode() {
    let validator = validator();
    for (mode, fields) in [
        (ReportMode::Diff, vec!["base", "base_metrics", "diff"]),
        (ReportMode::Query, vec!["query"]),
    ] {
        let report = common::report(mode);
        let original = serde_json::to_value(&report).unwrap();
        assert!(validator.is_valid(&original));
        assert_eq!(bsla_report::parse_report(&original.to_string()).unwrap(), report);
        for field in fields {
            let mut changed = original.clone();
            changed[field] = Value::Null;
            assert!(!validator.is_valid(&changed), "{field}");
            let error = bsla_report::parse_report(&changed.to_string()).unwrap_err();
            assert!(error.contains(field), "{field}: {error}");
        }
    }
    let project = common::report(ReportMode::Project);
    assert_eq!(
        bsla_report::parse_report(&bsla_report::render_json(&project)).unwrap(),
        project
    );
}

#[test]
fn saved_architecture_groups_require_both_effective_selectors() {
    let validator = validator();
    for (field, other) in [("modules", "subsystems"), ("subsystems", "modules")] {
        let mut original = serde_json::to_value(common::report(ReportMode::Diff)).unwrap();
        original["settings"]["effective"]["architecture"]["groups"] = json!([{
            "name": "Продажи", "modules": ["Продажи*"], "subsystems": ["Продажи"]
        }]);
        original["settings"]["effective"]["architecture"]["groups"][0][other] = json!([]);
        assert!(validator.is_valid(&original));
        assert!(bsla_report::parse_report(&original.to_string()).is_ok());
        let mut changed = original;
        changed["settings"]["effective"]["architecture"]["groups"][0]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(!validator.is_valid(&changed), "schema accepted {field}");
        assert!(
            bsla_report::parse_report(&changed.to_string())
                .unwrap_err()
                .contains(field)
        );
        assert!(
            serde_json::from_value::<Report>(changed)
                .unwrap_err()
                .to_string()
                .contains(field)
        );
    }
}

#[test]
fn tagged_variant_diagnostic_names_only_the_missing_field() {
    let mut value = serde_json::to_value(common::example()).unwrap();
    let detail = &mut value["diff"]["exports_changed"][0]["details"];
    *detail = json!([{"kind": "param_added", "name": "Параметр", "index": 0}]);
    assert!(!validator().is_valid(&value));
    assert_eq!(
        bsla_report::missing_required_report_field(&value),
        Some("optional".into())
    );
    let error = bsla_report::parse_report(&value.to_string()).unwrap_err();
    assert!(error.contains("missing field `optional`"), "{error}");
    value["diff"]["exports_changed"][0]["details"][0]["kind"] = json!("неизвестный_вид");
    assert!(!validator().is_valid(&value));
    assert_eq!(bsla_report::missing_required_report_field(&value), None);
    let error = bsla_report::parse_report(&value.to_string()).unwrap_err();
    assert!(error.contains("неизвестный_вид"), "{error}");
    assert!(!error.contains("missing field"), "{error}");
}
