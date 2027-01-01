#![forbid(unsafe_code)]
//! Command-line support for the architecture analyzer for 1C:Enterprise (BSL) code.

#[cfg(test)]
extern crate self as bsla_cli;

pub mod cache;
pub mod export;
pub mod git;
pub mod gitlab;
pub mod history;
pub mod workdir;

pub mod args;
mod lsp_workspace;
mod memory;
pub mod pipeline;
mod query_text;
mod report_output;

use clap::FromArgMatches;
use std::{
    any::Any,
    ffi::OsString,
    panic::{AssertUnwindSafe, catch_unwind},
};

/// Run a command. On error or panic, print one line explaining exit code 1.
pub fn entry(arguments: impl IntoIterator<Item = OsString>) -> u8 {
    std::panic::set_hook(Box::new(|_| {}));
    finish(catch_unwind(AssertUnwindSafe(|| {
        let args = match args::localized_command()
            .try_get_matches_from(arguments)
            .and_then(|matches| args::Cli::from_arg_matches(&matches))
        {
            Ok(args) => args,
            Err(error)
                if matches!(
                    error.kind(),
                    clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
                ) =>
            {
                print!("{}", args::help_text(&error));
                return Ok(0);
            }
            Err(error) => return Err(anyhow::anyhow!(args::argument_error(&error))),
        };
        pipeline::run(args.command)
    })))
}

fn finish(result: std::thread::Result<anyhow::Result<u8>>) -> u8 {
    match result {
        Ok(Ok(code)) => code,
        Ok(Err(error)) => {
            eprintln!(
                "Exit code: 1 - {}",
                format!("{error:#}").replace(['\r', '\n'], " ")
            );
            1
        }
        Err(payload) => {
            eprintln!(
                "Exit code: 1 - analyzer panic: {}",
                panic_reason(payload.as_ref()).replace(['\r', '\n'], " ")
            );
            1
        }
    }
}

fn panic_reason(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or("no text message")
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used)]
mod tests {
    #[test]
    fn panic_returns_analyzer_failure() {
        if std::env::var_os("BSLA_PANIC_CHILD").is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::panic_returns_analyzer_failure", "--nocapture"])
                .env("BSLA_PANIC_CHILD", "1")
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(1));
            assert_eq!(
                String::from_utf8(output.stderr).unwrap().lines().last(),
                Some("Exit code: 1 - analyzer panic: boundary check")
            );
            return;
        }
        let arguments = std::iter::from_fn(|| -> Option<std::ffi::OsString> { panic!("boundary check") });
        assert_eq!(super::panic_reason(&String::from("reason")), "reason");
        assert_eq!(super::panic_reason(&42), "no text message");
        std::process::exit(super::entry(arguments).into());
    }
}
