//! Process lifecycle, locale, launch command and version detection.
use super::super::*;
use super::support::*;
use std::{
    os::unix::process::ExitStatusExt,
    panic::{AssertUnwindSafe, catch_unwind},
};

#[test]
fn process_drop_reaps_child_even_when_caller_unwinds() {
    let work = tempfile::tempdir().unwrap();
    let cfg = fake_java(work.path(), "#!/bin/sh\nexec /bin/cat\n");
    let transport = ProcessTransport::spawn(&cfg, &["tests".into()]).unwrap();
    let pid = transport.child.0.id();
    assert!(
        Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .status()
            .unwrap()
            .success()
    );
    let result = catch_unwind(AssertUnwindSafe(move || {
        let _owned = transport;
        panic!("Drop check");
    }));
    assert!(result.is_err());
    assert!(
        !Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    let generated: Value =
        serde_json::from_str(&fs::read_text(cfg.work_dir.join(".bsl-language-server.json")).unwrap())
            .unwrap();
    assert_eq!(generated["references"]["commonModuleAccessors"], json!([]));
    assert_eq!(generated["excludePaths"], json!(["tests"]));
}
#[test]
fn panic_reaps_child_that_does_not_exit_on_stdin_eof() {
    let work = tempfile::tempdir().unwrap();
    let cfg = fake_java(work.path(), "#!/bin/sh\nexec /bin/sleep 10\n");
    let transport = ProcessTransport::spawn(&cfg, &[]).unwrap();
    let pid = transport.child.0.id().to_string();
    assert!(
        Command::new("/bin/kill")
            .args(["-0", &pid])
            .status()
            .unwrap()
            .success()
    );
    let result = catch_unwind(AssertUnwindSafe(move || {
        let _owned = transport;
        panic!("Check process cleanup during panic");
    }));
    let alive = Command::new("/bin/kill")
        .args(["-0", &pid])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success();
    if alive {
        let _ = Command::new("/bin/kill").arg(&pid).status();
    }
    assert!(result.is_err());
    assert!(
        !alive,
        "Drop must terminate and reap the child before catch_unwind returns"
    );
}

#[test]
fn non_utf8_locale_is_replaced_for_the_server_in_posix_precedence_order() {
    // With no locale or an explicit POSIX locale Java cannot read Cyrillic paths.
    assert_eq!(utf8_locale_override(None, None, None), Some("C.UTF-8"));
    assert_eq!(utf8_locale_override(None, None, Some("POSIX")), Some("C.UTF-8"));
    assert_eq!(
        utf8_locale_override(None, None, Some("ru_RU.KOI8-R")),
        Some("C.UTF-8")
    );
    // All accepted UTF-8 spellings leave the environment unchanged.
    assert_eq!(utf8_locale_override(None, None, Some("en_US.UTF-8")), None);
    assert_eq!(utf8_locale_override(None, None, Some("C.utf8")), None);
    assert_eq!(utf8_locale_override(None, Some("ru_RU.UTF-8"), Some("C")), None);
    // LC_ALL takes precedence over LC_CTYPE and LANG. Treat empty values as unset.
    assert_eq!(
        utf8_locale_override(Some("C"), Some("ru_RU.UTF-8"), Some("ru_RU.UTF-8")),
        Some("C.UTF-8")
    );
    assert_eq!(
        utf8_locale_override(Some("ru_RU.UTF-8"), Some("C"), Some("C")),
        None
    );
    assert_eq!(
        utf8_locale_override(Some(""), Some(""), Some("ru_RU.UTF-8")),
        None
    );
    assert_eq!(
        utf8_locale_override(Some(""), Some("C"), Some("ru_RU.UTF-8")),
        Some("C.UTF-8")
    );
}
#[test]
fn server_command_sets_locale_only_on_linux_and_only_when_needed() {
    let work = tempfile::tempdir().unwrap();
    let cfg = fake_java(work.path(), "#!/bin/sh\nexit 0\n");
    let command =
        command_with_locale_cache(&cfg, &[], Instant::now() + TEST_WAIT, &OnceLock::new(), |_| {}).unwrap();
    let assigned = command
        .get_envs()
        .find(|(name, _)| *name == std::ffi::OsStr::new("LC_ALL"))
        .map(|(_, value)| value.map(|text| text.to_string_lossy().into_owned()));
    // The Java stub confirmed UTF-8, so even LANG=C needs no override.
    assert_eq!(assigned, None);
}
#[test]
fn child_receives_only_isolated_home_tmp_and_configuration() {
    let work = tempfile::tempdir().unwrap();
    let cfg = fake_java(
        work.path(),
        "#!/bin/sh\nprintf '%s\\n' \"$HOME\" \"$USERPROFILE\" \"$PWD\" \"$@\"\n",
    );
    let deadline = Instant::now() + TEST_WAIT;
    let mut command = command(&cfg, &["yaxunit".into()], deadline).unwrap();
    let (output, _) = capture_output(&mut command, deadline, "isolation").unwrap();
    let work = cfg.work_dir.to_string_lossy();
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(&lines[..2], &[work.as_ref(), work.as_ref()]);
    assert_eq!(
        std::fs::canonicalize(lines[2]).unwrap(),
        std::fs::canonicalize(&cfg.work_dir).unwrap()
    );
    for key in ["user.home", "java.io.tmpdir"] {
        assert!(lines.contains(&format!("-D{key}={work}").as_str()));
    }
    assert!(lines.contains(&format!("-Dapp.configuration.path={work}/.bsl-language-server.json").as_str()));
}
#[test]
fn version_command_timeout_and_missing_executables_are_errors() {
    let work = tempfile::tempdir().unwrap();
    let mut cfg = fake_java(work.path(), "#!/bin/sh\nwhile :; do :; done\n");
    cfg.startup_timeout = TIMEOUT;
    assert!(matches!(server_version(&cfg), Err(LspError::RequestTimeout(_))));
    cfg.java = work.path().join("absent");
    assert!(matches!(java_version(&cfg), Err(LspError::NoJava(_))));
    cfg.jar = work.path().join("absent.jar");
    assert!(matches!(server_version(&cfg), Err(LspError::NoJar(_))));
}
#[test]
fn stream_eof_and_exit_timeout_are_observable() {
    let work = tempfile::tempdir().unwrap();
    let cfg = fake_java(work.path(), "#!/bin/sh\nexit 0\n");
    let mut transport = ProcessTransport::spawn(&cfg, &[]).unwrap();
    assert!(matches!(transport.receive(TEST_WAIT), Err(LspError::Stream(_))));
    let cfg = fake_java(work.path(), "#!/bin/sh\nexec /bin/cat\n");
    let mut transport = ProcessTransport::spawn(&cfg, &[]).unwrap();
    assert!(matches!(
        transport.finish(TIMEOUT),
        Err(LspError::RequestTimeout(_))
    ));
}

#[test]
fn blocked_stdin_write_and_shutdown_obey_timeout() {
    let work = tempfile::tempdir().unwrap();
    // Bound the sleep so a failing test cannot leave a permanent process.
    let cfg = fake_java(work.path(), "#!/bin/sh\nexec /bin/sleep 30\n");
    let mut transport = ProcessTransport::spawn(&cfg, &[]).unwrap();
    let result = transport.send_timeout(&json!({"result":"x".repeat(1024*1024)}), TIMEOUT);
    assert!(matches!(result, Err(LspError::RequestTimeout(ref stage)) if stage == "stdin"));
    // The write timeout kills the process with signal 9 before it exits on its own.
    let status = wait_for(HANG_LIMIT, "Process still running after write timeout", || {
        transport.child.0.try_wait().unwrap()
    });
    assert_eq!(status.signal(), Some(9));
    finishes_within(HANG_LIMIT, "Drop after write timeout", move || drop(transport));

    let mut transport = ProcessTransport::spawn(&cfg, &[]).unwrap();
    let pid = transport.child.0.id().to_string();
    assert!(matches!(
        crate::client::shutdown(&mut transport, TIMEOUT),
        Err(LspError::RequestTimeout(_))
    ));
    finishes_within(HANG_LIMIT, "Drop after shutdown timeout", move || drop(transport));
    assert!(!is_alive(&pid), "Drop must terminate and reap the child");

    // Drop must kill and reap the live process that ignores stdin before its sleep ends.
    let transport = ProcessTransport::spawn(&cfg, &[]).unwrap();
    let pid = transport.child.0.id().to_string();
    assert!(is_alive(&pid));
    finishes_within(HANG_LIMIT, "Drop a live process", move || {
        drop(transport);
    });
    assert!(!is_alive(&pid), "Drop must terminate and reap the child");
}

struct Descendant(String);

impl Descendant {
    fn wait(work_dir: &std::path::Path) -> Self {
        let file = work_dir.join("descendant.pid");
        // Creation precedes writing. Wait for the full contents too.
        let pid = wait_for(TEST_WAIT, "Child PID did not appear", || {
            fs::read_text(&file)
                .ok()
                .filter(|text| text.ends_with('\n'))
                .and_then(|text| text.trim().parse::<u32>().ok())
                .filter(|pid| *pid > 0)
        });
        Self(pid.to_string())
    }

    fn assert_alive(&self) {
        assert!(
            Command::new("/bin/kill")
                .args(["-0", &self.0])
                .status()
                .unwrap()
                .success(),
            "Child must hold stdout until the check ends"
        );
    }
}

#[test]
fn descendant_pid_waits_for_complete_file_after_slow_start() {
    let work = tempfile::tempdir().unwrap();
    let cfg = fake_java(
        work.path(),
        "#!/bin/sh\n: > \"$HOME/descendant.pid\"\n/bin/sleep 1\nprintf '%s\\n' \"$$\" > \"$HOME/descendant.pid\"\nexec /bin/sleep 30\n",
    );
    let transport = ProcessTransport::spawn(&cfg, &[]).unwrap();
    let descendant = Descendant::wait(&cfg.work_dir);
    assert_eq!(descendant.0, transport.child.0.id().to_string());
    descendant.assert_alive();
}

impl Drop for Descendant {
    fn drop(&mut self) {
        let _ = Command::new("/bin/kill")
            .arg(&self.0)
            .stderr(Stdio::null())
            .status();
    }
}

#[test]
fn inherited_stdout_cannot_extend_version_or_drop_deadline() {
    let work = tempfile::tempdir().unwrap();
    let mut cfg = fake_java(
        work.path(),
        "#!/bin/sh\n/bin/sh -c 'printf \"%s\\n\" \"$$\" > \"$HOME/descendant.pid\"; exec /bin/sleep 120' &\nwhile [ ! -s \"$HOME/descendant.pid\" ]; do /bin/sleep 0.02; done\nprintf 'version: 1.1.0-rc.10\\n'\nexit 0\n",
    );
    cfg.startup_timeout = Duration::from_secs(5);
    // A child holds stdout for 120 seconds. Returning on time requires skipping the wait for EOF.
    let version_cfg = cfg.clone();
    let result = finishes_within(HANG_LIMIT, "Read version with inherited stdout", move || {
        server_version(&version_cfg)
    });
    let descendant = Descendant::wait(&cfg.work_dir);
    descendant.assert_alive();
    assert!(
        matches!(result, Err(LspError::RequestTimeout(ref stage)) if stage == "version: end of pipe streams")
    );
    drop(descendant);

    // Use a separate directory to avoid reading a stale PID.
    cfg.work_dir = work.path().join("transport");
    let mut transport = ProcessTransport::spawn(&cfg, &[]).unwrap();
    let descendant = Descendant::wait(&cfg.work_dir);
    transport.finish(TEST_WAIT).unwrap();
    finishes_within(
        HANG_LIMIT,
        "Drop with a live child inheriting stdout",
        move || drop(transport),
    );
    descendant.assert_alive();
}

#[test]
fn version_command_accepts_slow_success_within_startup_timeout() {
    let work = tempfile::tempdir().unwrap();
    // Allow slow startup up to the configured deadline.
    let cfg = fake_java(
        work.path(),
        "#!/bin/sh\n/bin/sleep 1\nprintf 'version: 1.1.0-rc.10\\n'\n",
    );
    assert_eq!(server_version(&cfg).unwrap(), "1.1.0-rc.10");
}

#[test]
fn java_version_ignores_environment_banner_and_rejects_missing_version() {
    let work = tempfile::tempdir().unwrap();
    for (script, expected) in [
        (
            "#!/bin/sh\nprintf 'Picked up JAVA_TOOL_OPTIONS: -Dsecret=/private/path\\nopenjdk version \"25.0.1\" 2026-10-20\\n' >&2\n",
            Some("openjdk version \"25.0.1\" 2026-10-20"),
        ),
        (
            "#!/bin/sh\nprintf 'java version \"21.0.10\"\\n' >&2\n",
            Some("java version \"21.0.10\""),
        ),
        ("#!/bin/sh\nexit 0\n", None),
        (
            "#!/bin/sh\nprintf 'Picked up JAVA_TOOL_OPTIONS: -Dsecret=/private/path\\n'\n",
            None,
        ),
    ] {
        let cfg = fake_java(work.path(), script);
        match expected {
            Some(expected) => assert_eq!(java_version(&cfg).unwrap(), expected),
            None => assert!(matches!(java_version(&cfg), Err(LspError::Protocol(_)))),
        }
    }
}
