//! Comment markup and escaping independent of report data.
use bsla_core::boundaries::MAP_REFERENCE;

pub(super) fn omitted(count: usize) -> String {
    format!("and {count} more{MAP_REFERENCE}")
}

pub(super) fn details(title: &str, body: &str) -> String {
    format!("<details><summary>{title}</summary>\n\n{body}\n</details>\n\n")
}

pub(super) fn clip(value: &str, count: usize) -> String {
    let mut chars = value.chars();
    let mut result: String = chars.by_ref().take(count).collect();
    if chars.next().is_some() {
        result.push('…');
    }
    result
}

pub(super) fn bounded_text(value: &str, max_chars: usize) -> String {
    let mut result = String::new();
    let mut count = 0;
    for character in value.chars() {
        let escaped = text(&character.to_string());
        count += escaped.chars().count();
        if count >= max_chars {
            result.push('…');
            break;
        }
        result.push_str(&escaped);
    }
    result
}

// Budget the emitted Markdown and preserve whole entities and code spans.
pub(super) fn bounded_markdown(value: &str, limit: usize) -> String {
    let rendered = prose(value);
    if rendered.chars().count() <= limit {
        return rendered;
    }
    let mut low = 0;
    let mut high = limit.min(value.chars().count());
    let mut result = String::new();
    while low <= high {
        let mid = low + (high - low) / 2;
        let candidate = prose(&bsla_core::boundaries::bounded_prose(value, mid));
        if candidate.chars().count() <= limit {
            result = candidate;
            low = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            high = mid - 1;
        }
    }
    result
}

// Escape all rule text except inline code spans.
fn prose(value: &str) -> String {
    bsla_core::label::prose_parts(value)
        .into_iter()
        .map(|(is_code, part)| if is_code { code(part) } else { text(part) })
        .collect()
}

pub(crate) fn code(value: &str) -> String {
    let value = value.replace(['\r', '\n'], " ");
    // Markdown code displays entities literally. HTML code decodes them
    // and preserves both labels and GFM cell boundaries around vertical bars.
    if value.contains(['&', '<', '>', '|', '`']) {
        let mut escaped = String::new();
        for character in value.chars() {
            match character {
                '&' => escaped.push_str("&amp;"),
                '<' => escaped.push_str("&lt;"),
                '>' => escaped.push_str("&gt;"),
                '|' => escaped.push_str("&#124;"),
                // Inline HTML still allows Markdown parsing inside elements.
                // Decoding entities after parsing preserves name punctuation.
                c if c.is_ascii_punctuation() => escaped.push_str(&numeric_entity(c)),
                c => escaped.push(c),
            }
        }
        return format!("<code>{escaped}</code>");
    }
    format!("`{value}`")
}

fn numeric_entity(character: char) -> String {
    format!("&#{};", u32::from(character))
}

pub(super) fn artifact_url(base: &str, filename: &str) -> String {
    let boundary = base.find(['?', '#']).unwrap_or(base.len());
    let (path, suffix) = base.split_at(boundary);
    link_url(&format!("{}/{filename}{suffix}", path.trim_end_matches('/')))
}

pub(super) fn text(value: &str) -> String {
    let mut escaped = String::new();
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '|' => escaped.push_str("&#124;"),
            '\r' | '\n' => escaped.push(' '),
            '\\' | '_' | '*' | '`' | '[' | ']' | '#' | '~' | '!' => {
                escaped.push('\\');
                escaped.push(character);
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

fn link_url(value: &str) -> String {
    let mut result = String::new();
    for character in value.chars() {
        if character.is_ascii_control()
            || character.is_ascii_whitespace()
            || matches!(character, '(' | ')' | '<' | '>' | '"' | '\\' | '`')
        {
            result.push_str(&percent_encoded(character as u8));
        } else {
            result.push(character);
        }
    }
    result
}

fn percent_encoded(byte: u8) -> String {
    format!("%{byte:02X}")
}

pub(super) fn conjunction(values: &[String]) -> String {
    match values.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// Remainder paragraph after blocking findings.
pub(super) fn omitted_paragraph(count: usize) -> String {
    format!("{}\n\n", omitted(count))
}

/// Remainder as a list item.
pub(super) fn omitted_item(count: usize) -> String {
    format!("- {}\n", omitted(count))
}

/// Action line under a blocking finding.
pub(super) fn advice_paragraph(advice: &str) -> String {
    format!("**What to do:** {advice}\n\n")
}

/// Standalone paragraph.
pub(super) fn paragraph(text: &str) -> String {
    format!("{text}\n\n")
}

/// Warning list item.
pub(super) fn warning_item(text: &str) -> String {
    format!("- 🟡 {text}\n")
}
