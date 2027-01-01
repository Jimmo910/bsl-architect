#![forbid(unsafe_code)]
//! Entry point for the architecture analyzer for 1C:Enterprise (BSL) code.
use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(bsla_cli::entry(std::env::args_os()))
}
