#![forbid(unsafe_code)]
//! Render a stored report without rerunning BSL LS.
use bsla_core::fs;
use bsla_report::{CommentOptions, parse_report, render_comment, render_html, render_json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("Usage: measure_report <architecture.json> <output directory>".into());
    }
    let report = parse_report(&fs::read_text(&args[0])?)?;
    let out = std::path::Path::new(&args[1]);
    for (name, text) in [
        ("architecture.html", render_html(&report)),
        ("architecture.json", render_json(&report)),
        (
            "mr-comment.md",
            render_comment(
                &report,
                &CommentOptions {
                    artifacts_url: None,
                    max_chars: 60_000,
                },
            ),
        ),
    ] {
        fs::write_text(out.join(name), &text)?;
        println!(
            "{name}: bytes {}, characters {}",
            text.len(),
            text.chars().count()
        );
    }
    Ok(())
}
