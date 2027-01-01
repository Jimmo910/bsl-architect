//! Strip base sections before parsing TOML, preserving other error positions.

pub(crate) fn without_architecture(text: &str) -> String {
    without_section(text, "architecture")
}

pub(crate) fn without_components(text: &str) -> String {
    without_section(text, "components")
}

fn without_section(text: &str, section: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    let mut offset = 0;
    let mut architecture = false;
    let mut root = true;
    while offset < text.len() {
        let end = statement_end(text.as_bytes(), offset);
        let statement = &text[offset..end];
        let trimmed = statement.trim_start();
        let mut skip = architecture;
        if trimmed.starts_with('[') {
            if let Ok(toml::Value::Table(table)) = toml::from_str::<toml::Value>(statement) {
                architecture = table.contains_key(section);
                root = false;
                skip = architecture;
            }
        } else if root {
            // Sections can use root inline tables or dotted keys.
            if let Some((key, _)) = statement.split_once('=') {
                if let Ok(toml::Value::Table(table)) = toml::from_str::<toml::Value>(&format!("[{key}]")) {
                    skip = table.contains_key(section);
                }
            }
        }
        if skip {
            for byte in &mut bytes[offset..end] {
                if *byte != b'\n' && *byte != b'\r' {
                    *byte = b' ';
                }
            }
        }
        offset = end;
    }
    // Replacing whole statements with ASCII spaces preserves valid UTF-8.
    String::from_utf8_lossy(&bytes).into_owned()
}

fn statement_end(bytes: &[u8], mut at: usize) -> usize {
    let mut quote: Option<(u8, bool)> = None;
    let mut depth = 0usize;
    while at < bytes.len() {
        let byte = bytes[at];
        if let Some((delimiter, multiline)) = quote {
            if delimiter == b'"' && byte == b'\\' {
                at = (at + 2).min(bytes.len());
                continue;
            }
            if byte == delimiter {
                if !multiline {
                    quote = None;
                } else if bytes[at..].starts_with(&[delimiter; 3]) {
                    // TOML permits two literal quotes before the closing triple quote.
                    while bytes.get(at + 3) == Some(&delimiter) {
                        at += 1;
                    }
                    at += 2;
                    quote = None;
                }
            }
        } else {
            match byte {
                b'\'' | b'"' => {
                    let multiline = bytes[at..].starts_with(&[byte; 3]);
                    quote = Some((byte, multiline));
                    if multiline {
                        at += 2;
                    }
                }
                b'#' => {
                    while at < bytes.len() && bytes[at] != b'\n' {
                        at += 1;
                    }
                    continue;
                }
                b'[' | b'{' => depth += 1,
                b']' | b'}' => depth = depth.saturating_sub(1),
                b'\n' if depth == 0 => return at + 1,
                _ => {}
            }
        }
        at += 1;
    }
    bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoted_headers_and_multiline_strings_keep_non_architecture_sections() {
        let text = "[lsp]\njvm_args=['''line\n[[architecture.forbidden]]\nanother line''']\n[ [ ] ]\n";
        assert_eq!(without_architecture(text), text);
        for header in [
            "[[architecture.forbidden]]",
            "[[\"architecture\".forbidden]]",
            "[architecture]",
        ] {
            let text = format!("{header}\nfrom='А'\nfrom='Б'\n[lsp]\npipeline=2\n");
            let filtered = without_architecture(&text);
            let parsed: toml::Value = toml::from_str(&filtered).unwrap();
            assert_eq!(parsed["lsp"]["pipeline"].as_integer(), Some(2));
            assert_eq!(filtered.len(), text.len());
            assert_eq!(filtered.lines().count(), text.lines().count());
        }
        let filtered =
            without_architecture("architecture.forbidden=[{from='А',from='Б'}]\n[lsp]\npipeline=3\n");
        let parsed: toml::Value = toml::from_str(&filtered).unwrap();
        assert_eq!(parsed["lsp"]["pipeline"].as_integer(), Some(3));
    }
}
