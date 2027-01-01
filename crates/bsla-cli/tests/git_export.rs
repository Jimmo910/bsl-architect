#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use bsla_cli::{
    export,
    git::{Repository, project_directories},
};
use bsla_core::fs;
use common::{Repo, git, long_file};
use std::io::Cursor;
use std::path::Path;

#[test]
fn root_head_revision_files_and_merge_base() {
    let repo = Repo::new();
    repo.write(
        "Расширение/src/Configuration/Configuration.mdo",
        "<Конфигурация/>",
    );
    repo.write("Тесты/src/Configuration/Configuration.mdo", "<Тесты/>");
    let unusual_path = if cfg!(windows) {
        "Расширение/src/Имя с пробелом.bsl"
    } else {
        "Расширение/src/Имя с пробелом\tи\nстрокой.bsl"
    };
    repo.write(unusual_path, "Процедура Тест()\nКонецПроцедуры");
    repo.write(&long_file(), "Функция Тест() Экспорт\nВозврат 1;\nКонецФункции");
    repo.write("вне-проекта.txt", "External file");
    let first = repo.commit();
    let root = Repository::discover(repo.dir.path().join("Расширение/src")).unwrap();
    assert_eq!(
        std::fs::canonicalize(root.root()).unwrap(),
        std::fs::canonicalize(repo.dir.path()).unwrap()
    );
    assert_eq!(repo.git.resolve("main").unwrap(), first);
    assert_eq!(repo.git.head().unwrap(), first);
    let files = repo.git.files(&first).unwrap();
    assert_eq!(files.len(), 5);
    assert_eq!(project_directories(&files), ["Расширение", "Тесты"]);
    assert_eq!(
        files.iter().find(|file| file.path == unusual_path).unwrap().mode,
        "100644"
    );
    assert_eq!(
        files
            .iter()
            .find(|file| file.path == long_file())
            .unwrap()
            .object_type,
        "blob"
    );
    git(repo.dir.path(), &["checkout", "-b", "side"]);
    repo.write("side.txt", "Ветка");
    let side = repo.commit();
    git(repo.dir.path(), &["checkout", "main"]);
    repo.write("main.txt", "Главная");
    let main = repo.commit();
    assert_ne!(side, main);
    assert_ne!(side, first);
    assert_ne!(main, first);
    assert_eq!(repo.git.head().unwrap(), main);
    assert_eq!(repo.git.merge_base(&side, &main).unwrap(), first);
    assert_eq!(repo.git.files(&first).unwrap().len(), 5);
}

#[test]
fn dirty_only_inside_projects_tracks_index_untracked_and_renames() {
    let repo = Repo::new();
    repo.write("Проект/src/Configuration/Configuration.mdo", "Исходный");
    repo.write("Проект/модуль.bsl", "Исходный");
    repo.write("outside.txt", "Исходный");
    repo.commit();
    let projects = repo.projects();
    assert!(!repo.git.is_dirty(&projects).unwrap());
    repo.write("outside.txt", "Изменённый");
    repo.write("ПроектДругой/новый.bsl", "Сосед");
    assert!(!repo.git.is_dirty(&projects).unwrap());
    repo.write("Проект/новый.bsl", "Неотслеживаемый");
    assert!(repo.git.is_dirty(&projects).unwrap());
    repo.commit();
    repo.write("Проект/модуль.bsl", "Изменённый");
    assert!(repo.git.is_dirty(&projects).unwrap());
    git(repo.dir.path(), &["add", "--all"]);
    assert!(repo.git.is_dirty(&projects).unwrap());
    repo.commit();
    git(repo.dir.path(), &["mv", "Проект/модуль.bsl", "перенесён.bsl"]);
    assert!(repo.git.is_dirty(&projects).unwrap());
    assert!(!repo.git.is_dirty(&[]).unwrap());
}

#[test]
fn invalid_repository_and_revision_are_errors() {
    let directory = tempfile::tempdir().unwrap();
    assert!(
        Repository::discover(directory.path())
            .unwrap_err()
            .to_string()
            .contains("is not a Git working tree")
    );
    let repo = Repo::new();
    repo.commit();
    for revision in ["несуществующая", "--help", "HEAD:нет"] {
        assert!(
            repo.git
                .resolve(revision)
                .unwrap_err()
                .to_string()
                .contains("Git error")
        );
    }
}

