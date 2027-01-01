//! MR comment with verdict, findings, table and details.
use bsla_core::*;
use std::cell::OnceCell;
use std::cmp::Reverse;

mod build_count;
#[path = "comment_names.rs"]
mod comment_names;
mod compact;
mod footer;
mod group_causes;
mod group_exports;
mod group_unplaced;
mod markdown;
mod options;
mod presentation;
mod sites;
mod table;
mod verdict;

#[cfg(test)]
use build_count::SECTION_BUILDS;
use build_count::record_build;
use comment_names::Names;
use compact::compact_comment;
use footer::footer;
pub(crate) use markdown::code;
use markdown::{
    advice_paragraph, bounded_markdown, clip, details, omitted_item, omitted_paragraph, paragraph, text,
    warning_item,
};
pub use options::{COMMENT_MARKER, CommentOptions};
use presentation::presentation;
use sites::{sites, warning};
#[cfg(test)]
use std::collections::BTreeMap;
use table::table;
use verdict::{WARNINGS_HEADING, opening, query_summary};

const INFO_WITH_SITES: &[&str] = &["export-changed", "subsystem-cycle", "architecture"];

/// Render the verdict, findings, table and details.
/// Keep the first five blocking findings and details when shortening.
pub fn render_comment(report: &Report, options: &CommentOptions) -> String {
    let names = Names::new(report);
    let presented = presentation(report);
    let mut findings: Vec<_> = presented.iter().collect();
    findings.sort_by_key(|f| {
        (
            f.module.as_ref().map(|k| name::fold(&names.label(k))),
            &f.rule,
            Reverse(f.value),
            &f.message,
            *f,
        )
    });
    let parts = Parts::new(report, options, &names, &findings);
    let mut shrink = Shrink::Full;
    loop {
        let result = parts.assemble(shrink);
        if result.chars().count() <= options.max_chars {
            return result;
        }
        let Some(next) = shrink.next() else {
            return compact_comment(report, options, &parts.blocks, &parts.warnings);
        };
        shrink = next;
    }
}

/// Ordered steps for fitting a comment within its length limit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Shrink {
    Full,
    NoTable,
    NoInfo,
    FewWarnings,
    FewBlocks,
    CompactService,
    Compact,
}

impl Shrink {
    /// Return the next shortening step or `None` when exhausted.
    fn next(self) -> Option<Self> {
        Some(match self {
            Self::Full => Self::NoTable,
            Self::NoTable => Self::NoInfo,
            Self::NoInfo => Self::FewWarnings,
            Self::FewWarnings => Self::FewBlocks,
            Self::FewBlocks => Self::CompactService,
            Self::CompactService => Self::Compact,
            Self::Compact => return None,
        })
    }

    fn table_visible(self) -> bool {
        self < Self::NoTable
    }

    fn info_visible(self) -> bool {
        self < Self::NoInfo
    }

    fn warn_limit(self) -> usize {
        if self < Self::FewWarnings { 20 } else { 5 }
    }

    fn block_limit(self) -> usize {
        if self < Self::FewBlocks { 20 } else { 5 }
    }

    fn compact_service(self) -> bool {
        self >= Self::CompactService
    }

    fn compact(self) -> bool {
        self >= Self::Compact
    }
}

/// Build expensive comment sections lazily once per render.
struct Parts<'a> {
    report: &'a Report,
    options: &'a CommentOptions,
    names: &'a Names<'a>,
    blocks: Vec<&'a Finding>,
    warnings: Vec<&'a Finding>,
    infos: Vec<&'a Finding>,
    prefix: String,
    query: String,
    table: String,
    service: String,
    block_rows: OnceCell<Vec<String>>,
    warning_rows: OnceCell<Vec<String>>,
    info: OnceCell<String>,
    compact_footer: OnceCell<String>,
    project: OnceCell<String>,
}

impl<'a> Parts<'a> {
    fn new(
        report: &'a Report,
        options: &'a CommentOptions,
        names: &'a Names<'a>,
        findings: &[&'a Finding],
    ) -> Self {
        let level = |level: Level| -> Vec<&'a Finding> {
            findings.iter().copied().filter(|f| f.level == level).collect()
        };
        let blocks = level(Level::Block);
        let warnings = level(Level::Warn);
        Self {
            report,
            options,
            names,
            prefix: opening(report, &blocks, warnings.len()),
            query: query_summary(report),
            table: table(report, names),
            service: footer(report, options, false),
            blocks,
            warnings,
            infos: level(Level::Info),
            block_rows: OnceCell::new(),
            warning_rows: OnceCell::new(),
            info: OnceCell::new(),
            compact_footer: OnceCell::new(),
            project: OnceCell::new(),
        }
    }

