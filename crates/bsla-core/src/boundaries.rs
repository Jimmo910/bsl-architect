//! Interface boundary data shared by all comparison modes.
use crate::ModuleKey;
use serde::{Deserialize, Serialize};

/// Call site for an internal exported method in another module.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct BoundaryCall {
    pub from: ModuleKey,
    pub to: ModuleKey,
    pub file: String,
    pub line: u32,
    pub method: String,
    pub test: bool,
    #[serde(deserialize_with = "crate::required::value")]
    pub exempt: Option<String>,
}

/// Suffix pointing to the full architecture map, including its separator.
/// The HTML map strips this suffix from shortened text.
pub const MAP_REFERENCE: &str = " - see the full architecture map";

/// Select the singular or plural form for a count.
pub fn counted_word(count: usize, forms: [&str; 2]) -> &str {
    if count == 1 { forms[0] } else { forms[1] }
}

/// Round to the requested number of decimal places.
pub fn decimal(value: f64, precision: usize) -> String {
    let scale = 10.0_f64.powf(f64::from(u32::try_from(precision).unwrap_or(u32::MAX)));
    let rounded = (value * scale).round() / scale;
    format!("{rounded:.precision$}")
}

/// A fraction expressed as integer counts or a ratio.
pub enum Percentage {
    Counts(u64, u64),
    Share(f64),
}

impl From<f64> for Percentage {
    fn from(share: f64) -> Self {
        Self::Share(share)
    }
}

/// Display value for a zero denominator.
pub const UNDEFINED_SHARE: &str = "—";

/// Format a percentage to one decimal place.
/// A zero denominator yields `UNDEFINED_SHARE`.
pub fn percent(value: impl Into<Percentage>) -> String {
    let value = match value.into() {
        Percentage::Share(share) => decimal(share * 100.0, 1),
        Percentage::Counts(_, 0) => return UNDEFINED_SHARE.into(),
        Percentage::Counts(part, total) => {
            let tenths = (u128::from(part) * 1000 + u128::from(total) / 2) / u128::from(total);
            format!("{}.{:01}", tenths / 10, tenths % 10)
        }
    };
    format!("{value}%")
}

/// Round integer counts to tenths of a percent without floating-point error.
pub fn ratio_percent(part: u64, total: u64) -> String {
    percent(Percentage::Counts(part, total))
}

/// Heading for the history line.
const HISTORY_TITLE: &str = "History";

/// Show the history window and coverage in comments, summaries and stderr.
///
/// Omit the heading when the reason already starts with it.
pub fn history_status(info: Option<&crate::HistoryInfo>, note: Option<&str>) -> String {
    let Some(h) = info else {
        let reason = note.unwrap_or("no data").replace(['\r', '\n'], " ");
        let line = if reason.starts_with(HISTORY_TITLE) {
            format!("{reason}.")
        } else {
            format!("{HISTORY_TITLE}: {reason}.")
        };
        return bounded_prose(&line, 300);
    };
    format!(
        "History: {} to {}. Commits: {} total, {} included, {}/{} with a task number ({}).",
        h.since,
        h.until,
        h.commits_total,
        h.commits_used,
        h.commits_with_task,
        h.commits_used,
        ratio_percent(u64::from(h.commits_with_task), u64::from(h.commits_used))
    )
}

