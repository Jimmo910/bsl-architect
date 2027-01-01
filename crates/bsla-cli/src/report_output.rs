//! Stream `architecture.json` and publish it atomically in the output directory.
//!
//! Stream large reports to avoid keeping the entire JSON string in memory. Write to a sibling temporary file and
//! rename it into place so interrupted writes never expose a partial report.

use anyhow::Result;
use bsla_core::{Report, fs};
use std::{io::Write, path::Path};

/// Write both compact and `--pretty-json` output to `<out>/architecture.json` here.
pub(crate) fn write_architecture_json(out: &Path, report: &Report, pretty: bool) -> Result<()> {
    fs::write_stream(out.join("architecture.json"), |writer| {
        write_report_json(report, pretty, writer)
    })
}

/// Stream JSON tokens to the sink. The bytes match `serde_json::to_string` or `to_string_pretty` followed by a
/// newline.
fn write_report_json(report: &Report, pretty: bool, writer: &mut dyn Write) -> std::io::Result<()> {
    bsla_report::write_json(report, pretty, writer)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::pipeline::report_samples;
    use bsla_core::{Finding, Level};

    /// Limit individual writes so a multi-megabyte report cannot arrive in a single chunk.
    const LARGEST_WRITE: usize = 64 * 1024;

    /// Record the bytes and the longest individual write.
    #[derive(Default)]
    struct Recorder {
        bytes: Vec<u8>,
        largest: usize,
    }

    impl Write for Recorder {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.largest = self.largest.max(buf.len());
            self.bytes.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Build a multi-megabyte report with twenty thousand long findings.
    fn large_report() -> Report {
        let mut report = report_samples::diff_report();
        report.findings = (0..20_000)
            .map(|index| Finding {
                rule: "ce".into(),
                level: Level::Warn,
                message: format!("Outgoing coupling {index} exceeds the current threshold. ").repeat(4),
                ..Default::default()
            })
            .collect();
        report
    }

    /// Serialize the entire document and append a newline for comparison.
    fn whole_document(report: &Report, pretty: bool) -> Vec<u8> {
        let mut text = if pretty {
            serde_json::to_string_pretty(report)
        } else {
            serde_json::to_string(report)
        }
        .unwrap();
        text.push('\n');
        text.into_bytes()
    }

    #[test]
    fn report_reaches_the_sink_in_small_pieces_with_the_bytes_of_the_whole_document_in_both_formats() {
        let report = large_report();
        for pretty in [false, true] {
            let mut sink = Recorder::default();
            write_report_json(&report, pretty, &mut sink).unwrap();
            let expected = whole_document(&report, pretty);
            assert!(
                sink.bytes.len() > 4_000_000,
                "report of {} bytes is too small for this test",
                sink.bytes.len()
            );
            assert!(
                sink.largest <= LARGEST_WRITE,
                "pretty={pretty}: longest write was {} bytes out of {}",
                sink.largest,
                sink.bytes.len()
            );
            assert!(
                sink.bytes == expected,
                "pretty={pretty}: bytes differ from whole-document serialization"
            );
        }
    }

    #[test]
    fn architecture_json_file_has_the_bytes_of_the_whole_document_and_is_the_only_file_written() {
        let directory = tempfile::tempdir().unwrap();
        let out = directory.path().join("output");
        let report = report_samples::diff_report();
        for pretty in [false, true] {
            write_architecture_json(&out, &report, pretty).unwrap();
            assert_eq!(
                std::fs::read(out.join("architecture.json")).unwrap(),
                whole_document(&report, pretty)
            );
            let names: Vec<_> = std::fs::read_dir(&out)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            assert_eq!(names, ["architecture.json"]);
        }
    }
}
