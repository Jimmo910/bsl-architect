#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use bsla_core::*;
use bsla_report::{render_json, schema};
use common::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

// List core string enums reachable from Report independently of the schema.
const ENUM_TYPES: &[&str] = &[
    "Placement",
    "SuggestionBasis",
    "PlacementHintKind",
    "HintBasis",
    "ProjectRole",
    "Belonging",
    "ModuleKind",
    "MethodKind",
    "Visibility",
    "MethodContext",
    "EdgeKind",
    "CallForm",
    "EdgeSource",
    "UnresolvedKind",
    "DiscrepancyKind",
    "TopicSource",
    "UnusedState",
    "MoveBasis",
    "DeltaRelation",
    "RemovedKind",
    "ExportChangeKind",
    "Compatibility",
    "HookKind",
    "Level",
    "RuleLevel",
    "RunMode",
    "ReportMode",
    "Direction",
];

fn validator() -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(schema()).unwrap();
    assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");
    jsonschema::validator_for(&schema).unwrap()
}

// Derive paths from the schema and observed objects without listing Rust fields.
fn required_paths(
    value: &Value,
    node: &Value,
    root: &Value,
    path: &str,
    schema_path: &str,
    paths: &mut BTreeSet<String>,
    visited: &mut BTreeSet<String>,
) {
    if let Some(reference) = node.get("$ref").and_then(Value::as_str) {
        required_paths(value, resolve(node, root), root, path, reference, paths, visited);
        return;
    }
    if let Some(variants) = node.get("anyOf").or_else(|| node.get("oneOf")) {
        for (index, variant) in variants.as_array().unwrap().iter().enumerate() {
            let definition = resolve(variant, root);
            let matches = if value.is_null() {
                definition["type"] == "null"
            } else {
                definition["type"] != "null"
                    && definition
                        .get("properties")
                        .and_then(Value::as_object)
                        .is_none_or(|fields| {
                            fields.iter().all(|(field, schema)| {
                                value
                                    .get(field)
                                    .is_some_and(|v| schema.get("const").is_none_or(|constant| v == constant))
                            })
                        })
            };
            if matches {
                required_paths(
                    value,
                    variant,
                    root,
                    path,
                    &format!("{schema_path}/variant/{index}"),
                    paths,
                    visited,
                );
                break;
            }
        }
    }
    if let Some(fields) = value.as_object() {
        if let Some(required) = node.get("required").and_then(Value::as_array) {
            for field in required.iter().filter_map(Value::as_str) {
                assert!(fields.contains_key(field), "{path}/{field}");
                if visited.insert(format!("{schema_path}/{field}")) {
                    paths.insert(format!("{path}/{}", field.replace('~', "~0").replace('/', "~1")));
                }
            }
        }
        for (field, child) in fields {
            if let Some(schema) = node.get("properties").and_then(|p| p.get(field)) {
                required_paths(
                    child,
                    schema,
                    root,
                    &format!("{path}/{}", field.replace('~', "~0").replace('/', "~1")),
                    &format!("{schema_path}/properties/{field}"),
                    paths,
                    visited,
                );
            } else if node.get("additionalProperties").is_some_and(Value::is_object) {
                required_paths(
                    child,
                    &node["additionalProperties"],
                    root,
                    &format!("{path}/{field}"),
                    &format!("{schema_path}/additionalProperties"),
                    paths,
                    visited,
                );
            }
        }
    } else if let Some(items) = value.as_array() {
        for (index, child) in items.iter().enumerate() {
            if let Some(schema) = node
                .get("prefixItems")
                .and_then(|p| p.get(index))
                .or_else(|| node.get("items"))
            {
                required_paths(
                    child,
                    schema,
                    root,
                    &format!("{path}/{index}"),
                    &format!("{schema_path}/items"),
                    paths,
                    visited,
                );
            }
        }
    }
}

#[test]
fn every_required_schema_property_is_required_by_typed_reading() {
    let root: Value = serde_json::from_str(schema()).unwrap();
    let references: Value = serde_json::from_str(include_str!("fixtures/reference-reports.json")).unwrap();
    let mut reports: Vec<Value> = references.as_object().unwrap().values().cloned().collect();
    reports.extend(
        coverage_reports()
            .iter()
            .map(|r| serde_json::to_value(r).unwrap()),
    );
    let validator = validator();
    let mut failures = BTreeSet::new();
    let mut visited = BTreeSet::new();
    for original in reports {
        let mut paths = BTreeSet::new();
        required_paths(
            &original,
            &root["$defs"]["Report"],
            &root,
            "",
            "#/$defs/Report",
            &mut paths,
            &mut visited,
        );
        for path in paths {
            let (parent, field) = path.rsplit_once('/').unwrap();
            let field = field.replace("~1", "/").replace("~0", "~");
            let mut changed = original.clone();
            changed
                .pointer_mut(parent)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(&field);
            assert!(!validator.is_valid(&changed), "schema accepted {path}");
            let diagnostic = bsla_report::missing_required_report_field(&changed).unwrap();
            assert!(
                diagnostic.split('|').any(|candidate| candidate == field),
                "schema diagnostic at {path}: {diagnostic}"
            );
            match bsla_report::parse_report(&changed.to_string()) {
                Ok(_) => {
                    failures.insert(path.clone());
                }
                Err(error) => assert!(error.contains(&field), "{path}: {error}"),
            }
            if serde_json::from_value::<Report>(changed).is_ok() {
                failures.insert(path.clone());
            }
        }
    }
    eprintln!("Required schema properties checked: {}", visited.len());
    assert_eq!(
        failures,
        BTreeSet::new(),
        "typed deserialization filled in missing fields"
    );
}

#[test]
fn declaration_addresses_are_required_positive_or_explicit_null() {
    let original = serde_json::to_value(coverage_reports().remove(0)).unwrap();
    let validator = validator();
    for (pointer, field, nullable) in [
        ("/diff/methods_moved/0", "line", false),
        ("/diff/methods_moved/0", "base_line", false),
        ("/diff/methods_added/0", "line", false),
        ("/diff/methods_changed/0", "line", false),
        ("/diff/methods_changed/0", "base_line", false),
        ("/diff/exports_changed/0", "head_line", true),
        ("/diff/exports_changed/0", "base_line", true),
    ] {
        for (value, valid) in [(json!(0), false), (json!(1), true), (Value::Null, nullable)] {
            let mut changed = original.clone();
            changed.pointer_mut(pointer).unwrap()[field] = value;
            assert_eq!(validator.is_valid(&changed), valid, "{pointer}/{field}");
            assert_eq!(
                bsla_report::parse_report(&changed.to_string()).is_ok(),
                valid,
                "{pointer}/{field}"
            );
        }
        let mut changed = original.clone();
        changed
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(!validator.is_valid(&changed));
        assert!(
            bsla_report::parse_report(&changed.to_string())
                .unwrap_err()
                .contains(field)
        );
    }
}

