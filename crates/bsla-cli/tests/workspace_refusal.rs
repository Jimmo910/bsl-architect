#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Run the CLI with a Java stub to verify that multiple main configurations trigger rejection before
//! server startup or cache lookup. Skip on systems without sh.
mod common;
use bsla_cli::cache::{Cache, CacheKey, CachedRevision};
use bsla_core::{LspIndex, OwnExtraction, Settings, fs};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const BASE: &str = "<Configuration uuid=\"{name}\"><name>{name}</name></Configuration>";
const EXTENSION: &str = "<Configuration uuid=\"{name}\"><name>{name}</name>\
    <configurationExtensionPurpose>AddOn</configurationExtensionPurpose></Configuration>";
const BSL_LS_VERSION: &str = "1.1.0-test";
const REFUSAL: &str = "contains multiple main configurations: ";

/// The Java stub answers Java and server version requests. It logs any other invocation as
/// server-started and fails.
struct Environment {
    directory: tempfile::TempDir,
    java: PathBuf,
    jar: PathBuf,
    log: PathBuf,
}

impl Environment {
    /// Return None to skip when sh or chmod is unavailable.
    fn new() -> Option<Self> {
        if std::env::consts::FAMILY != "unix" {
            eprintln!("Skipped: the Java stub requires sh");
            return None;
        }
        let directory = tempfile::tempdir().unwrap();
        let log = directory.path().join("calls.log");
        let java = directory.path().join("java");
        fs::write_text(
            &java,
            &format!(
                "#!/bin/sh\n\
                 for last in \"$@\"; do :; done\n\
                 case \"$last\" in\n\
                 -version) echo java-version >> '{log}'; echo 'openjdk version \"21.0.2\" 2024-01-16' >&2; exit 0;;\n\
                 version) echo server-version >> '{log}'; echo 'version: {BSL_LS_VERSION}'; exit 0;;\n\
                 esac\n\
                 echo server-started >> '{log}'\n\
                 exit 3\n",
                log = log.display()
            ),
        )
        .unwrap();
        let status = Command::new("chmod").arg("755").arg(&java).status().unwrap();
        assert!(status.success());
        let jar = directory.path().join("server.jar");
        fs::write_text(&jar, "Unused: simulated server").unwrap();
        Some(Self {
            directory,
            java,
            jar,
            log,
        })
    }

    fn cache_dir(&self) -> PathBuf {
        self.directory.path().join("cache")
    }

    fn out_dir(&self) -> PathBuf {
        self.directory.path().join("out")
    }

    /// Run bsl-architect with the requested command, repository and arguments using the Java stub.
    fn run(&self, command: &str, repo: &Path, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bsl-architect"))
            .arg(command)
            .args(extra)
            .arg("--repo")
            .arg(repo)
            .arg("--bsl-ls-jar")
            .arg(&self.jar)
            .arg("--java")
            .arg(&self.java)
            .arg("--cache-dir")
            .arg(self.cache_dir())
            .arg("--out")
            .arg(self.out_dir())
            .arg("--no-history")
            .env_remove("BSL_LS_JAR")
            .env_remove("CI_MERGE_REQUEST_DIFF_BASE_SHA")
            .env_remove("BSL_ARCHITECT_LSP_JOBS")
            .output()
            .unwrap()
    }

    /// Inspect only server-started. Version checks vary by platform because Linux also checks path
    /// encoding.
    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Cache revision sha in the pipeline format for a layout without a project at ".".
    fn fill_cache(&self, sha: &str) {
        let key = CacheKey::new(
            sha,
            &format!("{}:cli-r5:None", env!("CARGO_PKG_VERSION")),
            BSL_LS_VERSION,
            &Settings::default(),
        )
        .unwrap();
        let value = CachedRevision {
            own: OwnExtraction::default(),
            lsp: LspIndex {
                server_version: BSL_LS_VERSION.into(),
                references: BTreeMap::new(),
                symbols: BTreeMap::new(),
            },
        };
        Cache::new(Some(&self.cache_dir()))
            .store(&key, false, &value)
            .unwrap();
    }