#[test]
fn exports_only_projects_of_requested_revision_and_preserves_bytes() {
    let repo = Repo::new();
    repo.write(
        "Расширение/src/Configuration/Configuration.mdo",
        "<Конфигурация/>",
    );
    repo.write("Тесты/src/Configuration/Configuration.mdo", "<Тесты/>");
    repo.write(
        "Тесты/src/Вложенный/Тест.bsl",
        "Процедура Проверить()\r\nКонецПроцедуры\r\n",
    );
    repo.write(&long_file(), "Процедура Тест()\nКонецПроцедуры");
    repo.write("вне-проекта.txt", "Do not export");
    let base = repo.commit();
    repo.write(&long_file(), "Modified working tree");
    repo.write("Новый/src/Configuration/Configuration.mdo", "New project");
    let destination = tempfile::tempdir().unwrap();
    assert_eq!(
        export::revision(&repo.git, &base, destination.path()).unwrap(),
        ["Расширение", "Тесты"]
    );
    assert_eq!(
        fs::read_text(destination.path().join(long_file())).unwrap(),
        "Процедура Тест()\nКонецПроцедуры"
    );
    assert_eq!(
        fs::read_text(destination.path().join("Тесты/src/Вложенный/Тест.bsl")).unwrap(),
        "Процедура Проверить()\r\nКонецПроцедуры\r\n"
    );
    assert!(!destination.path().join("вне-проекта.txt").exists());
    assert!(!destination.path().join("Новый").exists());
}

#[test]
fn no_projects_exports_nothing_and_root_project_exports_its_tree() {
    let repo = Repo::new();
    repo.write("file.txt", "Файл");
    repo.commit();
    let destination = tempfile::tempdir().unwrap();
    assert_eq!(
        export::revision(&repo.git, "HEAD", destination.path()).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(std::fs::read_dir(destination.path()).unwrap().count(), 0);
    repo.write("src/Configuration/Configuration.mdo", "<Configuration/>");
    repo.commit();
    assert_eq!(
        export::revision(&repo.git, "HEAD", destination.path()).unwrap(),
        [""]
    );
    assert_eq!(
        fs::read_text(destination.path().join("file.txt")).unwrap(),
        "Файл"
    );
}

#[test]
fn project_names_are_literal_pathspecs() {
    let repo = Repo::new();
    repo.write("-проект[1]/src/Configuration/Configuration.mdo", "Конфигурация");
    repo.write("-проект1/лишний.txt", "Do not export");
    repo.commit();
    let destination = tempfile::tempdir().unwrap();
    assert_eq!(
        export::revision(&repo.git, "HEAD", destination.path()).unwrap(),
        ["-проект[1]"]
    );
    assert_eq!(
        fs::read_text(
            destination
                .path()
                .join("-проект[1]/src/Configuration/Configuration.mdo")
        )
        .unwrap(),
        "Конфигурация"
    );
    assert!(!destination.path().join("-проект1").exists());
}

// Build the header manually because tar::Builder rejects unsafe paths.
fn archive(name: &str, kind: u8) -> Vec<u8> {
    let mut header = tar::Header::new_gnu();
    header.set_size(if kind == b'0' { 3 } else { 0 });
    header.set_mode(0o644);
    header.set_entry_type(tar::EntryType::new(kind));
    header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
    header.set_cksum();
    let mut data = header.as_bytes().to_vec();
    if kind == b'0' {
        data.extend_from_slice(b"abc");
        data.resize(1024, 0);
    }
    data.resize(data.len() + 1024, 0);
    data
}

fn expected_tar_path_error(name: &str) -> &'static str {
    match name {
        "../outside" | "dir/../../outside" => "Tar path escapes the export directory",
        _ => "Absolute path in tar archive",
    }
}

#[test]
fn unpack_rejects_traversal_absolute_windows_paths_and_links() {
    for name in [
        "../outside",
        "dir/../../outside",
        "/outside",
        "C:/outside",
        "\\\\server\\share",
        "dir\\..\\outside",
    ] {
        let destination = tempfile::tempdir().unwrap();
        let error = export::unpack(Cursor::new(archive(name, b'0')), destination.path()).unwrap_err();
        assert_eq!(error.to_string(), expected_tar_path_error(name), "{name}");
        assert_eq!(std::fs::read_dir(destination.path()).unwrap().count(), 0);
    }
    for kind in *b"1236" {
        let destination = tempfile::tempdir().unwrap();
        assert!(
            export::unpack(Cursor::new(archive("ссылка", kind)), destination.path())
                .unwrap_err()
                .to_string()
                .contains("entry type")
        );
    }
}

