#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use bsla_cli::{
    args::{Cli, Command as Subcommand, Format, Mode, QueryDirection, Token},
    pipeline::resolve_base,
};
use bsla_core::fs;
use clap::Parser;
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
        .args(args)
        .env_remove("BSL_LS_JAR")
        .env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA")
        .env_remove("BSL_ARCHITECT_LSP_JOBS")
        .output()
        .unwrap()
}
fn failure(output: Output, reason: &str) {
    assert_eq!(output.status.code(), Some(1));
    let log = String::from_utf8(output.stderr).unwrap();
    let last = log.lines().last().unwrap();
    assert!(last.starts_with("Exit code: 1 -"), "{log}");
    assert!(last.contains(reason), "{log}");
}

#[test]
fn command_line_covers_all_modes_and_options() {
    let args = Cli::try_parse_from([
        "bsl-architect",
        "query",
        "Заплаты*",
        "*.Метод",
        "--depth",
        "3",
        "--direction",
        "callers",
        "--format",
        "json",
        "--project",
        "ERP*",
        "--mode",
        "block",
        "--repo",
        "каталог",
        "--config",
        "правила.toml",
        "--out",
        "отчёт",
        "--bsl-ls-jar",
        "сервер.jar",
        "--java",
        "java21",
        "--cache-dir",
        "кеш",
        "--artifacts-url",
        "https://example.invalid",
        "--no-cache",
        "--keep-temp",
        "--lsp-jobs",
        "4",
    ])
    .unwrap();
    let Subcommand::Query(query) = args.command else {
        panic!("Expected query");
    };
    assert_eq!(query.masks, ["Заплаты*", "*.Метод"]);
    assert_eq!(query.depth, 3);
    assert!(matches!(query.direction, QueryDirection::Callers));
    assert!(matches!(query.format, Format::Json));
    assert_eq!(query.common.project, ["ERP*"]);
    assert!(matches!(query.common.mode, Mode::Block));
    assert_eq!(query.common.repo.to_str(), Some("каталог"));
    assert_eq!(query.common.config.unwrap().to_str(), Some("правила.toml"));
    assert_eq!(query.common.out.unwrap().to_str(), Some("отчёт"));
    assert_eq!(query.common.bsl_ls_jar.unwrap().to_str(), Some("сервер.jar"));
    assert_eq!(query.common.java.to_str(), Some("java21"));
    assert_eq!(query.common.cache_dir.unwrap().to_str(), Some("кеш"));
    assert_eq!(
        query.common.artifacts_url.as_deref(),
        Some("https://example.invalid")
    );
    assert!(query.common.no_cache && query.common.keep_temp);
    assert_eq!(query.common.lsp_jobs, Some(4));
    let args = Cli::try_parse_from([
        "bsl-architect",
        "mr-comment",
        "--file",
        "mr.md",
        "--api-url",
        "https://example.invalid/api/v4",
        "--project",
        "группа/проект",
        "--mr",
        "17",
        "--token-env",
        "TOKEN",
        "--token-kind",
        "job",
    ])
    .unwrap();
    let Subcommand::MrComment(comment) = args.command else {
        panic!("Expected mr-comment");
    };
    assert_eq!(comment.mr, 17);
    assert!(matches!(comment.token_kind, Token::Job));
    assert!(Cli::try_parse_from(["bsl-architect", "diff", "--base", "HEAD", "--base-dir", "."]).is_err());
    for args in [
        vec!["bsl-architect", "query"],
        vec!["bsl-architect", "analyze", "--mode", "bad"],
        vec!["bsl-architect", "query", "*", "--direction", "bad"],
        vec!["bsl-architect", "query", "*", "--depth", "-1"],
        vec!["bsl-architect", "analyze", "--lsp-jobs", "0"],
        vec!["bsl-architect", "analyze", "--lsp-jobs", "-1"],
        vec!["bsl-architect", "analyze", "--lsp-jobs", "много"],
    ] {
        assert!(Cli::try_parse_from(args).is_err());
    }
}