/// Capitalize the first character of a sentence.
///
/// Use this for analyzer prose. A leading backtick or other nonletter
/// leaves the text intact, preserving the spelling of BSL identifiers.
pub fn sentence_start(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Fit as many entries as possible while keeping the exact remainder count.
pub fn short_list_with_budget(items: &[String], limit: usize, budget: usize) -> String {
    for shown in (0..=limit.min(items.len())).rev() {
        let text = short_list(items, shown);
        if text.chars().count() <= budget {
            return text;
        }
    }
    short_list(items, 0)
}

/// Show the first entries in caller order and count the rest.
pub fn short_list(items: &[String], limit: usize) -> String {
    short_list_separated(items, limit, ", ")
}

/// Separate compound entries with an explicit delimiter.
pub fn short_list_separated(items: &[String], limit: usize, separator: &str) -> String {
    let mut text = items
        .iter()
        .take(limit)
        .cloned()
        .collect::<Vec<_>>()
        .join(separator);
    if items.len() > limit {
        if !text.is_empty() {
            text.push(' ');
        }
        text = format!("{text}and {} more", items.len() - limit);
    }
    text
}

/// Shorten prose without splitting code spans and link to the full data.
pub fn bounded_prose(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.into();
    }
    let suffix = format!("...{MAP_REFERENCE}")
        .chars()
        .take(limit)
        .collect::<String>();
    let budget = limit.saturating_sub(suffix.chars().count() + 1);
    let mut result = String::new();
    let mut depth = 0_usize;
    let mut safe = 0;
    for (code, part) in crate::label::prose_parts(value) {
        let text = if code {
            crate::label::inline_code(part)
        } else {
            part.into()
        };
        if code {
            if result.chars().count() + text.chars().count() > budget {
                break;
            }
            result.push_str(&text);
            if depth == 0 {
                safe = result.len();
            }
            continue;
        }
        for character in text.chars() {
            if result.chars().count() == budget {
                break;
            }
            if depth == 0 && character.is_whitespace() {
                safe = result.len();
            }
            if character == '(' {
                depth += 1;
            } else if character == ')' {
                depth = depth.saturating_sub(1);
            }
            result.push(character);
            if depth == 0 && ['.', ';', ':', ')'].contains(&character) {
                safe = result.len();
            }
        }
        if result.chars().count() == budget {
            break;
        }
    }
    result.truncate(safe);
    result.truncate(result.trim_end_matches([' ', ',', ';']).len());
    if !result.is_empty() {
        result.push(' ');
    }
    result.push_str(&suffix);
    result
}

/// Maximum number of characters per finding.
pub const FINDING_TEXT_LIMIT: usize = 600;

/// Blocking messages share this budget with their advice.
pub fn comment_text_budget(blocking: bool, advice: Option<&str>) -> usize {
    let advice_len = if blocking {
        advice.map_or(0, |s| bounded_prose(s, 200).chars().count() + 24)
    } else {
        0
    };
    FINDING_TEXT_LIMIT.saturating_sub(advice_len)
}

#[cfg(test)]
mod text_tests {
    use super::*;

    #[test]
    fn counted_word_is_singular_only_for_one() {
        for (count, expected) in [
            (0, "modules"),
            (1, "module"),
            (2, "modules"),
            (5, "modules"),
            (11, "modules"),
            (12, "modules"),
            (13, "modules"),
            (14, "modules"),
            (21, "modules"),
            (22, "modules"),
            (25, "modules"),
            (101, "modules"),
            (111, "modules"),
            (112, "modules"),
            (113, "modules"),
            (114, "modules"),
            (121, "modules"),
            (1000, "modules"),
            (1001, "modules"),
            (1011, "modules"),
        ] {
            assert_eq!(counted_word(count, ["module", "modules"]), expected, "{count}");
        }
    }

    #[test]
    fn prose_fallback_preserves_words_code_and_balanced_parentheses() {
        let start = "words ".repeat(90);
        let text = format!(
            "{start}details (`long name`, more words and explanations) {}",
            "tail ".repeat(20)
        );
        let result = bounded_prose(&text, 600);
        assert_eq!(
            result,
            format!("{} details ... - see the full architecture map", start.trim_end())
        );
        let text = format!("{} `{}` end", "words ".repeat(95), "Name".repeat(12));
        let result = bounded_prose(&text, 600);
        assert_eq!(result.matches('`').count(), 0);
        assert!(
            result.ends_with("words ... - see the full architecture map"),
            "{result}"
        );
        let text = format!("{}abcdefg", "words ".repeat(99));
        assert_eq!(text.chars().count(), 601);
        assert!(bounded_prose(&text, 600).ends_with("words ... - see the full architecture map"));
    }