#[test]
fn saved_report_requires_current_schema_before_deserializing_sections() {
    for version in ["0.1.3", "1.0.0", "1.1.1", "2.0.0"] {
        let input = json!({"schema_version": version, "head": false}).to_string();
        assert_eq!(
            bsla_report::parse_report(&input).unwrap_err(),
            format!("Unsupported report schema version: found {version}, expected 1.1.0")
        );
    }
    for input in ["{}", "null", r#"{"schema_version": 1}"#] {
        assert_eq!(
            bsla_report::parse_report(input).unwrap_err(),
            "Report is missing the schema_version string field"
        );
    }
    assert!(
        bsla_report::parse_report("{")
            .unwrap_err()
            .starts_with("Invalid JSON:")
    );
    assert!(
        bsla_report::parse_report(r#"{"schema_version":"1.1.0","head":false}"#)
            .unwrap_err()
            .starts_with("Invalid report:")
    );
    for mode in [ReportMode::Project, ReportMode::Diff, ReportMode::Query] {
        let report = report(mode);
        assert_eq!(bsla_report::parse_report(&render_json(&report)).unwrap(), report);
    }
}

#[test]
fn removed_call_target_is_required_but_nullable_in_saved_report() {
    let original = serde_json::to_value(report(ReportMode::Diff)).unwrap();
    let mut missing = original.clone();
    missing["diff"]["removed_calls"][0]
        .as_object_mut()
        .unwrap()
        .remove("target");
    let error = serde_json::from_value::<Report>(missing.clone())
        .unwrap_err()
        .to_string();
    assert!(error.contains("missing field `target`"), "{error}");
    let error = bsla_report::parse_report(&missing.to_string()).unwrap_err();
    assert!(error.contains("target"), "{error}");
    assert!(!validator().is_valid(&missing));
    for target in [Value::Null, json!("Рабочий:CommonModule.Сервис")] {
        let mut value = original.clone();
        value["diff"]["removed_calls"][0]["target"] = target.clone();
        assert!(validator().is_valid(&value));
        let parsed = bsla_report::parse_report(&value.to_string()).unwrap();
        assert_eq!(
            serde_json::to_value(parsed).unwrap()["diff"]["removed_calls"][0]["target"],
            target
        );
    }
    for target in [json!(0), json!({}), json!([])] {
        let mut value = original.clone();
        value["diff"]["removed_calls"][0]["target"] = target;
        assert!(!validator().is_valid(&value));
        assert!(serde_json::from_value::<Report>(value).is_err());
    }
}

#[test]
fn every_subsystem_coverage_counter_has_u32_bounds() {
    let root: Value = serde_json::from_str(schema()).unwrap();
    let definition = &root["$defs"]["SubsystemCoverage"];
    let validator = jsonschema::validator_for(definition).unwrap();
    let original = serde_json::to_value(SubsystemCoverage::default()).unwrap();
    assert_eq!(original.as_object().unwrap().len(), 14);
    for field in original.as_object().unwrap().keys() {
        for (number, valid) in [
            (0, true),
            (u64::from(u32::MAX), true),
            (u64::from(u32::MAX) + 1, false),
        ] {
            let mut value = original.clone();
            value[field] = json!(number);
            assert_eq!(validator.is_valid(&value), valid, "{field}: {number}");
            assert_eq!(serde_json::from_value::<SubsystemCoverage>(value).is_ok(), valid);
        }
        let mut value = original.clone();
        value[field] = json!(-1);
        assert!(!validator.is_valid(&value), "{field}");
    }
}

#[test]
fn boundary_records_validate_types_and_line_bounds_without_weakening_versions() {
    let root: Value = serde_json::from_str(schema()).unwrap();
    for (definition, mut value) in [
        (
            "BoundaryCall",
            serde_json::to_value(BoundaryCall::default()).unwrap(),
        ),
        (
            "ExternalBoundaryCall",
            serde_json::to_value(ExternalBoundaryCall::default()).unwrap(),
        ),
        (
            "BoundaryMethod",
            serde_json::to_value(BoundaryMethod::default()).unwrap(),
        ),
    ] {
        value["line"] = json!(1);
        let validator =
            jsonschema::validator_for(&json!({"$ref":format!("#/$defs/{definition}"),"$defs":root["$defs"]}))
                .unwrap();
        assert!(validator.is_valid(&value));
        for (line, valid) in [
            (json!(0), false),
            (json!(1), true),
            (json!(u32::MAX), true),
            (json!(-1), false),
            (json!(u64::from(u32::MAX) + 1), false),
            (json!("7"), false),
        ] {
            let mut changed = value.clone();
            changed["line"] = line;
            assert_eq!(validator.is_valid(&changed), valid, "{definition}");
        }
        for field in value.as_object().unwrap().keys() {
            let mut changed = value.clone();
            changed.as_object_mut().unwrap().remove(field);
            assert!(!validator.is_valid(&changed), "{definition}.{field}");
        }
    }
    let report = report(ReportMode::Diff);
    let mut value = serde_json::to_value(report).unwrap();
    value["head_metrics"]
        .as_object_mut()
        .unwrap()
        .remove("boundaries");
    value["settings"]["effective"]
        .as_object_mut()
        .unwrap()
        .remove("boundaries");
    assert!(validator().is_valid(&value));
    let parsed: Report = serde_json::from_value(value).unwrap();
    assert_eq!(parsed.head_metrics.boundaries, BoundaryReport::default());
    assert_eq!(
        parsed.settings.effective.boundaries,
        BoundariesSettings::default()
    );
}

#[test]
fn all_three_modes_validate_and_round_trip() {
    let validator = validator();
    for mode in [ReportMode::Project, ReportMode::Diff, ReportMode::Query] {
        let report = report(mode);
        let json = render_json(&report);
        let value: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            validator
                .iter_errors(&value)
                .map(|e| e.to_string())
                .collect::<Vec<_>>(),
            Vec::<String>::new()
        );
        assert_eq!(serde_json::from_str::<Report>(&json).unwrap(), report);
        assert!(json.starts_with(&format!("{{\"schema_version\":\"{SCHEMA_VERSION}\",\"tool\":{{")));
        assert!(json.ends_with("}\n"));
        assert_eq!(json.matches('\n').count(), 1);
        let pretty = bsla_report::render_json_pretty(&report);
        assert_eq!(serde_json::from_str::<Value>(&pretty).unwrap(), value);
        assert!(pretty.starts_with(&format!("{{\n  \"schema_version\": \"{SCHEMA_VERSION}\",\n")));
        assert_eq!(render_json(&report).as_bytes(), json.as_bytes());
    }
}

#[test]
fn rejects_unknown_fields_enums_versions_missing_fields_and_wrong_types() {
    let validator = validator();
    let original: Value = serde_json::from_str(&render_json(&report(ReportMode::Diff))).unwrap();
    let mutations = [
        ("/unexpected", json!(1)),
        ("/mode", json!("unknown")),
        ("/head/modules/0/kind", json!("invalid_kind")),
        (
            "/head/edges/0/to",
            json!({"internal":{"module":"М", "method":"М", "unexpected":true}}),
        ),
        (
            "/head/edges/0/to",
            json!({"internal":{"module":"М", "method":"М"}, "external":{"module":"М", "method":"М"}}),
        ),
        (
            "/head/edges/0/to",
            json!({"unknown":{"module":"М", "method":"М"}}),
        ),
        ("/head/modules/0/methods/0/unexpected", json!(true)),
        ("/settings/effective/rules/ce", json!("unknown")),
        ("/summary/modules", json!(-1)),
        ("/summary/modules", json!(4294967296_u64)),
        ("/summary/modules", json!(1.5)),
        ("/summary/modules", json!("1")),
        ("/schema_version", json!("2.0.0")),
        ("/schema_version", json!("1.0.0")),
        ("/schema_version", json!("1.1.1")),
        ("/head/modules/0/methods/0/signature_hash", Value::Null),
    ];
    for (pointer, value) in mutations {
        let mut changed = original.clone();
        insert(&mut changed, pointer, value);
        assert!(!validator.is_valid(&changed), "Accepted mutation at {pointer}");
    }
    let mut changed = original;
    changed["head"]["edges"][0]
        .as_object_mut()
        .unwrap()
        .remove("method_end_col");
    assert!(!validator.is_valid(&changed));
}

fn insert(root: &mut Value, pointer: &str, value: Value) {
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    root.pointer_mut(parent)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert(key.into(), value);
}

#[test]
fn nullable_fields_and_empty_collections_validate() {
    let mut value = serde_json::to_value(report(ReportMode::Project)).unwrap();
    for pointer in [
        "/settings/file",
        "/base",
        "/base_metrics",
        "/diff",
        "/query",
        "/head/revision/sha",
        "/head/projects/0/name_prefix",
        "/head/modules/0/part",
        "/head/modules/0/uuid",
        "/head/modules/0/common",
        "/head/modules/0/methods/0/annotations/0/argument",
        "/head/edges/0/from_module",
        "/head/edges/0/from_method",
        "/head/edges/0/from_object",
        "/head/unresolved/0/method",
        "/head/unresolved/0/accessor",
        "/head/unresolved/0/literal_module",
        "/head/unparsed/0/line",
        "/head/discrepancies/0/explained",
        "/head/discrepancies/0/target_module",
        "/head/discrepancies/0/target_method",
        "/head_metrics/modules/0/instability",
        "/findings/0/module",
        "/findings/0/value",
        "/findings/0/base_value",
        "/findings/0/threshold",
    ] {
        *value.pointer_mut(pointer).unwrap() = Value::Null;
    }
    assert!(validator().is_valid(&value));
    let mut empty = report(ReportMode::Project);
    empty.head.modules.clear();
    empty.head.projects.clear();
    empty.head.edges.clear();
    empty.head.unresolved.clear();
    empty.head.unparsed.clear();
    empty.head.discrepancies.clear();
    empty.head_metrics.modules.clear();
    empty.head_metrics.cycles.clear();
    empty.head_metrics.sdp_violations.clear();
    empty.findings.clear();
    assert!(validator().is_valid(&serde_json::to_value(empty).unwrap()));
}