#[test]
fn version_help_schema_and_invalid_arguments_have_expected_codes() {
    let output = run(&["--version"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        concat!("bsl-architect ", env!("CARGO_PKG_VERSION"), "\n")
    );
    let output = run(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8(output.stdout).unwrap().contains("mr-comment"));
    let output = run(&["schema"]);
    assert_eq!(output.status.code(), Some(0));
    let schema: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");
    failure(run(&["неизвестно"]), "неизвестно");
}

#[test]
fn missing_jar_bad_settings_and_invalid_directory_fail_with_last_line_reason() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    for command in ["analyze", "diff", "query"] {
        let mut args = vec![command, "--repo", path];
        if command == "query" {
            args.push("*");
        }
        failure(run(&args), "--bsl-ls-jar");
    }
    fs::write_text(dir.path().join("bsl-architect.toml"), "unknown = 1").unwrap();
    failure(run(&["analyze", "--repo", path]), "unknown");
    failure(
        run(&["analyze", "--repo", path, "--config", "нет.toml"]),
        "configuration file not found",
    );
    failure(
        run(&["analyze", "--repo", "/несуществующий-каталог-bsla"]),
        "open the repository directory",
    );
}

#[test]
fn unavailable_git_warns_once_and_preserves_the_analyzer_error() {
    let directory = tempfile::tempdir().unwrap();
    let jar = directory.path().join("server.jar");
    fs::write_text(&jar, "cannot run: Java missing").unwrap();
    let repo = common::Repo::new();
    repo.commit();
    let warning = "Git unavailable or directory outside a repository: unknown revision";
    for (root, no_git, warnings) in [
        (directory.path(), false, 1),
        (repo.dir.path(), true, 1),
        (repo.dir.path(), false, 0),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bsl-architect"));
        command
            .args(["analyze", "--repo"])
            .arg(root)
            .arg("--bsl-ls-jar")
            .arg(&jar)
            .arg("--java")
            .arg(directory.path().join("нет-java"))
            .env_remove("BSL_ARCHITECT_LSP_JOBS");
        if no_git {
            command.env("PATH", directory.path());
        }
        let output = command.output().unwrap();
        let log = String::from_utf8(output.stderr.clone()).unwrap();
        assert_eq!(log.matches(warning).count(), warnings, "{log}");
        failure(output, "Java");
    }
}

#[test]
fn base_resolution_uses_explicit_ci_then_merge_base_and_reports_git_errors() {
    let repo = common::Repo::new();
    repo.write("a", "1");
    let first = repo.commit();
    common::git(
        repo.dir.path(),
        &["update-ref", "refs/remotes/origin/main", &first],
    );
    repo.write("a", "2");
    let second = repo.commit();
    assert_eq!(
        resolve_base(&repo.git, Some(&second), Some(&first)).unwrap(),
        second
    );
    assert_eq!(resolve_base(&repo.git, None, Some(&second)).unwrap(), second);
    assert_eq!(resolve_base(&repo.git, None, None).unwrap(), first);
    assert_eq!(resolve_base(&repo.git, None, Some("")).unwrap(), first);
    assert!(
        resolve_base(&repo.git, Some("нет"), Some(&first))
            .unwrap_err()
            .to_string()
            .contains("Git error")
    );
    let dir = tempfile::tempdir().unwrap();
    assert!(
        bsla_cli::git::Repository::discover(dir.path())
            .unwrap_err()
            .to_string()
            .contains("is not a Git working tree")
    );
}

#[test]
fn missing_java_jar_and_git_fail_without_starting_a_server() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().to_str().unwrap();
    let jar = directory.path().join("server.jar");
    fs::write_text(&jar, "Unused: Java cannot start").unwrap();
    let jar = jar.to_str().unwrap();
    failure(
        run(&[
            "analyze",
            "--repo",
            root,
            "--bsl-ls-jar",
            jar,
            "--java",
            "/несуществующая-java-bsla",
        ]),
        "Java not found",
    );
    failure(
        run(&["diff", "--repo", root, "--base", "HEAD", "--bsl-ls-jar", jar]),
        "requires a Git repository",
    );
    failure(
        run(&["analyze", "--repo", root, "--bsl-ls-jar", "нет-server.jar"]),
        "BSL Language Server JAR not found",
    );
}

