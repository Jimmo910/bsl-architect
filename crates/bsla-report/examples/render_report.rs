#![forbid(unsafe_code)]
//! Rebuild the HTML map from saved JSON without repeating analysis.

use bsla_core::fs;
use bsla_report::{parse_report, render_html};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = args.next().ok_or("Specify the JSON report path")?;
    let output = args.next().ok_or("Specify the HTML map path")?;
    if args.next().is_some() {
        return Err("Expected two arguments: JSON report and HTML map".into());
    }
    let report = parse_report(&fs::read_text(input)?)?;
    fs::write_text(output, &render_html(&report))?;
    Ok(())
}