#[test]
fn each_mode_requires_its_comparison_or_query_data() {
    let validator = validator();
    for (mode, required_blocks) in [
        (ReportMode::Diff, &["base", "base_metrics", "diff"][..]),
        (ReportMode::Query, &["query"][..]),
    ] {
        let value = serde_json::to_value(report(mode)).unwrap();
        assert!(validator.is_valid(&value));
        for block in required_blocks {
            let mut invalid = value.clone();
            invalid[block] = Value::Null;
            assert!(!validator.is_valid(&invalid), "Accepted null in {block}");
            invalid.as_object_mut().unwrap().remove(*block);
            assert!(!validator.is_valid(&invalid), "Accepted missing {block}");
        }
    }
}

#[test]
fn positions_hashes_and_sketch_obey_the_contract() {
    let validator = validator();
    let value = serde_json::to_value(report(ReportMode::Diff)).unwrap();
    for (complexity, valid) in [(0, false), (1, true)] {
        let mut changed = value.clone();
        insert(
            &mut changed,
            "/head/modules/0/methods/0/complexity",
            json!(complexity),
        );
        assert_eq!(validator.is_valid(&changed), valid, "Complexity {complexity}");
    }
    for pointer in [
        "/head/edges/0/line",
        "/head/edges/0/method_line",
        "/head/modules/0/methods/0/line_start",
        "/head/modules/0/methods/0/line_end",
        "/head/modules/0/methods/0/name_line",
        "/head/modules/0/module_vars/0/line",
        "/head/unresolved/0/line",
        "/head/unparsed/0/line",
        "/head/discrepancies/0/line",
        "/findings/0/sites/0/line",
        "/diff/removed_calls/0/line",
    ] {
        let mut changed = value.clone();
        insert(&mut changed, pointer, json!(0));
        assert!(!validator.is_valid(&changed), "Accepted line zero at {pointer}");
        insert(&mut changed, pointer, json!(1));
        assert!(validator.is_valid(&changed), "Rejected line one at {pointer}");
    }
    let mut zero_columns = value.clone();
    for pointer in [
        "/head/edges/0/col",
        "/head/edges/0/method_col",
        "/head/edges/0/method_end_col",
        "/head/modules/0/methods/0/name_col",
        "/head/discrepancies/0/col",
    ] {
        insert(&mut zero_columns, pointer, json!(0));
    }
    assert!(validator.is_valid(&zero_columns));
    for field in ["body_hash", "signature_hash"] {
        for hash in [
            "x".into(),
            String::new(),
            "a".repeat(63),
            "g".repeat(64),
            "a".repeat(65),
            format!("{}\n", "a".repeat(64)),
        ] {
            let mut invalid = value.clone();
            invalid["head"]["modules"][0]["methods"][0][field] = json!(hash);
            assert!(!validator.is_valid(&invalid), "Accepted invalid {field}");
        }
        for hash in ["0123456789abcdef".repeat(4), "0123456789ABCDEF".repeat(4)] {
            let mut valid = value.clone();
            valid["head"]["modules"][0]["methods"][0][field] = json!(hash);
            assert!(validator.is_valid(&valid), "Rejected SHA-256 in {field}");
        }
    }
    for (size, valid) in [(0, true), (32, true), (33, false)] {
        let mut changed = value.clone();
        changed["head"]["modules"][0]["methods"][0]["body_sketch"] = json!((0..size).collect::<Vec<u32>>());
        assert_eq!(validator.is_valid(&changed), valid, "Sketch size: {size}");
    }
}

#[test]
fn schema_preserves_exact_integer_bounds_and_metric_precision() {
    let root: Value = serde_json::from_str(schema()).unwrap();
    assert_eq!(
        root["$defs"]["LspSettings"]["properties"]["startup_timeout_s"]["maximum"],
        json!(u64::MAX)
    );
    assert_eq!(
        root["$defs"]["Finding"]["properties"]["value"]["anyOf"][0]["minimum"],
        json!(i64::MIN)
    );
    assert_eq!(
        root["$defs"]["Finding"]["properties"]["value"]["anyOf"][0]["maximum"],
        json!(i64::MAX)
    );
    let mut report = report(ReportMode::Project);
    report.settings.effective.lsp.startup_timeout_s = u64::MAX;
    report.findings[0].value = Some(i64::MAX);
    report.findings[0].base_value = Some(i64::MIN);
    report.head_metrics.modules[0].instability = Some(0.1234);
    let output = render_json(&report);
    assert!(output.contains("\"instability\":0.1234,"));
    assert!(validator().is_valid(&serde_json::from_str::<Value>(&output).unwrap()));
    let mut invalid = serde_json::to_value(report).unwrap();
    invalid["findings"][0]["value"] = json!(9223372036854775808_u64);
    assert!(!validator().is_valid(&invalid));
}

#[test]
fn normalization_makes_input_permutations_byte_identical() {
    let mut first = example();
    first.head.modules[0].methods[0].regions = vec!["Public".into(), "Тема".into()];
    first.head.modules.push(module("Клиент"));
    first.head_metrics.modules.push(metrics("Клиент"));
    let mut second_edge = edge();
    second_edge.line = 5;
    second_edge.method_line = 5;
    first.head.edges.push(second_edge);
    first.head.modules[0].methods[0]
        .module_vars_used
        .extend(["Состояние".into(), "Данные".into()]);
    first.findings.push(finding(Level::Info));
    first.settings.deviations.push(Deviation {
        key: "rules.ce".into(),
        default: "warn".into(),
        value: "info".into(),
    });
    first
        .settings
        .effective
        .rules
        .insert("ce".into(), RuleLevel::Info);
    let mut value = serde_json::to_value(&first).unwrap();
    reverse_arrays(&mut value, "");
    let mut second: Report = serde_json::from_value(value).unwrap();
    let original_module = second
        .head
        .modules
        .iter()
        .find(|m| m.key == first.head.modules[0].key)
        .unwrap();
    assert_eq!(original_module.methods[0].regions, ["Public", "Тема"]);
    assert_eq!(
        original_module.methods[0].parameters,
        first.head.modules[0].methods[0].parameters
    );
    assert_ne!(first, second);
    first.normalize();
    second.normalize();
    assert_eq!(render_json(&first).as_bytes(), render_json(&second).as_bytes());
    assert_eq!(
        second.head.modules[0].methods[0].params,
        ["Значение", "Параметры"]
    );
    assert_eq!(
        first
            .head_metrics
            .modules
            .iter()
            .map(|m| m.instability)
            .collect::<Vec<_>>(),
        [Some(0.625), Some(0.625)]
    );
}

fn reverse_arrays(value: &mut Value, field: &str) {
    match value {
        Value::Array(values)
            if !matches!(field, "params" | "parameters" | "regions" | "chain" | "jvm_args") =>
        {
            values.reverse();
            for value in values {
                reverse_arrays(value, "");
            }
        }
        Value::Object(fields) => {
            for (field, value) in fields {
                reverse_arrays(value, field);
            }
        }
        _ => {}
    }
}