#[test]
fn help_and_argument_diagnostics_are_english() {
    for command in [
        None,
        Some("analyze"),
        Some("diff"),
        Some("query"),
        Some("mr-comment"),
    ] {
        let args: Vec<_> = command.into_iter().chain(["--help"]).collect();
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0));
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains("Usage: bsl-architect"), "{help}");
        assert!(help.contains("Show help"), "{help}");
        assert!(help.contains("Options:"), "{help}");
        assert_eq!(help.matches("Usage:").count(), 1, "{help}");
        for unexpected in ["Print help", "Arguments:", "USAGE:", "OPTIONS:"] {
            assert!(!help.contains(unexpected), "{help}");
        }
        if command == Some("analyze") {
            assert!(help.contains("default: warn"), "{help}");
            assert!(help.contains("possible values: warn, block"), "{help}");
        }
    }
    let output = run(&["analyze", "--mode", "wrong"]);
    let stderr = String::from_utf8(output.stderr.clone()).unwrap();
    assert!(
        !stderr.contains("invalid value") && !stderr.contains("For more information"),
        "{stderr}"
    );
    failure(
        output,
        "Invalid argument value: --mode <MODE>; wrong; warn, block",
    );
}

#[test]
fn a_real_binary_panic_has_code_one_and_reason_on_the_last_stderr_line() {
    // Close the read end before spawning the child. Otherwise it can buffer the schema before the parent
    // closes the pipe and exit successfully.
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let child = Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
        .arg("schema")
        .stdout(writer)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    failure(child.wait_with_output().unwrap(), "analyzer panic:");
}

#[test]
fn lsp_jobs_default_environment_validation_and_cli_precedence() {
    if let Ok(expected) = std::env::var("BSLA_TEST_JOBS_EXPECTED") {
        let mut args = vec!["bsl-architect", "analyze"];
        if std::env::var_os("BSLA_TEST_JOBS_OVERRIDE").is_some() {
            args.extend(["--lsp-jobs", "4"]);
        }
        let Subcommand::Analyze(common) = Cli::try_parse_from(args).unwrap().command else {
            panic!("Expected analyze");
        };
        let actual = common.effective_lsp_jobs().map_err(|e| e.to_string());
        if expected == "error" {
            assert_eq!(
                actual.unwrap_err(),
                "BSL_ARCHITECT_LSP_JOBS must be a positive integer"
            );
        } else {
            assert_eq!(actual.unwrap(), expected.parse::<u32>().unwrap());
        }
        return;
    }
    for (environment, cli, expected) in [
        (None, false, "2"),
        (Some("1"), false, "1"),
        (Some("4"), false, "4"),
        (Some("0"), false, "error"),
        (Some("-1"), false, "error"),
        (Some("много"), false, "error"),
        (Some("много"), true, "4"),
    ] {
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "lsp_jobs_default_environment_validation_and_cli_precedence",
            ])
            .env_remove("BSL_ARCHITECT_LSP_JOBS")
            .env_remove("BSLA_TEST_JOBS_OVERRIDE")
            .env("BSLA_TEST_JOBS_EXPECTED", expected);
        if let Some(value) = environment {
            child.env("BSL_ARCHITECT_LSP_JOBS", value);
        }
        if cli {
            child.env("BSLA_TEST_JOBS_OVERRIDE", "1");
        }
        let output = child.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
}

#[test]
fn report_size_options_have_the_same_defaults_and_overrides_in_every_report_mode() {
    for command in ["analyze", "diff", "query"] {
        let mut args = vec!["bsl-architect", command];
        if command == "query" {
            args.push("*");
        }
        let common = |command| match command {
            Subcommand::Analyze(c) => c,
            Subcommand::Diff(d) => d.common,
            Subcommand::Query(q) => q.common,
            _ => panic!("Expected a report command"),
        };
        let defaults = common(Cli::try_parse_from(&args).unwrap().command);
        assert!(!defaults.pretty_json);
        assert_eq!(defaults.comment_max_chars, 60_000);
        for value in ["0", "1", "70000"] {
            let mut custom = args.clone();
            custom.extend(["--pretty-json", "--comment-max-chars", value]);
            let parsed = common(Cli::try_parse_from(custom).unwrap().command);
            assert!(parsed.pretty_json);
            assert_eq!(parsed.comment_max_chars, value.parse::<usize>().unwrap());
        }
        for invalid in ["-1", "нечисло", "184467440737095516160"] {
            let mut invalid_args = args.clone();
            invalid_args.extend(["--comment-max-chars", invalid]);
            assert!(Cli::try_parse_from(invalid_args).is_err());
        }
        let help = run(&[command, "--help"]);
        assert_eq!(help.status.code(), Some(0));
        let help = String::from_utf8(help.stdout).unwrap();
        assert!(help.contains("--pretty-json"));
        assert!(help.contains("--comment-max-chars"));
        assert!(help.contains("60000"));
    }
}