    fn assemble(&self, shrink: Shrink) -> String {
        let mut result = self.prefix.clone();
        if self.report.mode == ReportMode::Project {
            result.push_str(self.project());
        }
        result.push_str(&self.query);
        result.push_str(&self.block_section(shrink));
        result.push_str(&self.warning_section(shrink));
        result.push_str(&self.checks_section());
        if shrink.info_visible() && !self.infos.is_empty() {
            result.push_str(self.info());
        }
        if shrink.table_visible() && self.report.mode == ReportMode::Diff {
            result.push_str(&self.table);
        }
        result.push_str(if shrink.compact_service() {
            self.compact_footer()
        } else {
            &self.service
        });
        result
    }

    fn project(&self) -> &str {
        self.project.get_or_init(|| crate::summary::families(self.report))
    }

    fn compact_footer(&self) -> &str {
        self.compact_footer
            .get_or_init(|| footer(self.report, self.options, true))
    }

    fn block_section(&self, shrink: Shrink) -> String {
        let mut result = String::new();
        for (index, f) in self.blocks.iter().take(shrink.block_limit()).enumerate() {
            if shrink.compact() {
                result.push_str(&clipped_block(f));
            } else {
                result.push_str(&self.block_rows()[index]);
            }
        }
        if self.blocks.len() > shrink.block_limit() {
            result.push_str(&omitted_paragraph(self.blocks.len() - shrink.block_limit()));
        }
        result
    }

    fn block_rows(&self) -> &[String] {
        self.block_rows.get_or_init(|| self.build_block_rows())
    }

    fn build_block_rows(&self) -> Vec<String> {
        record_build("blocks");
        self.blocks.iter().take(20).map(|f| self.block_row(f)).collect()
    }

    fn block_row(&self, f: &Finding) -> String {
        let advice = f.advice.as_deref().map(|s| bounded_markdown(s, 200));
        let mut row = paragraph(&bounded_markdown(
            &f.message,
            bsla_core::boundaries::FINDING_TEXT_LIMIT
                .saturating_sub(advice.as_ref().map_or(0, |s| s.chars().count() + 24)),
        ));
        row.push_str(&sites(self.report, self.names, &f.sites));
        if let Some(advice) = &advice {
            row.push_str(&advice_paragraph(advice));
        }
        row
    }

    fn warning_section(&self, shrink: Shrink) -> String {
        if self.warnings.is_empty() {
            return String::new();
        }
        let mut result = String::from(WARNINGS_HEADING);
        for (index, f) in self.warnings.iter().take(shrink.warn_limit()).enumerate() {
            if shrink.compact() {
                result.push_str(&warning_item(&text(&clip(&f.message, 90))));
            } else {
                result.push_str(&self.warning_rows()[index]);
            }
        }
        if self.warnings.len() > shrink.warn_limit() {
            result.push_str(&omitted_item(self.warnings.len() - shrink.warn_limit()));
        }
        result.push('\n');
        result
    }

    fn warning_rows(&self) -> &[String] {
        self.warning_rows.get_or_init(|| self.build_warning_rows())
    }

    fn build_warning_rows(&self) -> Vec<String> {
        record_build("warnings");
        self.warnings
            .iter()
            .take(20)
            .map(|f| warning_item(&warning(self.report, self.names, f)))
            .collect()
    }

    fn checks_section(&self) -> String {
        if self.report.checks.is_empty() {
            return String::new();
        }
        let mut result = String::from("🟢 **Passed checks**\n\n");
        for check in &self.report.checks {
            result.push_str(&check_item(&check.text));
        }
        result.push('\n');
        result
    }

    fn info(&self) -> &str {
        self.info.get_or_init(|| self.build_info())
    }

    fn info_item(&self, f: &Finding) -> String {
        let message = if INFO_WITH_SITES.contains(&f.rule.as_str()) {
            warning(self.report, self.names, f)
        } else {
            bounded_markdown(&f.message, 594)
        };
        format!("- {message}\n")
    }