#[allow(clippy::needless_update)]
fn coverage_reports() -> Vec<Report> {
    let mut full = example();
    full.head_metrics.boundaries = BoundaryReport {
        private_calls: vec![BoundaryCall {
            from: key("Клиент"),
            to: key("Заплаты"),
            method: "Получить".into(),
            file: "Клиент.bsl".into(),
            line: 7,
            exempt: Some("family".into()),
            ..Default::default()
        }],
        external_internal: vec![ExternalBoundaryCall {
            from: key("Клиент"),
            module: "БазаСлужебный".into(),
            method: "Получить".into(),
            file: "Клиент.bsl".into(),
            line: 8,
            exempt: Some("boundaries.allowed: База*".into()),
            ..Default::default()
        }],
        overridable_modules: vec![key("ОбменПереопределяемый")],
        overridable_calls: vec![BoundaryCall {
            from: key("Клиент"),
            to: key("ОбменПереопределяемый"),
            method: "Заполнить".into(),
            file: "Клиент.bsl".into(),
            line: 9,
            ..Default::default()
        }],
        overridable_dependencies: vec![BoundaryCall {
            from: key("ОбменПереопределяемый"),
            to: key("Заплаты"),
            method: "Получить".into(),
            file: "Обмен.bsl".into(),
            line: 10,
            ..Default::default()
        }],
        overridable_shape: vec![BoundaryMethod {
            module: key("ОбменПереопределяемый"),
            method: "Функция".into(),
            file: "Обмен.bsl".into(),
            line: 11,
        }],
        exports_outside_api: vec![BoundaryMethod {
            module: key("Заплаты"),
            method: "Получить".into(),
            file: "Заплаты.bsl".into(),
            line: 12,
        }],
    };
    full.history = Some(HistoryInfo {
        head: "a".repeat(40),
        since: "2024-01-01".into(),
        until: "2025-01-01".into(),
        commits_total: 2,
        commits_used: 2,
        commits_with_task: 1,
        modules: vec![ModuleHistory {
            module: key("Заплаты"),
            commits: 2,
            tasks: 1,
            ..Default::default()
        }],
        ..Default::default()
    });
    full.history.as_mut().unwrap().pairs = vec![ChangePair {
        a: key("Заплаты"),
        b: key("Данные"),
        shared: 1,
        degree: 0.5,
        static_link: true,
        ..Default::default()
    }];
    full.history.as_mut().unwrap().component_pairs = vec![ComponentChangePair {
        a: ComponentKey::new("Рабочий", "А"),
        b: ComponentKey::new("Рабочий", "Б"),
        shared: 5,
        ..Default::default()
    }];
    full.history.as_mut().unwrap().ccp_inside_share = Some(0.5);
    full.head_metrics.components.containers = vec![ContainerInfo {
        key: ComponentKey::new("Рабочий", "Корень"),
        direct_objects: vec!["Рабочий:Document.Заказ".into()],
        share: 0.5,
        ..Default::default()
    }];
    full.head_metrics.components.unplaced = [HintBasis::Group, HintBasis::Name, HintBasis::Mutual]
        .into_iter()
        .map(|basis| UnplacedObject {
            object: "Рабочий:Document.Заказ".into(),
            hint: Some(PlacementHint {
                target: "Корень".into(),
                kind: if basis == HintBasis::Group {
                    PlacementHintKind::Suggested
                } else {
                    PlacementHintKind::Existing
                },
                basis,
                ..Default::default()
            }),
            ..Default::default()
        })
        .collect();
    full.head_metrics.components.suggestions = [SuggestionBasis::NameStem, SuggestionBasis::Calls]
        .into_iter()
        .map(|basis| SubsystemSuggestion {
            name: "Заплаты".into(),
            objects: vec!["Рабочий:CommonModule.Заплаты".into()],
            basis,
            current: vec![ComponentKey::new("Рабочий", "Корень")],
            ..Default::default()
        })
        .collect();
    full.history_note = Some("History disabled by --no-history".into());
    full.head.subsystems = vec![Subsystem {
        project: "Расширение".into(),
        path: "Раздел".into(),
        name: "Раздел".into(),
        parent: None,
        belonging: Belonging::Own,
        content: vec!["CommonModule.Заплаты".into()],
        in_command_interface: true,
        ..Default::default()
    }];
    full.head
        .object_belongings
        .insert("Расширение:CommonModule.Заплаты".into(), Belonging::Own);
    full.head_metrics.components.placements = [
        Placement::Placed,
        Placement::ContainerOnly,
        Placement::AdoptedOnly,
        Placement::None,
    ]
    .into_iter()
    .map(|placement| ObjectPlacement {
        object: "Расширение:CommonModule.Заплаты".into(),
        components: vec![ComponentKey::new("Расширение", "Раздел")],
        containers: vec![],
        adopted: vec![],
        placement,
    })
    .collect();
    // Populate each architecture structure so the schema walker visits it.
    full.settings.effective.architecture = ArchitectureSettings {
        groups: vec![ArchitectureGroup {
            name: "А".into(),
            subsystems: vec!["Раздел".into()],
            modules: vec!["*".into()],
        }],
        layers: vec![ArchitectureLayers {
            name: "Слои".into(),
            order: vec!["А".into(), "Б".into()],
        }],
        forbidden: vec![ArchitectureForbidden {
            name: "Запрет".into(),
            from: "А".into(),
            to: "Б".into(),
        }],
        independent: vec![ArchitectureIndependent {
            name: "Раздел".into(),
            groups: vec!["А".into(), "Б".into()],
        }],
        only_through: vec![ArchitectureOnlyThrough {
            name: "Вход".into(),
            group: "А".into(),
            modules: vec!["*".into()],
        }],
    };
    let component = ComponentKey::new("Расширение", "Раздел");
    let other_component = ComponentKey::new("Расширение", "Другой");
    let mut component_metrics = ComponentMetrics {
        key: component.clone(),
        objects: 2,
        modules: 2,
        lines: 20,
        ce: 1,
        ca: 1,
        ..Default::default()
    };
    component_metrics.instability = Some(0.5);
    component_metrics.groups = vec![vec!["Рабочий:CommonModule.Заплаты".into()]];
    component_metrics.group_users = vec![vec![GroupUser {
        component: other_component.clone(),
        ..Default::default()
    }]];
    component_metrics.group_users[0][0].sites = 2;
    let mut other_metrics = component_metrics.clone();
    other_metrics.key = other_component.clone();
    full.head_metrics.components.components.push(component_metrics);
    full.head_metrics.components.components.push(other_metrics);
    full.head_metrics.components.edges.push(ComponentEdge {
        from: component.clone(),
        to: other_component.clone(),
        sites: 1,
        module_pairs: vec![(key("А"), key("Б"))],
        interface_methods: 10,
        used_methods: 1,
        interface_modules: 2,
        used_modules: 1,
    });
    let mut reverse_edge = full.head_metrics.components.edges[0].clone();
    std::mem::swap(&mut reverse_edge.from, &mut reverse_edge.to);
    full.head_metrics.components.edges.push(reverse_edge);
    full.head_metrics
        .components
        .mutual
        .push((component.clone(), other_component.clone()));
    full.head_metrics
        .components
        .cycles
        .push(vec![component, other_component]);
    full.head_metrics
        .components
        .contract_violations
        .push(ContractViolation {
            contract: "Запрет".into(),
            from: key("А"),
            to: key("Б"),
            sites: vec![SiteRef {
                file: "А.bsl".into(),
                line: 2,
            }],
            ..Default::default()
        });
    full.head.modules = [
        ModuleKind::CommonModule,
        ModuleKind::ManagerModule,
        ModuleKind::ObjectModule,
        ModuleKind::RecordSetModule,
        ModuleKind::ValueManagerModule,
        ModuleKind::FormModule,
        ModuleKind::CommandModule,
        ModuleKind::ApplicationModule,
        ModuleKind::Unknown,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, kind)| {
        let mut m = module(&format!("Модуль{i}"));
        m.kind = kind;
        m.methods[0].visibility = [
            Visibility::Public,
            Visibility::Internal,
            Visibility::Private,
            Visibility::Other,
            Visibility::None,
        ][i % 5]
            .clone();
        m.methods[0].context = [
            MethodContext::Server,
            MethodContext::ServerNoContext,
            MethodContext::Client,
            MethodContext::ClientAtServer,
            MethodContext::ClientAtServerNoContext,
            MethodContext::Unspecified,
        ][i % 6]
            .clone();
        if i % 2 == 0 {
            m.role = ProjectRole::Test;
            m.belonging = Belonging::Adopted;
            m.methods[0].kind = MethodKind::Procedure;
        }
        m.common.as_mut().unwrap().return_values_reuse =
            ["DontUse", "DuringRequest", "DuringSession"][i % 3].into();
        m
    })
    .collect();
    full.head.edges = [
        CallForm::CommonModule,
        CallForm::Manager,
        CallForm::GlobalUnqualified,
        CallForm::Internal,
        CallForm::NameArgument,
        CallForm::NameProperty,
        CallForm::NameLiteral,
        CallForm::NotifyDescription,
        CallForm::EventSubscription,
        CallForm::ScheduledJob,
        CallForm::OtherMetadata,
        CallForm::Unrecognized,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, form)| {
        let mut e = edge();
        e.form = form;
        e.kind = [EdgeKind::Call, EdgeKind::ByName, EdgeKind::Metadata][i % 3].clone();
        e.source = [EdgeSource::Lsp, EdgeSource::Own, EdgeSource::Both][i % 3].clone();
        if i % 2 == 0 {
            e.to = Target::External {
                module: "Базовый".into(),
                method: "Получить".into(),
            };
        }
        e
    })
    .collect();
    full.head.unresolved = [
        UnresolvedKind::CommonModuleAccessor,
        UnresolvedKind::Eval,
        UnresolvedKind::Execute,
    ]
    .into_iter()
    .map(|kind| {
        let mut u = unresolved();
        u.kind = kind;
        u
    })
    .collect();
    full.head.discrepancies = [
        DiscrepancyKind::LspOnly,
        DiscrepancyKind::OwnOnly,
        DiscrepancyKind::SymbolLspOnly,
        DiscrepancyKind::SymbolOwnOnly,
    ]
    .into_iter()
    .map(|kind| {
        let mut d = full.head.discrepancies[0].clone();
        d.kind = kind;
        d
    })
    .collect();
    full.head_metrics.modules = [
        TopicSource::Settings,
        TopicSource::Split,
        TopicSource::Regions,
        TopicSource::Lcom4,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, source)| {
        let mut m = metrics(&format!("Модуль{i}"));
        let mut group = CallerGroup {
            methods: vec!["Получить".into()],
            ..Default::default()
        };
        group.callers = vec![key("Вызывающий")];
        m.caller_groups = vec![group];
        m.topic_source = source.clone();
        m.topics[0].source = source;
        m.unused_exports[0].state = [
            UnusedState::NoCalls,
            UnusedState::TestsOnly,
            UnusedState::InternalOnly,
        ][i % 3]
            .clone();
        m
    })
    .collect();
    let diff = full.diff.as_mut().unwrap();
    diff.subsystems_renamed.push(SubsystemRenamed {
        from: ComponentKey::new("Расширение", "Старое"),
        to: ComponentKey::new("Расширение", "Новое"),
    });
    diff.methods_added.push(MethodRef {
        module: key("Новый"),
        method: "Получить".into(),
        line: 1,
    });
    diff.methods_changed.push(MethodChange {
        module: key("Заплаты"),
        method: "Получить".into(),
        base_module: key("Общий"),
        base_method: "Получить".into(),
        line: 1,
        base_line: 1,
    });
    diff.removed_calls[0].target = Some(key("Удалённый"));
    diff.methods_renamed.push(MethodChange {
        base_module: key("Заплаты"),
        base_method: "СтароеИмя".into(),
        base_line: 2,
        module: key("Заплаты"),
        method: "НовоеИмя".into(),
        line: 3,
    });
    diff.modules_added.push(key("Новый"));
    diff.modules_removed.push(key("Удалённый"));
    diff.modules_renamed.push(Renamed {
        from: key("СтароеИмя"),
        to: key("НовоеИмя"),
        uuid: "uuid".into(),
    });
    diff.modules_split.push(Split {
        from: key("Общий"),
        into: vec![key("Заплаты"), key("Кеш")],
        methods: 2,
    });
    diff.methods_moved = [
        MoveBasis::NameAndBody,
        MoveBasis::Name,
        MoveBasis::NearName,
        MoveBasis::Similarity,
        MoveBasis::Callers,
    ]
    .into_iter()
    .map(|basis| {
        let mut m = diff.methods_moved[0].clone();
        m.basis = basis;
        m
    })
    .collect();
    diff.metric_deltas = [
        DeltaRelation::Added,
        DeltaRelation::Removed,
        DeltaRelation::Renamed,
        DeltaRelation::Changed,
        DeltaRelation::Neighbor,
    ]
    .into_iter()
    .map(|relation| {
        let mut d = diff.metric_deltas[0].clone();
        d.relation = relation;
        d
    })
    .collect();
    for kind in [RemovedKind::Method, RemovedKind::ExportRemoved] {
        diff.removed_calls.push(RemovedCall {
            kind,
            ..diff.removed_calls[0].clone()
        });
    }
    diff.exports_changed = [
        ExportChangeKind::Removed,
        ExportChangeKind::Moved,
        ExportChangeKind::SignatureChanged,
        ExportChangeKind::BodyChanged,
        ExportChangeKind::Added,
        ExportChangeKind::ExportRemoved,
    ]
    .into_iter()
    .map(|change| {
        let mut e = diff.exports_changed[0].clone();
        e.change = change;
        e
    })
    .collect();
    for (i, compatibility) in [
        Compatibility::Compatible,
        Compatibility::Incompatible,
        Compatibility::BodyOnly,
        Compatibility::NotApplicable,
    ]
    .into_iter()
    .enumerate()
    {
        diff.exports_changed[i].compatibility = compatibility;
    }
    diff.exports_changed[0].base_line = Some(3);
    diff.exports_changed[0].head_line = Some(8);
    diff.exports_changed[0].details = vec![
        SignatureChange::ParamAdded {
            name: "Новый".into(),
            index: 1,
            optional: true,
        },
        SignatureChange::ParamRemoved {
            name: "Старый".into(),
            index: 0,
        },
        SignatureChange::ParamRenamed {
            from: "А".into(),
            to: "Б".into(),
            index: 0,
        },
        SignatureChange::ParamsReordered,
        SignatureChange::DefaultAdded { name: "А".into() },
        SignatureChange::DefaultRemoved { name: "А".into() },
        SignatureChange::DefaultChanged { name: "А".into() },
        SignatureChange::ByValueChanged { name: "А".into() },
        SignatureChange::KindChanged,
        SignatureChange::AsyncChanged,
    ];
    diff.hooks_changed = [
        HookKind::Before,
        HookKind::After,
        HookKind::Around,
        HookKind::ChangeAndValidate,
    ]
    .into_iter()
    .map(|kind| HookChange {
        module: key("Перехват"),
        method: "Обёртка".into(),
        line: 1,
        base: Some(HookState {
            kind: kind.clone(),
            target: Some("рассчитать".into()),
            proceeds: true,
        }),
        head: HookState {
            kind,
            target: Some("заполнить".into()),
            proceeds: false,
        },
    })
    .collect();
    full.head_metrics.hooks.around_without_proceed = diff.hooks_changed.clone();
    full.checks.push(Check {
        id: "new-cycle".into(),
        text: "No new dependency cycles.".into(),
    });
    full.findings = [Level::Info, Level::Warn, Level::Block]
        .into_iter()
        .map(finding)
        .collect();
    full.findings[0].cause = Some(FindingCause::ModuleSplit {
        donor: key("Донор"),
        parts: 8,
    });
    full.settings.effective.rules.insert("ce".into(), RuleLevel::Off);
    full.settings
        .effective
        .rules
        .insert("topics".into(), RuleLevel::Info);
    full.settings.effective.topics.push(TopicRule {
        name: "Заплаты".into(),
        modules: vec!["*Заплаты*".into()],
        methods: vec!["Получить*".into()],
    });
    full.settings.effective.thresholds_test = ThresholdsOverride {
        ce: Some(5),
        module_lines: Some(100),
        topics: Some(2),
    };
    full.head_metrics.modules[0].envy = vec![Envy {
        method: "Начать".into(),
        line: 1,
        target: key("Данные"),
        sites: 6,
        internal_sites: 1,
        ..Default::default()
    }];
    full.head_metrics.modules[0].server_calls = vec![ServerCalls {
        method: "Начать".into(),
        line: 1,
        sites: 4,
        in_loop: 1,
        ..Default::default()
    }];
    full.head_metrics.modules[0].depth_next = Some(key("Данные"));
    full.head.modules[0].methods[0].compilation_branches = BTreeMap::from([(42, 1)]);
    let mut reports = vec![full, report(ReportMode::Project)];
    for direction in [Direction::Callers, Direction::Callees, Direction::Both] {
        let mut r = report(ReportMode::Query);
        r.query.as_mut().unwrap().direction = direction;
        r.query.as_mut().unwrap().reference = vec![QueryReference {
            module: key("Заплаты"),
            method: Some("Начать".into()),
            depth: 1,
            chain: vec![key("Заплаты"), key("Данные")],
            callers: 2,
            wide_commit_share: Some(0.25),
            envy: vec![Envy {
                method: "Начать".into(),
                line: 1,
                target: key("Данные"),
                sites: 6,
                internal_sites: 1,
                ..Default::default()
            }],
            ..Default::default()
        }];
        r.run_mode = RunMode::Warn;
        reports.push(r);
    }
    reports
}