#[test]
fn unpack_rejects_truncated_archive_and_existing_file() {
    let destination = tempfile::tempdir().unwrap();
    assert!(
        export::unpack(Cursor::new(vec![1; 512]), destination.path())
            .unwrap_err()
            .to_string()
            .contains("tar")
    );
    let mut truncated = archive("оборванный", b'0');
    truncated.truncate(513); // The header declares three bytes but only one remains.
    assert_eq!(
        export::unpack(Cursor::new(truncated), destination.path())
            .unwrap_err()
            .to_string(),
        "Truncated file in tar archive"
    );
    assert_eq!(fs::read_text(destination.path().join("оборванный")).unwrap(), "a");
    fs::write_text(destination.path().join("файл"), "Сохранить").unwrap();
    assert!(
        export::unpack(Cursor::new(archive("файл", b'0')), destination.path())
            .unwrap_err()
            .to_string()
            .contains("create a file")
    );
    assert_eq!(
        fs::read_text(destination.path().join("файл")).unwrap(),
        "Сохранить"
    );
}

#[cfg(unix)]
#[test]
fn unpack_does_not_follow_existing_symlink() {
    let destination = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), destination.path().join("ссылка")).unwrap();
    assert!(
        export::unpack(Cursor::new(archive("ссылка/файл", b'0')), destination.path())
            .unwrap_err()
            .to_string()
            .contains("link")
    );
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    let link = destination.path().join("корень");
    std::os::unix::fs::symlink(outside.path(), &link).unwrap();
    assert!(
        export::unpack(Cursor::new(archive("файл", b'0')), &link)
            .unwrap_err()
            .to_string()
            .contains("link")
    );
}

#[test]
fn paths_in_data_are_nfc() {
    let repo = Repo::new();
    repo.write("Проект/src/Configuration/Configuration.mdo", "Конфигурация");
    repo.write("Проект/и\u{306}.bsl", "Процедура Тест()\nКонецПроцедуры");
    repo.commit();
    assert_eq!(
        repo.git
            .files("HEAD")
            .unwrap()
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>(),
        ["Проект/src/Configuration/Configuration.mdo", "Проект/й.bsl"]
    );
    assert!(Path::new(&long_file()).as_os_str().len() > 260);
}

#[test]
fn missing_git_has_actionable_error() {
    if std::env::var_os("BSLA_TEST_NO_GIT").is_some() {
        let error = Repository::discover(".").unwrap_err();
        assert_eq!(
            error.to_string(),
            "Could not start git: check the installation and PATH"
        );
        return;
    }
    let empty = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "missing_git_has_actionable_error"])
        .env("BSLA_TEST_NO_GIT", "1")
        .env("PATH", empty.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn extended_tar_headers_cannot_override_safe_paths_with_traversal() {
    for path in ["../outside", "/absolute", "C:/absolute"] {
        let mut data = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut data);
            builder
                .append_pax_extensions([("path", path.as_bytes())])
                .unwrap();
            let mut header = tar::Header::new_ustar();
            header.set_size(3);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "safe", Cursor::new(b"abc"))
                .unwrap();
            builder.finish().unwrap();
        }
        let destination = tempfile::tempdir().unwrap();
        assert_eq!(
            export::unpack(Cursor::new(data), destination.path())
                .unwrap_err()
                .to_string(),
            expected_tar_path_error(path)
        );
        assert_eq!(std::fs::read_dir(destination.path()).unwrap().count(), 0);
    }
}