    fn build_info(&self) -> String {
        record_build("info");
        let mut body = self
            .infos
            .iter()
            .take(20)
            .map(|f| self.info_item(f))
            .collect::<String>();
        if self.infos.len() > 20 {
            body.push_str(&omitted_item(self.infos.len() - 20));
        }
        details(&format!("For information: {}", self.infos.len()), &body)
    }
}

fn check_item(check: &str) -> String {
    format!("- 🟢 {}\n", text(check))
}

// Without advice, omit the action line and give its space to the message.
fn clipped_block(f: &Finding) -> String {
    f.advice.as_deref().map_or_else(
        || paragraph(&text(&clip(&f.message, 180 + 90))),
        |advice| paragraph(&text(&clip(&f.message, 180))) + &advice_paragraph(&text(&clip(advice, 90))),
    )
}

#[cfg(test)]
#[path = "comment_coverage_tests.rs"]
mod coverage_tests;

#[cfg(test)]
#[path = "comment_text_tests.rs"]
mod text_contract_tests;

#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod comment_text_guard;
#[cfg(test)]
use comment_text_guard::violations;

#[cfg(test)]
#[path = "comment_text_guard.rs"]
mod guard_coverage;

#[cfg(test)]
mod placement_compact_tests {
    use super::*;

    #[test]
    fn compact_cohesion_uses_the_common_advice_renderer_even_when_the_message_is_clipped() {
        // The renderer displays any supplied advice.
        // The subsystem cohesion rule includes the action in its message instead.
        let advice = "Check the parts.";
        for (rule, prefix, action_in_message) in [
            ("subsystem-cohesion", String::new(), true),
            ("subsystem-cohesion", "More details. ".repeat(30), true),
            ("no-subsystem", String::new(), false),
        ] {
            let finding = Finding {
                rule: rule.into(),
                message: if action_in_message {
                    format!("{prefix}Action: {advice}")
                } else {
                    "Object has no component.".into()
                },
                advice: Some(advice.into()),
                ..Default::default()
            };
            let rendered = compact_comment(
                &Report::default(),
                &CommentOptions {
                    artifacts_url: None,
                    max_chars: 60_000,
                },
                &[&finding],
                &[],
            );
            assert_eq!(
                rendered.matches(advice).count(),
                if action_in_message && prefix.is_empty() {
                    2
                } else {
                    1
                },
                "{rendered}"
            );
            assert_eq!(rendered.matches("**What to do:**").count(), 1);
        }
    }

    #[test]
    fn compact_cohesion_without_advice_keeps_the_action_in_the_text_and_prints_no_action_line() {
        // Keep the action in the message exactly once when advice is absent.
        let action = "Action: move the related part to a separate subsystem.";
        for (prefix, action_kept) in [(String::new(), 1), ("More details. ".repeat(30), 0)] {
            let finding = Finding {
                rule: "subsystem-cohesion".into(),
                message: format!("{prefix}{action}"),
                advice: None,
                ..Default::default()
            };
            let rendered = compact_comment(
                &Report::default(),
                &CommentOptions {
                    artifacts_url: None,
                    max_chars: 60_000,
                },
                &[&finding],
                &[],
            );
            assert_eq!(rendered.matches(action).count(), action_kept, "{rendered}");
            assert_eq!(
                rendered.matches("move the related part").count(),
                action_kept,
                "{rendered}"
            );
            assert_eq!(rendered.matches("What to do").count(), 0, "{rendered}");
            assert_eq!(rendered.matches("check calls").count(), 0, "{rendered}");
        }
    }

    fn compact_block(message: &str, advice: Option<&str>) -> Finding {
        Finding {
            rule: "subsystem-cohesion".into(),
            level: Level::Block,
            title: "Violation".into(),
            message: message.into(),
            advice: advice.map(Into::into),
            sites: vec![SiteRef {
                file: "Расширение/src/CommonModules/Клиент/Module.bsl".into(),
                line: 7,
            }],
            ..Default::default()
        }
    }

    fn render_compact_comment_of(finding: &Finding, max_chars: usize) -> String {
        let mut report = Report::default();
        report.findings.push(finding.clone());
        compact_comment(
            &report,
            &CommentOptions {
                artifacts_url: None,
                max_chars,
            },
            &[finding],
            &[],
        )
    }