#[test]
fn every_serialized_structure_field_and_enum_is_covered_by_the_schema() {
    let root: Value = serde_json::from_str(schema()).unwrap();
    let validator = validator();
    let mut seen = BTreeSet::new();
    let mut enums: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for report in coverage_reports() {
        let value = serde_json::to_value(report).unwrap();
        assert_eq!(
            validator
                .iter_errors(&value)
                .map(|e| e.to_string())
                .collect::<Vec<_>>(),
            Vec::<String>::new()
        );
        visit(&value, &root, &root, &mut seen, &mut enums);
    }
    assert_eq!(seen, root["$defs"].as_object().unwrap().keys().cloned().collect());
    for &name in ENUM_TYPES {
        let variants = root["$defs"][name]["enum"]
            .as_array()
            .unwrap_or_else(|| panic!("Missing required enum in {name}"));
        assert_eq!(
            enums.get(name),
            Some(&variants.iter().map(|v| v.as_str().unwrap().into()).collect()),
            "Variants of {name}"
        );
        let enum_schema = json!({"$ref": format!("#/$defs/{name}"), "$defs": root["$defs"].clone()});
        let enum_validator = jsonschema::validator_for(&enum_schema).unwrap();
        assert!(
            !enum_validator.is_valid(&json!("unknown_variant")),
            "{name} accepts an unknown value"
        );
    }
}