    /// Only version checks are allowed, in any number or order. A server launch logs server-started.
    fn assert_server_not_started(&self, context: &str) {
        let others: Vec<String> = self
            .calls()
            .into_iter()
            .filter(|call| call != "java-version" && call != "server-version")
            .collect();
        assert!(
            others.is_empty(),
            "unexpected calls besides version checks {others:?}: {context}"
        );
    }
}

/// Each project supplies a directory and a Configuration.mdo template.
fn write_projects(root: &Path, layout: &[(&str, &str)]) {
    for (directory, template) in layout {
        fs::write_text(
            root.join(directory).join("src/Configuration/Configuration.mdo"),
            &template.replace("{name}", directory),
        )
        .unwrap();
    }
}

fn last_line(output: &Output) -> String {
    String::from_utf8(output.stderr.clone())
        .unwrap()
        .lines()
        .last()
        .unwrap()
        .to_owned()
}

/// Expect exit code 1 and a final line naming the run and all main projects. Only version checks may
/// run.
fn assert_refusal(environment: &Environment, output: &Output, run: &str, names: &[&str]) {
    let line = last_line(output);
    assert_eq!(output.status.code(), Some(1), "{line}");
    let prefix = format!("Exit code: 1 - BSL LS workspace (run \"{run}\") {REFUSAL}");
    assert!(line.starts_with(&prefix), "{line}");
    let listed = line.strip_prefix(&prefix).unwrap();
    for name in names {
        assert!(
            listed.starts_with(&format!("\"{name}\"")) || listed.contains(&format!(", \"{name}\"")),
            "{line}"
        );
    }
    environment.assert_server_not_started(&line);
}

fn assert_no_refusal(output: &Output) {
    let log = String::from_utf8(output.stderr.clone()).unwrap();
    assert_eq!(output.status.code(), Some(0), "{log}");
    assert!(!log.contains(REFUSAL), "{log}");
}

#[test]
fn analyze_refuses_two_production_base_configurations_before_the_server() {
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = tempfile::tempdir().unwrap();
    write_projects(repo.path(), &[("Рабочий", BASE), ("Доп", BASE)]);
    let output = environment.run("analyze", repo.path(), &[]);
    assert_refusal(&environment, &output, "production code", &["Рабочий", "Доп"]);
}

#[test]
fn analyze_refuses_a_second_base_configuration_seen_by_the_tests_run() {
    // There is one production project. The test run sees both main configurations from the revision
    // root.
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = tempfile::tempdir().unwrap();
    write_projects(repo.path(), &[("Рабочий", BASE), ("yaxunit", BASE)]);
    let output = environment.run("analyze", repo.path(), &[]);
    assert_refusal(&environment, &output, "tests", &["Рабочий", "yaxunit"]);
}

#[test]
fn extension_layout_runs_without_refusal_and_without_the_server() {
    // Extensions pass validation. With no modules the server is unnecessary.
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = tempfile::tempdir().unwrap();
    write_projects(
        repo.path(),
        &[("Рабочий", BASE), ("Доп", EXTENSION), ("yaxunit", EXTENSION)],
    );
    let output = environment.run("analyze", repo.path(), &[]);
    assert_no_refusal(&output);
    environment.assert_server_not_started("run without rejection");
}

#[test]
fn analyze_refuses_before_reading_a_filled_cache() {
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = common::Repo::new();
    write_projects(repo.dir.path(), &[("Рабочий", BASE), ("Доп", BASE)]);
    let sha = repo.commit();
    environment.fill_cache(&sha);
    let output = environment.run("analyze", repo.dir.path(), &[]);
    assert_refusal(&environment, &output, "production code", &["Рабочий", "Доп"]);
}