    /// Find the longest `render_comment` output without sites.
    /// This exercises its compact view before the `compact_comment` fallback.
    fn render_comment_in_compact_view(finding: &Finding) -> String {
        let mut report = Report::default();
        report.findings.push(finding.clone());
        let render = |max_chars: usize| {
            render_comment(
                &report,
                &CommentOptions {
                    artifacts_url: None,
                    max_chars,
                },
            )
        };
        let full = render(60_000);
        assert!(full.contains("line 7"), "{full}");
        (0..full.chars().count())
            .rev()
            .map(render)
            .find(|rendered| !rendered.contains("line 7"))
            .expect("compact view is reachable")
    }

    #[test]
    fn compact_view_without_advice_has_no_action_line_and_the_text_gets_the_advice_length() {
        // Without advice, the message gets all 270 characters (180 + 90).
        let message = "é".repeat(300);
        let rendered = render_comment_in_compact_view(&compact_block(&message, None));
        assert!(
            rendered.contains(&format!("{}…\n\n", "é".repeat(270))),
            "{rendered}"
        );
        assert!(!rendered.contains(&"é".repeat(271)), "{rendered}");
        assert_eq!(rendered.matches("What to do").count(), 0, "{rendered}");
        assert_eq!(
            rendered.matches("check the listed sites").count(),
            0,
            "{rendered}"
        );
        // A message between 180 and 270 characters fits in full.
        let short = "é".repeat(250);
        let rendered = render_comment_in_compact_view(&compact_block(&short, None));
        assert!(rendered.contains(&format!("{short}\n\n")), "{rendered}");
        assert_eq!(rendered.matches("What to do").count(), 0, "{rendered}");
        // Keep the action at the end of a short message.
        let action = "Action: move the related part to a separate subsystem.";
        let rendered =
            render_comment_in_compact_view(&compact_block(&format!("{} {action}", "é".repeat(150)), None));
        assert_eq!(rendered.matches(action).count(), 1, "{rendered}");
        assert_eq!(rendered.matches("What to do").count(), 0, "{rendered}");
    }

    #[test]
    fn compact_view_with_advice_keeps_the_previous_output() {
        // With advice, reserve 180 characters for text and 90 for the action line.
        let advice = "Check the parts.";
        let rendered = render_comment_in_compact_view(&compact_block(&"é".repeat(300), Some(advice)));
        assert!(
            rendered.contains(&format!("{}…\n\n**What to do:** {advice}\n\n", "é".repeat(180))),
            "{rendered}"
        );
        assert_eq!(rendered.matches("What to do").count(), 1, "{rendered}");
    }

    #[test]
    fn fallback_compact_comment_without_advice_gives_the_text_the_advice_length() {
        // The fallback reserves 240 characters for text and 80 for advice.
        // Without advice, bounded_text keeps 319 characters and an ellipsis.
        let rendered = render_compact_comment_of(&compact_block(&"é".repeat(300), None), 60_000);
        assert!(
            rendered.contains(&format!("{}\n\n", "é".repeat(300))),
            "{rendered}"
        );
        assert_eq!(rendered.matches("What to do").count(), 0, "{rendered}");
        assert_eq!(rendered.matches("check calls").count(), 0, "{rendered}");
        let rendered = render_compact_comment_of(&compact_block(&"é".repeat(400), None), 60_000);
        assert!(
            rendered.contains(&format!("{}…\n\n", "é".repeat(319))),
            "{rendered}"
        );
        assert!(!rendered.contains(&"é".repeat(320)), "{rendered}");
        assert_eq!(rendered.matches("What to do").count(), 0, "{rendered}");
        // Messages up to 240 characters still fit in full.
        let rendered = render_compact_comment_of(&compact_block(&"é".repeat(200), None), 60_000);
        assert!(
            rendered.contains(&format!("{}\n\n", "é".repeat(200))),
            "{rendered}"
        );
    }

    #[test]
    fn fallback_compact_comment_with_advice_keeps_the_previous_output() {
        let advice = "Check the parts.";
        let rendered = render_compact_comment_of(&compact_block(&"é".repeat(300), Some(advice)), 60_000);
        assert!(
            rendered.contains(&format!("{}…\n\n**What to do:** {advice}\n\n", "é".repeat(239))),
            "{rendered}"
        );
        assert_eq!(rendered.matches("What to do").count(), 1, "{rendered}");
    }
}