fn resolve<'a>(node: &'a Value, root: &'a Value) -> &'a Value {
    node.get("$ref").map_or(node, |r| {
        root.pointer(r.as_str().unwrap().strip_prefix('#').unwrap())
            .unwrap()
    })
}

fn visit(
    value: &Value,
    node: &Value,
    root: &Value,
    seen: &mut BTreeSet<String>,
    enums: &mut BTreeMap<String, BTreeSet<String>>,
) {
    if let Some(reference) = node.get("$ref") {
        let name = reference.as_str().unwrap().strip_prefix("#/$defs/").unwrap();
        seen.insert(name.into());
        let definition = resolve(node, root);
        if definition.get("enum").is_some() {
            enums
                .entry(name.into())
                .or_default()
                .insert(value.as_str().unwrap().into());
        }
        visit(value, definition, root, seen, enums);
        return;
    }
    if let Some(variants) = node.get("anyOf") {
        if !value.is_null() {
            visit(
                value,
                variants
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|v| v["type"] != "null")
                    .unwrap(),
                root,
                seen,
                enums,
            );
        }
        return;
    }
    if let Some(variants) = node.get("oneOf") {
        let variant = variants
            .as_array()
            .unwrap()
            .iter()
            .find(|v| {
                resolve(v, root)["properties"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .all(|(key, schema)| {
                        value
                            .get(key)
                            .is_some_and(|v| schema.get("const").is_none_or(|constant| constant == v))
                    })
            })
            .unwrap();
        visit(value, variant, root, seen, enums);
        return;
    }
    match value {
        Value::Object(fields) => {
            if let Some(properties) = node.get("properties") {
                let properties = properties.as_object().unwrap();
                let keys: BTreeSet<_> = fields.keys().cloned().collect();
                assert_eq!(keys, properties.keys().cloned().collect());
                assert_eq!(
                    keys.iter()
                        .filter(
                            |key| !(node == &root["$defs"]["Finding"] && key.as_str() == "cause")
                                && !(key.as_str() == "boundaries"
                                    && (node == &root["$defs"]["GraphMetrics"]
                                        || node == &root["$defs"]["Settings"]))
                                && !((node == &root["$defs"]["Settings"] && key.as_str() == "usage")
                                    || (node == &root["$defs"]["Thresholds"]
                                        && [
                                            "sdp_gap",
                                            "god_lines",
                                            "god_exports",
                                            "god_cohesion",
                                            "god_ce"
                                        ]
                                        .contains(&key.as_str())))
                                && !(node == &root["$defs"]["HistorySettings"]
                                    && [
                                        "coupling_min_shared",
                                        "coupling_min_degree",
                                        "coupling_same_family",
                                        "wide_commit_objects",
                                        "hotspot_min_commits",
                                        "hotspot_min_lines",
                                        "pain_min_callers",
                                        "pain_min_commits"
                                    ]
                                    .contains(&key.as_str()))
                        )
                        .cloned()
                        .collect::<BTreeSet<_>>(),
                    node["required"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|key| key.as_str().unwrap().into())
                        .collect()
                );
                assert_eq!(node["additionalProperties"], false);
                for (key, value) in fields {
                    visit(value, &properties[key], root, seen, enums);
                }
            } else {
                assert!(
                    node == &root["$defs"]["Method"]["properties"]["compilation_branches"]
                        || ["#/$defs/RuleLevel", "#/$defs/Belonging"]
                            .contains(&node["additionalProperties"]["$ref"].as_str().unwrap_or(""))
                );
                for value in fields.values() {
                    visit(value, &node["additionalProperties"], root, seen, enums);
                }
            }
        }
        Value::Array(values) => {
            for value in values {
                visit(value, &node["items"], root, seen, enums);
            }
        }
        _ => {}
    }
}

#[test]
fn saved_report_commands_reject_other_schema_versions_before_deserialization() {
    use std::process::Command;

    let examples = ["render_report", "measure_report", "validate_report", "measure"];
    let build = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "build",
            "-p",
            "bsla-report",
            "-p",
            "bsla-history",
            "--examples",
            "--locked",
            "--message-format=json",
        ])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let executables: BTreeMap<String, String> = String::from_utf8(build.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-artifact")
        .filter_map(|message| {
            Some((
                message["target"]["name"].as_str()?.to_owned(),
                message["executable"].as_str()?.to_owned(),
            ))
        })
        .collect();
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("architecture.json");
    let output = directory.path().join("output");
    for version in ["0.1.3", "1.0.0", "1.1.1", "2.0.0"] {
        let mut value = serde_json::to_value(report(ReportMode::Diff)).unwrap();
        value["schema_version"] = json!(version);
        let diff = value["diff"].as_object_mut().unwrap();
        diff.remove("methods_added");
        diff.remove("methods_changed");
        // Unsupported versions take precedence over missing fields and invalid types.
        value["head"] = json!(false);
        fs::write_text(&input, &value.to_string()).unwrap();
        let error = format!("Unsupported report schema version: found {version}, expected 1.1.0");
        assert_eq!(bsla_report::parse_report(&value.to_string()).unwrap_err(), error);
        for name in examples {
            let mut command = Command::new(&executables[name]);
            let expected = if name == "measure" {
                command.arg(directory.path()).arg(&input).arg(&output);
                format!("Error: {error}\n")
            } else if name == "validate_report" {
                command.arg(&input);
                format!(
                    "Error: {:?}\n",
                    format!(
                        "Report {} does not match the schema: {error}",
                        fs::display_path(&input)
                    )
                )
            } else {
                command.arg(&input).arg(&output);
                format!("Error: {error:?}\n")
            };
            let result = command.output().unwrap();
            assert_eq!(result.status.code(), Some(1), "{name}: {version}");
            assert_eq!(String::from_utf8(result.stderr).unwrap(), expected);
            assert_eq!(result.stdout, Vec::<u8>::new());
            assert!(
                !output.exists(),
                "{name} produced output for an unsupported version"
            );
        }
    }
}

#[test]
fn report_normalization_sorts_new_method_lists_without_losing_duplicates() {
    let mut first = report(ReportMode::Diff);
    let diff = first.diff.as_mut().unwrap();
    diff.methods_added = ["Я", "А", "А"]
        .map(|method| MethodRef {
            module: key("Модуль"),
            method: method.into(),
            line: 1,
        })
        .into();
    diff.methods_changed = ["Я", "А", "А"]
        .map(|method| MethodChange {
            module: key("Модуль"),
            method: method.into(),
            base_module: key("База"),
            base_method: method.into(),
            line: 1,
            base_line: 1,
        })
        .into();
    diff.methods_renamed = diff.methods_changed.clone();
    let mut second = first.clone();
    second.diff.as_mut().unwrap().methods_renamed.reverse();
    second.diff.as_mut().unwrap().methods_added.reverse();
    second.diff.as_mut().unwrap().methods_changed.reverse();
    first.normalize();
    second.normalize();
    assert_eq!(render_json(&first), render_json(&second));
    let diff = first.diff.unwrap();
    assert_eq!(
        diff.methods_renamed
            .iter()
            .map(|m| m.method.as_str())
            .collect::<Vec<_>>(),
        ["А", "А", "Я"]
    );
    assert_eq!(
        diff.methods_added
            .iter()
            .map(|m| m.method.as_str())
            .collect::<Vec<_>>(),
        ["А", "А", "Я"]
    );
    assert_eq!(
        diff.methods_changed
            .iter()
            .map(|m| m.method.as_str())
            .collect::<Vec<_>>(),
        ["А", "А", "Я"]
    );
}