    #[test]
    fn decimal_numbers_and_list_boundaries() {
        assert_eq!(decimal(0.5946, 2), "0.59");
        assert_eq!(decimal(1.0, 2), "1.00");
        assert_eq!(decimal(-12.25, 1), "-12.3");
        assert_eq!(decimal(0.625, 2), "0.63");
        assert_eq!(percent(0.947), "94.7%");
        assert_eq!(percent(0.84), "84.0%");
        assert_eq!(ratio_percent(23, 80), "28.8%");
        assert_eq!(ratio_percent(0, 0), "—");
        assert_eq!(ratio_percent(1, 3), "33.3%");
        assert_eq!(ratio_percent(u64::MAX, u64::MAX), "100.0%");
        assert_eq!(
            short_list_with_budget(
                &["A".repeat(210), "B".repeat(210), "C".repeat(210), "D".repeat(210)],
                3,
                550
            ),
            format!("{}, {} and 2 more", "A".repeat(210), "B".repeat(210))
        );
        let names = ["A", "B", "C", "D"].map(String::from);
        assert_eq!(short_list(&names[..3], 3), "A, B, C");
        assert_eq!(short_list(&names, 3), "A, B, C and 1 more");
        assert_eq!(short_list(&names, 0), "and 4 more");
        assert_eq!(short_list(&[], 3), "");
    }

    #[test]
    fn share_with_zero_denominator_is_undefined_and_zero_numerator_is_zero_percent() {
        // A zero denominator yields an em dash without a percent sign.
        assert_eq!(percent(Percentage::Counts(0, 0)), "\u{2014}");
        assert_eq!(percent(Percentage::Counts(5, 0)), "\u{2014}");
        assert_eq!(ratio_percent(7, 0), "\u{2014}");
        // A zero numerator with a nonzero denominator is a valid fraction.
        assert_eq!(percent(Percentage::Counts(0, 7)), "0.0%");
        assert_eq!(percent(Percentage::Counts(1, 8)), "12.5%");
        // Precomputed shares need no denominator check.
        assert_eq!(percent(Percentage::Share(0.0)), "0.0%");
        assert_eq!(percent(0.125), "12.5%");
    }

    #[test]
    fn map_reference_words_are_the_tail_of_the_shortened_text() {
        assert_eq!(MAP_REFERENCE, " - see the full architecture map");
        let shortened = bounded_prose(&"é".repeat(601), 600);
        assert_eq!(shortened, format!("...{MAP_REFERENCE}"));
    }

    #[test]
    fn prose_limit_preserves_600_and_shortens_601_characters() {
        assert_eq!(bounded_prose("text", 0), "");
        assert_eq!(bounded_prose("text", 1), ".");
        assert_eq!(bounded_prose(&"é".repeat(600), 600), "é".repeat(600));
        let shortened = bounded_prose(&"é".repeat(601), 600);
        assert_eq!(shortened, "... - see the full architecture map");
        assert_eq!(bounded_prose(&"a".repeat(300), 300).chars().count(), 300);
        assert_eq!(
            bounded_prose(&"a".repeat(301), 300),
            "... - see the full architecture map"
        );
        let code = format!("Description {}", crate::label::inline_code(&"é".repeat(610)));
        assert_eq!(
            bounded_prose(&code, 600),
            "Description ... - see the full architecture map"
        );
    }
}

/// Call to an internal base configuration module, including any exemption.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ExternalBoundaryCall {
    pub from: ModuleKey,
    pub module: String,
    pub method: String,
    pub file: String,
    pub line: u32,
    pub test: bool,
    #[serde(deserialize_with = "crate::required::value")]
    pub exempt: Option<String>,
}

/// Method that violates overridable module or export placement rules.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct BoundaryMethod {
    pub module: ModuleKey,
    pub method: String,
    pub file: String,
    pub line: u32,
}

/// Full family data. DiffResult determines findings for new changes.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct BoundaryReport {
    pub private_calls: Vec<BoundaryCall>,
    pub external_internal: Vec<ExternalBoundaryCall>,
    pub overridable_modules: Vec<ModuleKey>,
    pub overridable_calls: Vec<BoundaryCall>,
    pub overridable_dependencies: Vec<BoundaryCall>,
    pub overridable_shape: Vec<BoundaryMethod>,
    pub exports_outside_api: Vec<BoundaryMethod>,
}

