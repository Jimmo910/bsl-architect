use bsla_core::Report;
use serde::Deserialize;

/// Check the stored version before deserializing typed report sections.
pub fn validate_report_version(value: &serde_json::Value) -> Result<(), String> {
    bsla_core::validate_schema_version(value.get("schema_version").and_then(serde_json::Value::as_str))
}

/// Read JSON reports using the current schema version only.
pub fn parse_report(text: &str) -> Result<Report, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|error| format!("Invalid JSON: {error}"))?;
    validate_report_version(&value)?;
    let required_sections: &[&str] = match value.get("mode").and_then(serde_json::Value::as_str) {
        Some("diff") => &["base", "base_metrics", "diff"],
        Some("query") => &["query"],
        _ => &[],
    };
    for field in required_sections {
        if value.get(field).is_none_or(serde_json::Value::is_null) {
            return Err(format!(
                "Invalid report: required section `{field}` is missing or null"
            ));
        }
    }
    Report::deserialize(&value).map_err(|error| {
        if error.to_string().contains("missing field `") {
            return format!("Invalid report: {error}");
        }
        let field = crate::required::missing_field(&value);
        match field {
            Some(field) => format!("Invalid report: missing field `{field}`, {error}"),
            None => format!("Invalid report: {error}"),
        }
    })
}

/// Serialize compact JSON with one trailing newline.
/// Call `Report::normalize` first for stable collection order.
#[allow(clippy::expect_used)]
pub fn render_json(report: &Report) -> String {
    // Report uses derived serialization and string keys without I/O.
    // An error here indicates that core types broke those assumptions.
    let mut json = serde_json::to_string(report).expect("Report must serialize");
    json.push('\n');
    json
}

/// Serialize with two-space indentation and a trailing newline.
#[allow(clippy::expect_used)]
pub fn render_json_pretty(report: &Report) -> String {
    let mut json = serde_json::to_string_pretty(report).expect("Report must serialize");
    json.push('\n');
    json
}

/// Stream the output of `render_json` or `render_json_pretty`
/// without allocating one string for the entire report.
pub fn write_json(report: &Report, pretty: bool, writer: &mut dyn std::io::Write) -> std::io::Result<()> {
    if pretty {
        serde_json::to_writer_pretty(&mut *writer, report)?;
    } else {
        serde_json::to_writer(&mut *writer, report)?;
    }
    writer.write_all(b"\n")
}

/// Return the embedded JSON Schema 2020-12 for the full report.
pub fn schema() -> &'static str {
    include_str!("../../../schema/report.schema.json")
}
