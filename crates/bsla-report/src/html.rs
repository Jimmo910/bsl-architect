//! Build a standalone HTML map using existing metrics.

use bsla_core::{Report, name::fold};
use std::sync::OnceLock;

const TEMPLATE: &str = include_str!("../assets/map.html");
const STYLE: &str = include_str!("../assets/map.css");
const SCRIPT: &str = include_str!("../assets/map.js");
const DATA_SCRIPT: &str = include_str!("../assets/data.js");
const SECTIONS_SCRIPT: &str = include_str!("../assets/sections.js");
const GUIDE: &str = include_str!("../../../docs/GUIDE.md");
static NAME_FOLD: OnceLock<String> = OnceLock::new();

fn script_json(text: &str) -> String {
    text.replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

pub(crate) fn render(report: &Report) -> String {
    let json = match serde_json::to_string(&crate::page::pack(crate::page::model(report))) {
        Ok(json) => json,
        Err(error) => {
            return format!(
                "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Report error</title><p>Could not serialize report: {}</p></html>",
                error.to_string().replace('&', "&amp;").replace('<', "&lt;")
            );
        }
    };
    // Search terms may include characters absent from the report. Keep the full Unicode table.
    let folded = NAME_FOLD.get_or_init(|| {
        let folds = (0..=0x0010_ffff)
            .filter_map(char::from_u32)
            .filter_map(|letter| {
                let key = letter.to_string();
                let value = fold(&key);
                (key != value).then_some((key, serde_json::Value::String(value)))
            })
            .collect();
        script_json(&serde_json::Value::Object(folds).to_string())
    });
    let data = script_json(&json);
    let guide = guide_html(GUIDE).unwrap_or_else(|error| format!("<p>{}</p>", escape(&error)));
    let mut output = String::with_capacity(TEMPLATE.len() + STYLE.len() + SCRIPT.len() + data.len());
    for (index, fragment) in TEMPLATE.split("{{").enumerate() {
        if index == 0 {
            output.push_str(fragment);
        } else if let Some((key, tail)) = fragment.split_once("}}") {
            output.push_str(match key {
                "STYLE" => STYLE,
                "SCRIPT" => SCRIPT,
                "DATA_SCRIPT" => DATA_SCRIPT,
                "SECTIONS_SCRIPT" => SECTIONS_SCRIPT,
                "GUIDE" => &guide,
                "REPORT" => &data,
                "FOLD" => folded,
                _ => "",
            });
            output.push_str(tail);
        }
    }
    output
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Append a tagged element.
fn push_tag(output: &mut String, tag: &str, inner: &str) {
    output.push('<');
    output.push_str(tag);
    output.push('>');
    output.push_str(inner);
    output.push_str("</");
    output.push_str(tag);
    output.push('>');
}

fn guide_inline(text: &str) -> Result<String, String> {
    let mut rest = text;
    let mut output = String::new();
    while !rest.is_empty() {
        if rest.starts_with("``") {
            return Err("multi-character code fences are unsupported".into());
        }
        if let Some(tail) = rest.strip_prefix('`') {
            let Some((code, tail)) = tail.split_once('`') else {
                return Err("unclosed code span".into());
            };
            push_tag(&mut output, "code", &escape(code));
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("**") {
            let Some((bold, tail)) = tail.split_once("**") else {
                return Err("unclosed bold text".into());
            };
            push_tag(&mut output, "strong", &guide_inline(bold)?);
            rest = tail;
        } else {
            let Some(ch) = rest.chars().next() else { break };
            // An underscore within a word is literal text.
            let word_underscore = ch == '_'
                && text[..text.len() - rest.len()]
                    .chars()
                    .next_back()
                    .is_some_and(bsla_core::name::identifier_continue)
                && rest[1..]
                    .chars()
                    .next()
                    .is_some_and(bsla_core::name::identifier_continue);
            if (matches!(ch, '*' | '_' | '<' | '~' | '[') && !word_underscore) || rest.starts_with("](") {
                return Err(format!("unsupported markup {rest}"));
            }
            output.push_str(&escape(&ch.to_string()));
            rest = &rest[ch.len_utf8()..];
        }
    }
    Ok(output)
}

/// Unsupported blocks include quotes, nested or numbered lists and horizontal rules.
fn unsupported_block(line: &str) -> bool {
    let text = line.trim_start();
    let numbered = text.trim_start_matches(|c: char| c.is_ascii_digit());
    text.starts_with(['>', '+', '<'])
        || text.starts_with("---")
        || (text != line && text.starts_with("- "))
        || (numbered != text && (numbered.starts_with(". ") || numbered.starts_with(") ")))
}

/// Build a heading anchor from letters, digits and hyphens, replacing spaces with hyphens.
fn heading_slug(title: &str) -> String {
    fold(title)
        .chars()
        .filter_map(|c| {
            if (bsla_core::name::identifier_continue(c) && c != '_') || c == '-' {
                Some(c)
            } else if c.is_whitespace() {
                Some('-')
            } else {
                None
            }
        })
        .collect()
}

/// Render guide table cells with the specified tag.
fn table_cells(row: &str, tag: &str) -> Result<String, String> {
    row.trim_matches('|')
        .split('|')
        .map(|c| {
            guide_inline(c.trim()).map(|c| {
                let mut cell = String::new();
                push_tag(&mut cell, tag, &c);
                cell
            })
        })
        .collect()
}

/// Parse the guide line by line, appending each block to `output`.
struct Guide<'a> {
    lines: Vec<&'a str>,
    index: usize,
    anchors: std::collections::BTreeMap<String, usize>,
    output: String,
}

fn guide_html(source: &str) -> Result<String, String> {
    let mut guide = Guide {
        lines: source.lines().collect(),
        index: 0,
        anchors: std::collections::BTreeMap::new(),
        output: String::new(),
    };
    while guide.index < guide.lines.len() {
        guide.block()?;
    }
    Ok(guide.output)
}

impl Guide<'_> {
    /// Report the guide line number and opening line of the block.
    fn error(&self, line: &str, reason: &str) -> String {
        format!("GUIDE.md, line {} ({line}): {reason}", self.index + 1)
    }

    /// For errors within a block, include only the current line number.
    fn error_at(&self, reason: &str) -> String {
        format!("GUIDE.md, line {}: {reason}", self.index + 1)
    }

    /// Parse a block and advance past its last line.
    fn block(&mut self) -> Result<(), String> {
        let line = self.lines[self.index];
        if line.trim().is_empty() {
            self.index += 1;
        } else if let Some(language) = line.strip_prefix("```") {
            self.code_block(line, language)?;
        } else if line.starts_with('#') {
            self.heading(line)?;
            self.index += 1;
        } else if line.starts_with("- ") {
            self.list()?;
        } else if line.starts_with('|') {
            self.table(line)?;
        } else {
            self.paragraph(line)?;
        }
        Ok(())
    }

    fn code_block(&mut self, line: &str, language: &str) -> Result<(), String> {
        if !language.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(self.error(line, "unknown code fence"));
        }
        let start = self.index;
        self.index += 1;
        self.output.push_str("<pre><code>");
        while self.index < self.lines.len() && self.lines[self.index] != "```" {
            self.output.push_str(&escape(self.lines[self.index]));
            self.output.push('\n');
            self.index += 1;
        }
        if self.index == self.lines.len() {
            return Err(format!("GUIDE.md, line {}: unclosed code block", start + 1));
        }
        self.output.push_str("</code></pre>");
        self.index += 1;
        Ok(())
    }

    fn heading(&mut self, line: &str) -> Result<(), String> {
        let depth = line.chars().take_while(|c| *c == '#').count();
        if depth > 6 || !line[depth..].starts_with(' ') {
            return Err(self.error(line, "unknown heading"));
        }
        let title = line[depth..].trim();
        let slug = heading_slug(title);
        let number = self.anchors.entry(slug.clone()).or_default();
        let anchor = if *number == 0 {
            slug
        } else {
            format!("{slug}-{number}")
        };
        *number += 1;
        let inline = guide_inline(title).map_err(|reason| self.error(line, &reason))?;
        let heading = format!("<h{depth} id=\"guide-{}\">{inline}</h{depth}>", escape(&anchor));
        self.output.push_str(&heading);
        Ok(())
    }

    fn list(&mut self) -> Result<(), String> {
        self.output.push_str("<ul>");
        while self.index < self.lines.len() && self.lines[self.index].starts_with("- ") {
            let item = &self.lines[self.index][2..];
            let inline = guide_inline(item).map_err(|e| self.error_at(&e))?;
            push_tag(&mut self.output, "li", &inline);
            self.index += 1;
        }
        self.output.push_str("</ul>");
        Ok(())
    }

    fn table(&mut self, line: &str) -> Result<(), String> {
        if self.index + 1 >= self.lines.len()
            || !self.lines[self.index + 1]
                .chars()
                .all(|c| matches!(c, '|' | '-' | ':' | ' '))
        {
            return Err(self.error(line, "missing table separator"));
        }
        let head = table_cells(line, "th").map_err(|reason| self.error(line, &reason))?;
        self.output.push_str("<div class=\"scroll\"><table><thead><tr>");
        self.output.push_str(&head);
        self.output.push_str("</tr></thead><tbody>");
        self.index += 2;
        while self.index < self.lines.len() && self.lines[self.index].starts_with('|') {
            let cells = table_cells(self.lines[self.index], "td").map_err(|e| self.error_at(&e))?;
            push_tag(&mut self.output, "tr", &cells);
            self.index += 1;
        }
        self.output.push_str("</tbody></table></div>");
        Ok(())
    }

    fn paragraph(&mut self, first: &str) -> Result<(), String> {
        if unsupported_block(first) {
            return Err(self.error(first, "unsupported block"));
        }
        let mut paragraph = String::new();
        loop {
            let line = self.lines[self.index];
            if !paragraph.is_empty() {
                paragraph.push(' ');
            }
            paragraph.push_str(&guide_inline(line).map_err(|reason| self.error(line, &reason))?);
            self.index += 1;
            let Some(next) = self.lines.get(self.index) else {
                break;
            };
            if next.trim().is_empty()
                || next.starts_with(['#', '|'])
                || next.starts_with("```")
                || next.starts_with("- ")
                || unsupported_block(next)
            {
                break;
            }
        }
        push_tag(&mut self.output, "p", &paragraph);
        Ok(())
    }
}

