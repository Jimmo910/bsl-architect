//! Finding text on the map.
use super::model;
use bsla_core::{Finding, Level, Report};
use serde_json::{Value, json};

fn finding(rule: &str, title: &str, message: &str, advice: Option<&str>) -> Finding {
    Finding {
        rule: rule.into(),
        level: Level::Warn,
        title: title.into(),
        message: message.into(),
        advice: advice.map(Into::into),
        ..Default::default()
    }
}

#[test]
fn map_findings_drop_the_reference_words_and_keep_unshortened_text_byte_for_byte() {
    // Keep "and N more" when removing the map link. Leave unabridged text intact.
    let report = Report {
        findings: vec![
            finding(
                "unused-export",
                "Rules: `А` and 2 more - see the full architecture map",
                "New calls: `А`, `Б`, `В` and 7 more - see the full architecture map",
                Some("Check call sites: `А` and 3 more - see the full architecture map"),
            ),
            finding(
                "no-subsystem",
                "Object without a subsystem",
                "New object `Document.Заказ` belongs to no subsystem. Description ... - see the full architecture map",
                None,
            ),
            finding(
                "ce",
                "Coupling increased",
                "New calls: `А`, `Б`; and another word.",
                Some("Check: `А`."),
            ),
        ],
        ..Default::default()
    };
    let page = model(&report);
    let rows = page["findings"].as_array().unwrap();
    let parts_text = |row: &Value, key: &str| {
        row[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|part| part[1].as_str().unwrap())
            .collect::<String>()
    };
    assert_eq!(rows[0]["title"], "Rules: `А` and 2 more");
    assert_eq!(rows[0]["message"], "New calls: `А`, `Б`, `В` and 7 more");
    assert_eq!(rows[0]["advice"], "Check call sites: `А` and 3 more");
    assert!(parts_text(&rows[0], "message_parts").ends_with(" and 7 more"));
    assert!(parts_text(&rows[0], "advice_parts").ends_with(" and 3 more"));
    assert_eq!(
        rows[1]["message"],
        "New object `Document.Заказ` belongs to no subsystem. Description ..."
    );
    assert!(rows[1]["advice_parts"].is_null());
    // Preserve every byte of unabridged text, including its parts.
    assert_eq!(rows[2]["title"], "Coupling increased");
    assert_eq!(rows[2]["message"], "New calls: `А`, `Б`; and another word.");
    assert_eq!(rows[2]["advice"], "Check: `А`.");
    assert_eq!(
        rows[2]["message_parts"],
        json!(bsla_core::label::prose_parts(
            "New calls: `А`, `Б`; and another word."
        ))
    );
    for row in rows {
        assert!(
            !row.to_string().contains("see the full architecture map"),
            "{row}"
        );
    }
    // The projection works on a copy, leaving JSON and comment data intact.
    assert!(
        report.findings[0]
            .message
            .ends_with(" and 7 more - see the full architecture map")
    );
    assert!(
        report.findings[0]
            .advice
            .as_deref()
            .unwrap()
            .ends_with(" and 3 more - see the full architecture map")
    );
}