#[test]
fn split_cause_schema_serialization_and_normalization() {
    let mut r = report(ReportMode::Diff);
    r.findings[0].cause = Some(FindingCause::ModuleSplit {
        donor: ModuleKey("Проект:CommonModule.И\u{306}мя".into()),
        parts: 8,
    });
    r.normalize();
    let value: Value = serde_json::from_str(&render_json(&r)).unwrap();
    assert_eq!(
        value["findings"][0]["cause"],
        json!({"kind":"module_split", "donor":"Проект:CommonModule.Ймя", "parts":8})
    );
    assert_eq!(serde_json::from_value::<Report>(value.clone()).unwrap(), r);
    let validator = validator();
    assert_eq!(
        validator
            .iter_errors(&value)
            .map(|e| e.to_string())
            .collect::<Vec<_>>(),
        Vec::<String>::new()
    );
    for cause in [
        json!({"kind":"unknown", "donor":"М", "parts":8}),
        json!({"kind":"module_split", "parts":8}),
        json!({"kind":"module_split", "donor":"М", "parts":-1}),
        json!({"kind":"module_split", "donor":"М", "parts":4294967296_u64}),
        json!({"kind":"module_split", "donor":"М", "parts":8, "extra":true}),
    ] {
        let mut invalid = value.clone();
        invalid["findings"][0]["cause"] = cause;
        assert!(!validator.is_valid(&invalid));
    }
    r.findings[0].cause = None;
    assert_eq!(
        serde_json::to_value(&r).unwrap()["findings"][0]["cause"],
        Value::Null
    );
}

#[test]
fn saved_reports_validate_without_reserializing_optional_cause() {
    let reports: Value = serde_json::from_str(include_str!("fixtures/reference-reports.json")).unwrap();
    let validator = validator();
    for (name, original) in reports.as_object().unwrap() {
        assert_eq!(
            validator
                .iter_errors(original)
                .map(|e| e.to_string())
                .collect::<Vec<_>>(),
            Vec::<String>::new(),
            "{name}"
        );
    }
    for name in ["info", "partial", "warnings"] {
        let original = &reports[name];
        assert_eq!(
            original["findings"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|f| f.get("cause").is_some())
                .count(),
            0
        );
        let report: Report = serde_json::from_value(original.clone()).unwrap();
        assert_eq!(
            report.findings.iter().map(|f| &f.cause).collect::<Vec<_>>(),
            vec![&None; report.findings.len()]
        );
    }
}

#[test]
fn history_details_are_required_and_invalid_values_are_rejected() {
    let mut r = report(ReportMode::Project);
    r.history = Some(HistoryInfo {
        head: "a".repeat(40),
        since: "2025-01-01".into(),
        until: "2026-01-01".into(),
        modules: vec![ModuleHistory {
            module: key("Заплаты"),
            commits: 1,
            tasks: 1,
            ..Default::default()
        }],
        ..Default::default()
    });
    let original = serde_json::to_value(&r).unwrap();
    for (pointer, field) in [
        ("/history", "pairs"),
        ("/history/modules/0", "wide_commit_share"),
        ("/history/modules/0", "hotspot"),
        ("/history/modules/0", "pain"),
    ] {
        let mut incomplete = original.clone();
        incomplete
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(!validator().is_valid(&incomplete), "{field}");
        let error = bsla_report::parse_report(&incomplete.to_string()).unwrap_err();
        assert!(error.contains(field), "{error}");
    }
    for (field, value) in [
        ("wide_commit_share", json!(-0.1)),
        ("wide_commit_share", json!(1.1)),
        ("hotspot", json!(1)),
        ("pain", json!("true")),
    ] {
        let mut invalid = original.clone();
        invalid["history"]["modules"][0][field] = value;
        assert!(!validator().is_valid(&invalid), "{field}");
    }
    assert_eq!(bsla_report::parse_report(&original.to_string()).unwrap(), r);
}

#[test]
fn component_schema_rejects_invalid_counts_pairs_and_fractions() {
    let report = coverage_reports().remove(0);
    let original = serde_json::to_value(report).unwrap();
    let validator = validator();
    assert!(validator.is_valid(&original));
    for (pointer, invalid) in [
        (
            "/head_metrics/components/components/0/objects",
            json!(4294967296_u64),
        ),
        ("/head_metrics/components/components/0/instability", json!(1.0001)),
        ("/head_metrics/components/edges/0/interface_methods", json!(-1)),
        ("/head_metrics/components/edges/0/module_pairs/0", json!(["А"])),
        ("/head_metrics/components/mutual/0", json!(["А", "Б", "В"])),
        (
            "/head_metrics/components/mutual/0",
            json!(["Рабочий:А", "Рабочий:А"]),
        ),
        ("/head_metrics/components/cycles/0", json!(["Рабочий:А"])),
        (
            "/head_metrics/components/cycles/0",
            json!(["Рабочий:А", "Рабочий:А"]),
        ),
        (
            "/head_metrics/components/contract_violations/0/contract",
            json!(false),
        ),
        ("/settings/effective/architecture/layers/0/order", json!("А")),
    ] {
        let mut value = original.clone();
        *value.pointer_mut(pointer).unwrap() = invalid;
        assert!(!validator.is_valid(&value), "{pointer}");
    }
}

#[test]
fn legacy_report_without_component_graph_is_rejected_by_both_readers() {
    // Read the saved warning report directly so missing fields stay missing.
    let text = include_str!("fixtures/incomplete-report.json");
    let original: Value = serde_json::from_str(text).unwrap();
    assert_eq!(original["schema_version"], "1.1.0");
    assert_eq!(original["head_metrics"]["components"]["components"], Value::Null);
    assert!(!validator().is_valid(&original));
    let error = bsla_report::parse_report(text).unwrap_err();
    assert!(error.contains("missing field"), "{error}");
    let complete = serde_json::to_value(coverage_reports().remove(0)).unwrap();
    for (pointer, field) in [
        ("/head_metrics/components", "components"),
        ("/head_metrics/components", "edges"),
        ("/head_metrics/components", "mutual"),
        ("/head_metrics/components", "cycles"),
        ("/head_metrics/components", "contract_violations"),
        ("/settings/effective", "architecture"),
    ] {
        let mut value = complete.clone();
        value
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(!validator().is_valid(&value), "{field}");
        let error = bsla_report::parse_report(&value.to_string()).unwrap_err();
        assert!(error.contains(&format!("missing field `{field}`")), "{error}");
    }
    for version in ["1.0.0", "1.1.1", "1.2.0", "2.0.0"] {
        let mut value = original.clone();
        value["schema_version"] = json!(version);
        assert!(!validator().is_valid(&value));
        let error = bsla_report::parse_report(&value.to_string()).unwrap_err();
        assert!(error.contains("Unsupported report schema version"), "{error}");
        assert!(!error.contains("missing field"), "{error}");
    }
}

#[test]
fn subsystem_uuid_and_subsystem_renames_are_mandatory_in_both_readers() {
    let mut report = report(ReportMode::Diff);
    report.head.subsystems = vec![Subsystem {
        uuid: "uuid".into(),
        ..Default::default()
    }];
    let value = serde_json::to_value(report).unwrap();
    assert!(validator().is_valid(&value));
    assert_eq!(
        bsla_report::parse_report(&value.to_string())
            .unwrap()
            .head
            .subsystems[0]
            .uuid,
        "uuid"
    );
    for pointer in ["/head/subsystems/0", "/diff"] {
        let field = if pointer == "/diff" {
            "subsystems_renamed"
        } else {
            "uuid"
        };
        let mut missing = value.clone();
        missing
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(
            serde_json::from_value::<Report>(missing.clone())
                .unwrap_err()
                .to_string()
                .contains(field)
        );
        assert!(!validator().is_valid(&missing));
    }
}

#[test]
fn contract_entry_modules_are_mandatory_in_both_readers() {
    let mut report = report(ReportMode::Diff);
    report
        .head_metrics
        .components
        .contract_violations
        .push(ContractViolation {
            entry_modules: vec![ModuleKey::new("Рабочий", "CommonModule.Вход", None)],
            ..Default::default()
        });
    let mut value = serde_json::to_value(report).unwrap();
    assert!(validator().is_valid(&value));
    assert_eq!(
        bsla_report::parse_report(&value.to_string())
            .unwrap()
            .head_metrics
            .components
            .contract_violations[0]
            .entry_modules,
        [ModuleKey::new("Рабочий", "CommonModule.Вход", None)]
    );
    value["head_metrics"]["components"]["contract_violations"][0]
        .as_object_mut()
        .unwrap()
        .remove("entry_modules");
    assert!(!validator().is_valid(&value));
    assert!(
        bsla_report::parse_report(&value.to_string())
            .unwrap_err()
            .contains("missing field `entry_modules`")
    );
}

