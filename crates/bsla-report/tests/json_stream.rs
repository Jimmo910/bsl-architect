#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Stream `architecture.json` one token at a time. The bytes must match both
//! renderers, and no write may exceed the longest escaped JSON string.

mod common;

use bsla_core::*;
use bsla_report::{render_json, render_json_pretty, write_json};
use serde_json::Value;

/// Record the bytes and the size of the largest individual write.
#[derive(Default)]
struct Recorder {
    bytes: Vec<u8>,
    largest: usize,
}

impl std::io::Write for Recorder {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.largest = self.largest.max(buf.len());
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn written(report: &Report, pretty: bool) -> Recorder {
    let mut recorder = Recorder::default();
    write_json(report, pretty, &mut recorder).unwrap();
    recorder
}

/// Length of the longest serialized JSON string (key or value), including quotes.
fn longest_string(value: &Value) -> usize {
    let quoted = |text: &str| serde_json::to_string(text).unwrap().len();
    match value {
        Value::String(text) => quoted(text),
        Value::Array(items) => items.iter().map(longest_string).max().unwrap_or(0),
        Value::Object(fields) => fields
            .iter()
            .map(|(key, item)| quoted(key).max(longest_string(item)))
            .max()
            .unwrap_or(0),
        _ => 0,
    }
}

#[test]
fn streamed_json_is_byte_identical_to_rendered_json_in_both_formats() {
    for mode in [ReportMode::Project, ReportMode::Diff, ReportMode::Query] {
        let report = common::report(mode);
        assert_eq!(written(&report, false).bytes, render_json(&report).into_bytes());
        assert_eq!(
            written(&report, true).bytes,
            render_json_pretty(&report).into_bytes()
        );
    }
}

#[test]
fn json_reaches_the_writer_token_by_token_not_as_one_document() {
    let report = common::report(ReportMode::Diff);
    let recorder = written(&report, false);
    let document: Value = serde_json::from_slice(&recorder.bytes).unwrap();
    let bound = longest_string(&document);
    assert!(
        recorder.largest <= bound,
        "largest write: {} bytes, longest JSON string: {bound} bytes",
        recorder.largest
    );
    // The document is large enough that a single write would exceed the bound.
    assert!(recorder.bytes.len() > 4 * bound);
}