#[test]
fn dirty_deletion_and_rename_into_project_are_detected() {
    let repo = Repo::new();
    repo.write("Проект/src/Configuration/Configuration.mdo", "Конфигурация");
    repo.write("Проект/файл.bsl", "Содержимое");
    repo.write("outside.txt", "Снаружи");
    repo.commit();
    let projects = repo.projects();
    git(repo.dir.path(), &["mv", "outside.txt", "Проект/перенесён.bsl"]);
    assert!(repo.git.is_dirty(&projects).unwrap());
    repo.commit();
    // Moving the file outside Git leaves a deletion in the working tree status.
    std::fs::rename(
        fs::extended(repo.dir.path().join("Проект/файл.bsl")),
        fs::extended(repo.dir.path().join("снаружи.bsl")),
    )
    .unwrap();
    assert!(repo.git.is_dirty(&projects).unwrap());
    git(repo.dir.path(), &["add", "-u"]);
    assert!(repo.git.is_dirty(&projects).unwrap());
}

#[test]
fn export_attributes_cannot_remove_or_substitute_revision_inputs() {
    let repo = Repo::new();
    repo.write("Проект/src/Configuration/Configuration.mdo", "Конфигурация");
    repo.write(
        "Проект/src/Модуль.bsl",
        "// $Format:%H$\nПроцедура Тест()\nКонецПроцедуры\n",
    );
    repo.write(
        ".gitattributes",
        "Configuration.mdo export-ignore\n*.bsl export-subst\n",
    );
    let sha = repo.commit();
    let archive = std::process::Command::new("git")
        .arg("-C")
        .arg(repo.dir.path())
        .args(["archive", "--format=tar", &sha])
        .output()
        .unwrap();
    assert!(archive.status.success());
    let raw = tempfile::tempdir().unwrap();
    export::unpack(Cursor::new(archive.stdout), raw.path()).unwrap();
    assert!(
        !raw.path()
            .join("Проект/src/Configuration/Configuration.mdo")
            .exists()
    );
    assert_eq!(
        fs::read_text(raw.path().join("Проект/src/Модуль.bsl")).unwrap(),
        format!("// {sha}\nПроцедура Тест()\nКонецПроцедуры\n")
    );
    let destination = tempfile::tempdir().unwrap();
    let projects = export::revision(&repo.git, &sha, destination.path()).unwrap();
    assert_eq!(projects, ["Проект"]);
    assert_eq!(
        fs::read_text(
            destination
                .path()
                .join(&projects[0])
                .join("src/Configuration/Configuration.mdo")
        )
        .unwrap(),
        "Конфигурация"
    );
    assert_eq!(
        fs::read_text(destination.path().join("Проект/src/Модуль.bsl")).unwrap(),
        "// $Format:%H$\nПроцедура Тест()\nКонецПроцедуры\n"
    );
}

#[test]
fn ignored_analysis_inputs_make_the_project_dirty() {
    for pattern in ["*.bsl", "Каталог/Проект/src/CommonModules/", "Каталог/"] {
        let repo = Repo::new();
        repo.write(
            "Каталог/Проект/src/Configuration/Configuration.mdo",
            "Конфигурация",
        );
        repo.write("Каталог/Проект/src/CommonModules/Тест/Тест.mdo", "Common module");
        repo.commit();
        repo.write(".gitignore", pattern);
        repo.commit();
        assert!(!repo.git.is_dirty(&repo.projects()).unwrap());
        repo.write(
            "Каталог/Проект/src/CommonModules/Тест/Module.bsl",
            "Процедура Тест()\nКонецПроцедуры",
        );
        assert_eq!(
            git(
                repo.dir.path(),
                &["status", "--porcelain=v1", "-z", "--untracked-files=all"]
            ),
            ""
        );
        assert!(repo.git.is_dirty(&repo.projects()).unwrap(), "{pattern}");
    }
}