#[test]
fn subsystem_quality_required_fields_are_rejected_by_schema_and_typed_reader() {
    let complete = serde_json::to_value(coverage_reports().remove(0)).unwrap();
    let validator = validator();
    for (pointer, fields) in [
        ("/settings/effective", vec!["components"]),
        (
            "/head_metrics/components",
            vec!["containers", "unplaced", "suggestions"],
        ),
        (
            "/head_metrics/components/components/0",
            vec!["groups", "mixed", "share", "dump"],
        ),
        ("/history", vec!["component_pairs", "ccp_inside_share"]),
        ("/history/pairs/0", vec!["same_component"]),
        ("/head_metrics/components/unplaced/0", vec!["hint"]),
    ] {
        for field in fields {
            let mut broken = complete.clone();
            broken
                .pointer_mut(pointer)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert!(!validator.is_valid(&broken), "{pointer}/{field}");
            let error = bsla_report::parse_report(&broken.to_string())
                .err()
                .unwrap_or_else(|| panic!("Missing {pointer}/{field}"));
            assert!(error.contains(field), "{error}");
        }
    }
}

#[test]
fn saved_diff_requires_methods_renamed_in_schema_and_typed_reader() {
    let mut value = serde_json::to_value(report(ReportMode::Diff)).unwrap();
    value["diff"].as_object_mut().unwrap().remove("methods_renamed");
    let errors: Vec<_> = validator().iter_errors(&value).map(|e| e.to_string()).collect();
    assert_eq!(
        errors
            .iter()
            .filter(|e| e.as_str() == "\"methods_renamed\" is a required property")
            .count(),
        1
    );
    assert!(
        bsla_report::parse_report(&value.to_string())
            .unwrap_err()
            .contains("missing field `methods_renamed`")
    );
}

#[test]
#[allow(clippy::needless_update)]
fn reference_fields_are_required_by_schema_and_typed_saved_report_reader() {
    let mut r = report(ReportMode::Query);
    r.query.as_mut().unwrap().reference = vec![QueryReference {
        module: key("Заплаты"),
        depth: 1,
        chain: vec![key("Заплаты"), key("Данные")],
        envy: vec![Envy {
            method: "Начать".into(),
            line: 1,
            target: key("Данные"),
            sites: 6,
            internal_sites: 1,
            ..Default::default()
        }],
        ..Default::default()
    }];
    r.head_metrics.modules[0].server_calls = vec![ServerCalls {
        method: "Начать".into(),
        line: 1,
        sites: 4,
        in_loop: 1,
        ..Default::default()
    }];
    let original = serde_json::to_value(r).unwrap();
    assert!(validator().is_valid(&original));
    for (pointer, fields) in [
        (
            "/head_metrics/modules/0",
            vec!["envy", "depth", "depth_next", "server_calls", "pass_through"],
        ),
        (
            "/settings/effective/thresholds",
            vec!["server_calls", "complexity"],
        ),
        ("/query", vec!["reference"]),
        (
            "/query/reference/0",
            vec![
                "module",
                "method",
                "depth",
                "chain",
                "callers",
                "wide_commit_share",
                "envy",
            ],
        ),
        (
            "/query/reference/0/envy/0",
            vec!["method", "line", "target", "sites", "internal_sites"],
        ),
        (
            "/head_metrics/modules/0/server_calls/0",
            vec!["method", "line", "sites", "in_loop"],
        ),
    ] {
        for field in fields {
            let mut v = original.clone();
            v.pointer_mut(pointer)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert!(!validator().is_valid(&v), "{pointer}.{field}");
            assert!(
                bsla_report::parse_report(&v.to_string())
                    .unwrap_err()
                    .contains(&format!("missing field `{field}`")),
                "{pointer}.{field}"
            );
        }
    }
    for (pointer, bad) in [
        ("/head_metrics/modules/0/depth", json!(-1)),
        (
            "/head_metrics/modules/0/pass_through",
            json!(u64::from(u32::MAX) + 1),
        ),
        ("/query/reference/0/wide_commit_share", json!(1.1)),
        ("/query/reference/0/wide_commit_share", json!(-0.1)),
        ("/query/reference/0/envy/0/line", json!(0)),
        ("/head_metrics/modules/0/server_calls/0/line", json!(0)),
    ] {
        let mut v = original.clone();
        *v.pointer_mut(pointer).unwrap() = bad;
        assert!(!validator().is_valid(&v), "{pointer}");
    }
}

#[test]
fn reference_declaration_boundaries_and_branches_are_required_by_both_readers() {
    let mut value = serde_json::to_value(report(ReportMode::Project)).unwrap();
    value["head"]["modules"][0]["methods"][0]["compilation_branches"] = json!({"42": 1});
    assert!(validator().is_valid(&value));
    assert_eq!(
        bsla_report::parse_report(&value.to_string())
            .unwrap()
            .head
            .modules[0]
            .methods[0]
            .compilation_branches,
        BTreeMap::from([(42, 1)])
    );
    for field in ["header_end_line", "compilation_branches"] {
        let mut missing = value.clone();
        missing["head"]["modules"][0]["methods"][0]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(!validator().is_valid(&missing));
        assert!(
            bsla_report::parse_report(&missing.to_string())
                .unwrap_err()
                .contains(field)
        );
    }
    value["head"]["modules"][0]["methods"][0]["compilation_branches"] = json!({"42": -1});
    assert!(!validator().is_valid(&value));
}

#[test]
fn placement_basis_and_part_users_are_required_and_validate_all_nested_fields() {
    let original = serde_json::to_value(coverage_reports().remove(0)).unwrap();
    for path in [
        "/head_metrics/components/unplaced/0/hint/basis",
        "/head_metrics/components/components/0/group_users",
        "/head_metrics/components/components/0/group_users/0/0/component",
        "/head_metrics/components/components/0/group_users/0/0/sites",
    ] {
        let (parent, field) = path.rsplit_once('/').unwrap();
        let mut missing = original.clone();
        missing
            .pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(!validator().is_valid(&missing), "{path}");
        assert!(
            serde_json::from_value::<Report>(missing)
                .unwrap_err()
                .to_string()
                .contains(field)
        );
    }
    for (path, value) in [
        ("/head_metrics/components/unplaced/0/hint/basis", json!("other")),
        (
            "/head_metrics/components/components/0/group_users/0/0/sites",
            json!(-1),
        ),
        (
            "/head_metrics/components/components/0/group_users/0/0/sites",
            json!(4294967296_u64),
        ),
    ] {
        let mut broken = original.clone();
        *broken.pointer_mut(path).unwrap() = value;
        assert!(!validator().is_valid(&broken), "{path}");
    }
}

#[test]
fn typed_reading_rejects_misaligned_groups_and_users_before_normalization() {
    for extra_users in [false, true] {
        let mut r = Report {
            schema_version: SCHEMA_VERSION.into(),
            ..Default::default()
        };
        r.head_metrics.components.components.push(ComponentMetrics {
            groups: vec![vec!["А".into()], vec!["Б".into(), "В".into()]],
            group_users: if extra_users {
                vec![vec![], vec![], vec![]]
            } else {
                vec![vec![GroupUser {
                    component: ComponentKey::new("П", "ДляА"),

                    ..Default::default()
                }]]
            },
            ..Default::default()
        });
        let text = render_json(&r);
        assert!(
            bsla_report::parse_report(&text)
                .unwrap_err()
                .contains("group_users must have the same length as groups")
        );
        assert!(
            serde_json::from_str::<Report>(&text)
                .unwrap_err()
                .to_string()
                .contains("group_users")
        );
    }
    let mut r = Report {
        schema_version: SCHEMA_VERSION.into(),
        ..Default::default()
    };
    r.head_metrics.components.components.push(ComponentMetrics {
        groups: vec![vec!["А".into()], vec!["Б".into(), "В".into()]],
        group_users: vec![
            vec![GroupUser {
                component: ComponentKey::new("П", "ДляА"),

                ..Default::default()
            }],
            vec![],
        ],
        ..Default::default()
    });
    let mut parsed = bsla_report::parse_report(&render_json(&r)).unwrap();
    parsed.normalize();
    assert_eq!(
        parsed.head_metrics.components.components[0].group_users[1][0].component,
        ComponentKey::new("П", "ДляА")
    );
}
