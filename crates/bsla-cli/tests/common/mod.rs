#![allow(dead_code)]
pub mod identity;
use bsla_cli::git::Repository;
use bsla_core::fs;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

pub struct Repo {
    pub dir: TempDir,
    pub git: Repository,
}

impl Repo {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "--initial-branch=main", "--template="]);
        git(dir.path(), &["config", "core.longpaths", "true"]);
        git(dir.path(), &["config", "core.autocrlf", "false"]);
        let repository = Repository::discover(dir.path()).unwrap();
        Self { dir, git: repository }
    }

    pub fn write(&self, path: &str, text: &str) {
        fs::write_text(self.dir.path().join(path), text).unwrap();
    }

    pub fn commit(&self) -> String {
        git(self.dir.path(), &["add", "--all"]);
        self.commit_index()
    }

    pub fn commit_index(&self) -> String {
        git(
            self.dir.path(),
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "core.hooksPath=",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-m",
                "Test revision",
            ],
        );
        git(self.dir.path(), &["rev-parse", "HEAD"]).trim().to_owned()
    }

    pub fn projects(&self) -> Vec<String> {
        bsla_cli::git::project_directories(&self.git.files("HEAD").unwrap())
    }
}

pub fn git(directory: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

pub fn long_file() -> String {
    format!(
        "Расширение/src/{}/Модуль.bsl",
        ["ОченьДлинныйКаталог1234567890"; 12].join("/")
    )
}