impl BoundaryReport {
    /// A total order retains distinct sites on the same line.
    pub fn normalize(&mut self) {
        // The projection omits columns. A stable sort preserves the order
        // of sites on each line from the original graph edges.
        self.private_calls
            .sort_by(|a, b| (&a.to, &a.from, &a.file, a.line).cmp(&(&b.to, &b.from, &b.file, b.line)));
        self.external_internal.sort();
        self.overridable_modules.sort();
        let text_order = |a: &BoundaryCall, b: &BoundaryCall| {
            (&a.from, &a.to, &a.file, a.line).cmp(&(&b.from, &b.to, &b.file, b.line))
        };
        self.overridable_calls.sort_by(text_order);
        self.overridable_dependencies.sort_by(text_order);
        self.overridable_shape.sort();
        self.exports_outside_api.sort();
    }
}

/// Masks for internal base modules and agreed exceptions.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct BoundariesSettings {
    pub internal_modules: Vec<String>,
    pub allowed: Vec<String>,
}

impl Default for BoundariesSettings {
    fn default() -> Self {
        Self {
            internal_modules: vec!["*Служебный*".into(), "*Internal*".into()],
            allowed: vec![],
        }
    }
}

#[cfg(test)]
mod prose_limit_tests {
    use super::*;

    #[test]
    fn fallback_keeps_whole_words_before_a_40_character_code_span_and_counts() {
        // 118 words with trailing spaces take exactly 590 characters.
        let prefix = "test ".repeat(118);
        assert_eq!(prefix.chars().count(), 590);
        let source = format!(
            "{prefix}`{}` (call sites in base: 3, in head: 5).",
            "I".repeat(40)
        );
        // The separator and 35-character suffix leave 564 characters for 112 complete "test " groups.
        assert_eq!(
            bounded_prose(&source, 600),
            format!(
                "{} ... - see the full architecture map",
                "test ".repeat(112).trim_end()
            )
        );
    }
}

#[cfg(test)]
mod reader_text_tests {
    use super::*;

    /// Capitalize the site list after a period while preserving labels.
    #[test]
    fn sentence_start_capitalizes_only_the_first_letter() {
        for (source, expected) in [
            (
                "tests `ОМ_Модуль`, lines 255 and 284",
                "Tests `ОМ_Модуль`, lines 255 and 284",
            ),
            (
                "and 5 more - see the full architecture map",
                "And 5 more - see the full architecture map",
            ),
            ("`ом_Модуль`, line 7", "`ом_Модуль`, line 7"),
            ("<code>m&amp;m</code>, line 7", "<code>m&amp;m</code>, line 7"),
            ("Tests `А`", "Tests `А`"),
            ("5 sites", "5 sites"),
            ("", ""),
        ] {
            assert_eq!(sentence_start(source), expected);
        }
    }

    /// Keep a leading code span intact even when the identifier starts in lowercase.
    #[test]
    fn sentence_start_leaves_a_text_that_starts_with_a_backtick_unchanged() {
        for source in [
            "`ом_Модуль`, line 7; tests `Тесты`, line 1",
            "`а`",
            "`ПадьЛуг_Заплаты`, line 3",
        ] {
            assert_eq!(sentence_start(source), source);
        }
    }

    /// A reason starting with the heading gets no second heading.
    #[test]
    fn history_line_does_not_repeat_the_title_word() {
        for (note, expected) in [
            (
                "History unavailable: revision has no SHA (git missing or outside a repository)",
                "History unavailable: revision has no SHA (git missing or outside a repository).",
            ),
            (
                "History unavailable when comparing directories (--base-dir)",
                "History unavailable when comparing directories (--base-dir).",
            ),
            (
                "History disabled by --no-history",
                "History disabled by --no-history.",
            ),
            ("shallow clone", "History: shallow clone."),
            (
                "Incomplete git history: shallow clone",
                "History: Incomplete git history: shallow clone.",
            ),
        ] {
            assert_eq!(history_status(None, Some(note)), expected);
        }
        assert_eq!(history_status(None, None), "History: no data.");
        let info = crate::HistoryInfo {
            since: "2025-12-04".into(),
            until: "2026-12-04".into(),
            commits_total: 12,
            commits_used: 10,
            commits_with_task: 8,
            ..Default::default()
        };
        assert_eq!(
            history_status(Some(&info), Some("ignored")),
            "History: 2025-12-04 to 2026-12-04. Commits: 12 total, 10 included, 8/10 with a task number (80.0%)."
        );
    }
}
