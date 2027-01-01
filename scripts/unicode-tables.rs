//! Regenerate name tables with a compiler supporting Unicode 17.0.0.
//! Write the output to crates/bsla-core/src/name/unicode.rs and check name behavior after Unicode updates.
#![forbid(unsafe_code)]

fn ranges(label: &str, property: impl Fn(char) -> bool) {
    println!("pub(super) const {label}: &[(u32, u32)] = &[");
    let mut start = None;
    for code in 0..=0x110000 {
        let matches = char::from_u32(code).is_some_and(&property);
        match (start, matches) {
            (None, true) => start = Some(code),
            (Some(first), false) => {
                println!("    (0x{first:X}, 0x{:X}),", code - 1);
                start = None;
            }
            _ => {}
        }
    }
    println!("];\n");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if char::UNICODE_VERSION != (17, 0, 0) {
        return Err("A compiler with Unicode 17.0.0 is required".into());
    }
    println!("// Unicode 17.0.0: generated file. Do not edit by hand.");
    println!("// These tables keep name handling consistent across compiler versions.\n");
    ranges("ALPHABETIC", char::is_alphabetic);
    ranges("NUMERIC", char::is_numeric);
    println!("pub(super) const LOWERCASE: &[(char, &str)] = &[");
    for letter in (0..=0x10ffff).filter_map(char::from_u32) {
        let lower: String = char::to_lowercase(letter).collect();
        if lower != letter.to_string() {
            let escaped: String = lower.chars().map(|c| format!("\\u{{{:x}}}", c as u32)).collect();
            println!("    ('\\u{{{:x}}}', \"{escaped}\"),", letter as u32);
        }
    }
    println!("];");
    Ok(())
}