#[test]
fn git_repository_selection_environment_is_ignored() {
    if let Ok(path) = std::env::var("BSLA_TEST_REPOSITORY") {
        let expected = std::env::var("BSLA_TEST_SHA").unwrap();
        let repository = Repository::discover(&path).unwrap();
        assert_eq!(
            std::fs::canonicalize(repository.root()).unwrap(),
            std::fs::canonicalize(&path).unwrap()
        );
        assert_eq!(repository.head().unwrap(), expected);
        assert_eq!(repository.resolve("HEAD").unwrap(), expected);
        assert_eq!(repository.merge_base("HEAD", "HEAD").unwrap(), expected);
        assert_eq!(
            project_directories(&repository.files("HEAD").unwrap()),
            ["Нужный"]
        );
        assert!(!repository.is_dirty(&["Нужный".into()]).unwrap());
        let target = tempfile::tempdir().unwrap();
        assert_eq!(
            export::revision(&repository, "HEAD", target.path()).unwrap(),
            ["Нужный"]
        );
        return;
    }
    let wanted = Repo::new();
    wanted.write("Нужный/src/Configuration/Configuration.mdo", "Нужный");
    let sha = wanted.commit();
    let foreign = Repo::new();
    foreign.write("Чужой/src/Configuration/Configuration.mdo", "Чужой");
    assert_ne!(foreign.commit(), sha);
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "git_repository_selection_environment_is_ignored"])
        .env("BSLA_TEST_REPOSITORY", wanted.dir.path())
        .env("BSLA_TEST_SHA", sha)
        .env("GIT_DIR", foreign.dir.path().join(".git"))
        .env("GIT_WORK_TREE", foreign.dir.path())
        .env("GIT_COMMON_DIR", foreign.dir.path().join(".git"))
        .env("GIT_INDEX_FILE", foreign.dir.path().join(".git/index"))
        .env("GIT_OBJECT_DIRECTORY", foreign.dir.path().join(".git/objects"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn exported_project_paths_are_openable_nfc_and_collisions_are_rejected() {
    let repo = Repo::new();
    git(repo.dir.path(), &["config", "core.precomposeunicode", "false"]);
    repo.write("и\u{306}/src/Configuration/Configuration.mdo", "Конфигурация");
    repo.write("и\u{306}/src/и\u{306}.bsl", "Процедура Тест()\nКонецПроцедуры");
    repo.commit();
    let destination = tempfile::tempdir().unwrap();
    let projects = export::revision(&repo.git, "HEAD", destination.path()).unwrap();
    assert_eq!(projects, ["й"]);
    assert_eq!(
        fs::read_text(
            destination
                .path()
                .join(&projects[0])
                .join("src/Configuration/Configuration.mdo")
        )
        .unwrap(),
        "Конфигурация"
    );
    assert_eq!(
        fs::read_text(destination.path().join(&projects[0]).join("src/й.bsl")).unwrap(),
        "Процедура Тест()\nКонецПроцедуры"
    );
    // Write both spellings directly to the index even on macOS filesystems.
    let oid = git(
        repo.dir.path(),
        &["rev-parse", "HEAD:и\u{306}/src/Configuration/Configuration.mdo"],
    );
    git(
        repo.dir.path(),
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("100644,{},й/src/Configuration/Configuration.mdo", oid.trim()),
        ],
    );
    git(
        repo.dir.path(),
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
            "-m",
            "Коллизия",
        ],
    );
    let target = tempfile::tempdir().unwrap();
    assert_eq!(
        export::revision(&repo.git, "HEAD", target.path())
            .unwrap_err()
            .to_string(),
        "Git path collision after NFC normalization"
    );
    assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn non_utf8_paths_outside_projects_do_not_break_status_or_tree() {
    use std::os::unix::ffi::OsStringExt;
    let repo = Repo::new();
    repo.write("Проект/src/Configuration/Configuration.mdo", "Конфигурация");
    repo.commit();
    let oid = git(
        repo.dir.path(),
        &["rev-parse", "HEAD:Проект/src/Configuration/Configuration.mdo"],
    );
    let stage = |path: Vec<u8>| {
        let mut argument = format!("100644,{},", oid.trim()).into_bytes();
        argument.extend(path);
        let result = std::process::Command::new("git")
            .arg("-C")
            .arg(repo.dir.path())
            .args(["update-index", "--add", "--cacheinfo"])
            .arg(std::ffi::OsString::from_vec(argument))
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    };
    // The Git index accepts arbitrary bytes even when the OS rejects those names on disk.
    stage(b"outside-\xff".to_vec());
    repo.commit_index();
    assert!(!repo.git.is_dirty(&["Проект".into()]).unwrap());
    let files = repo.git.files("HEAD").unwrap();
    assert_eq!(
        files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(),
        ["Проект/src/Configuration/Configuration.mdo"]
    );
    assert_eq!(project_directories(&files), ["Проект"]);
    stage(["Проект/".as_bytes(), b"\xff"].concat());
    repo.commit_index();
    assert!(repo.git.is_dirty(&["Проект".into()]).unwrap());
    assert_eq!(
        repo.git.files("HEAD").unwrap_err().to_string(),
        "Path inside EDT project is not valid UTF-8"
    );
}