#[cfg(test)]
mod guide_tests {
    use super::*;
    #[test]
    fn guide_markup_is_supported_and_escaped() {
        let html = guide_html(GUIDE).unwrap_or_else(|error| panic!("{error}"));
        for heading in GUIDE.lines().filter(|l| l.starts_with('#')) {
            let title = heading.trim_start_matches('#').trim();
            assert!(html.contains(&guide_inline(title).unwrap_or_default()), "{title}");
        }
        assert_eq!(
            guide_html("# Test\n\n**Yes** `&<`\n- one\n- two\n\n| A | B |\n|---|---|\n| 1 | 2 |\n").unwrap(),
            "<h1 id=\"guide-test\">Test</h1><p><strong>Yes</strong> <code>&amp;&lt;</code></p><ul><li>one</li><li>two</li></ul><div class=\"scroll\"><table><thead><tr><th>A</th><th>B</th></tr></thead><tbody><tr><td>1</td><td>2</td></tr></tbody></table></div>"
        );
        for source in [
            "# Yes\n\n> quote",
            "# Yes\n\n*italic*",
            "# Yes\n\n_italic_",
            "# Yes\n\n[link](url)",
            "# Yes\n\n```rs",
            "# Yes\n\n~~struck~~",
            "# Yes\n\n[link][name]",
            "# Yes\n\n``code``",
            "# Yes\n\n1) First item",
            "# Yes\n\n  - Subitem",
        ] {
            assert!(guide_html(source).unwrap_err().contains("line 3"));
        }
        assert_eq!(
            guide_html("First\nline.\n\nSecond.").unwrap(),
            "<p>First line.</p><p>Second.</p>"
        );
        assert_eq!(
            guide_html("JSON contract_violations and field_name.").unwrap(),
            "<p>JSON contract_violations and field_name.</p>"
        );
        assert!(guide_html("Paragraph\n> quote").unwrap_err().contains("line 2"));
        for source in ["Paragraph\n1) First item", "- First\n  - Subitem"] {
            assert!(guide_html(source).unwrap_err().contains("line 2"));
        }
    }
}