#[test]
fn filled_cache_of_a_valid_layout_is_read_by_the_same_run() {
    // A valid layout reads the prepared head cache entry.
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = common::Repo::new();
    write_projects(repo.dir.path(), &[("Рабочий", BASE), ("Доп", EXTENSION)]);
    let sha = repo.commit();
    environment.fill_cache(&sha);
    let output = environment.run("analyze", repo.dir.path(), &[]);
    assert_no_refusal(&output);
    let log = String::from_utf8(output.stderr).unwrap();
    assert!(log.contains("head: cache"), "{log}");
    environment.assert_server_not_started(&log);
}

#[test]
fn diff_refuses_two_base_configurations_in_the_base_revision() {
    // Only the Git base has two main configurations. The head has one.
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = common::Repo::new();
    write_projects(repo.dir.path(), &[("Рабочий", BASE), ("Доп", BASE)]);
    let base = repo.commit();
    write_projects(repo.dir.path(), &[("Доп", EXTENSION)]);
    repo.commit();
    let output = environment.run("diff", repo.dir.path(), &["--base", &base]);
    assert_refusal(&environment, &output, "production code", &["Рабочий", "Доп"]);
}

#[test]
fn diff_refuses_the_base_revision_before_reading_its_filled_cache() {
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = common::Repo::new();
    write_projects(repo.dir.path(), &[("Рабочий", BASE), ("Доп", BASE)]);
    let base = repo.commit();
    environment.fill_cache(&base);
    write_projects(repo.dir.path(), &[("Доп", EXTENSION)]);
    repo.commit();
    let output = environment.run("diff", repo.dir.path(), &["--base", &base]);
    assert_refusal(&environment, &output, "production code", &["Рабочий", "Доп"]);
}

#[test]
fn diff_refuses_two_base_configurations_in_the_base_directory() {
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = common::Repo::new();
    write_projects(repo.dir.path(), &[("Рабочий", BASE), ("Доп", EXTENSION)]);
    repo.commit();
    let base = tempfile::tempdir().unwrap();
    write_projects(base.path(), &[("Рабочий", BASE), ("Доп", BASE)]);
    let output = environment.run(
        "diff",
        repo.dir.path(),
        &["--base-dir", base.path().to_str().unwrap()],
    );
    assert_refusal(&environment, &output, "production code", &["Рабочий", "Доп"]);
}

#[test]
fn diff_accepts_the_same_layouts_with_extensions_in_both_revisions() {
    // Comparison succeeds when the base has only one main configuration.
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = common::Repo::new();
    write_projects(repo.dir.path(), &[("Рабочий", BASE), ("Доп", EXTENSION)]);
    repo.commit();
    let base = tempfile::tempdir().unwrap();
    write_projects(base.path(), &[("Рабочий", BASE), ("Доп", EXTENSION)]);
    let output = environment.run(
        "diff",
        repo.dir.path(),
        &["--base-dir", base.path().to_str().unwrap()],
    );
    assert_no_refusal(&output);
    environment.assert_server_not_started("comparison without rejection");
}

#[test]
fn filled_cache_of_a_valid_base_revision_is_read_by_the_diff() {
    // Check that the valid base layout reads the prepared cache entry.
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = common::Repo::new();
    write_projects(repo.dir.path(), &[("Рабочий", BASE), ("Доп", EXTENSION)]);
    let base = repo.commit();
    environment.fill_cache(&base);
    write_projects(repo.dir.path(), &[("Эти", EXTENSION)]);
    repo.commit();
    let output = environment.run("diff", repo.dir.path(), &["--base", &base]);
    assert_no_refusal(&output);
    let log = String::from_utf8(output.stderr).unwrap();
    assert!(log.contains("base: cache"), "{log}");
    environment.assert_server_not_started(&log);
}

#[test]
fn query_refuses_two_base_configurations_before_the_server() {
    let Some(environment) = Environment::new() else {
        return;
    };
    let repo = tempfile::tempdir().unwrap();
    write_projects(repo.path(), &[("Рабочий", BASE), ("Доп", BASE)]);
    let output = environment.run("query", repo.path(), &["*"]);
    assert_refusal(&environment, &output, "production code", &["Рабочий", "Доп"]);
}
