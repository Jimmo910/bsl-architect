//! Isolate the process, bound wait times and ensure termination.
use crate::{LspConfig, LspError, Transport, uri, wire};
use bsla_core::fs;
use serde_json::{Value, json};
use std::{
    io::{BufReader, Read},
    process::{Child, Command, Stdio},
    sync::{
        OnceLock,
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

struct OwnedChild(Child);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

/// If the Java probe fails, check the first nonempty POSIX variable (`LC_ALL`, `LC_CTYPE`, `LANG`). Use `C.UTF-8`
/// if its value lacks UTF-8.
fn utf8_locale_override(
    lc_all: Option<&str>,
    lc_ctype: Option<&str>,
    lang: Option<&str>,
) -> Option<&'static str> {
    let effective = [lc_all, lc_ctype, lang]
        .into_iter()
        .flatten()
        .find(|value| !value.is_empty());
    let utf8 = effective.is_some_and(|value| {
        let folded = value.to_ascii_lowercase();
        folded.contains("utf-8") || folded.contains("utf8")
    });
    (!utf8).then_some("C.UTF-8")
}

static JAVA_LOCALE: OnceLock<Option<&'static str>> = OnceLock::new();
const LOCALE_WARNING: &str = "Warning: UTF-8 locale unavailable. Paths with non-ASCII names may fail to open";

fn effective_env(command: &Command, name: &str) -> Option<String> {
    match command
        .get_envs()
        .find(|(key, _)| *key == std::ffi::OsStr::new(name))
    {
        Some((_, value)) => value.and_then(|value| value.to_str().map(str::to_owned)),
        None => std::env::var(name).ok(),
    }
}

fn java_path_encoding(
    command: &Command,
    deadline: Instant,
    locale: Option<&str>,
) -> Result<String, LspError> {
    let mut probe = Command::new(command.get_program());
    probe.args(command.get_args());
    for (name, value) in command.get_envs() {
        if let Some(value) = value {
            probe.env(name, value);
        } else {
            probe.env_remove(name);
        }
    }
    if let Some(work) = command.get_current_dir() {
        probe.current_dir(work);
    }
    if let Some(locale) = locale {
        probe.env("LC_ALL", locale);
    }
    probe.args(["-XshowSettings:properties", "-version"]);
    // Reserve time for server startup even if the probe fails or hangs.
    let budget = deadline.saturating_duration_since(Instant::now()) / 4;
    let probe_deadline = Instant::now() + budget.min(Duration::from_secs(2));
    let (_, stderr) = capture_output(&mut probe, probe_deadline, "sun.jnu.encoding")?;
    stderr
        .lines()
        .find_map(|line| {
            let (key, value) = line.trim().split_once('=')?;
            (key.trim() == "sun.jnu.encoding").then(|| value.trim().to_owned())
        })
        .filter(|value| !value.is_empty())
        .ok_or_else(|| LspError::Protocol("Java did not return sun.jnu.encoding".into()))
}

fn configure_locale(
    command: &mut Command,
    deadline: Instant,
    cache: &OnceLock<Option<&'static str>>,
    warn: impl FnOnce(&str),
) {
    let locale = cache.get_or_init(|| {
        let is_utf8 =
            |encoding: &str| encoding.eq_ignore_ascii_case("UTF-8") || encoding.eq_ignore_ascii_case("UTF8");
        let fallback = utf8_locale_override(
            effective_env(command, "LC_ALL").as_deref(),
            effective_env(command, "LC_CTYPE").as_deref(),
            effective_env(command, "LANG").as_deref(),
        );
        match java_path_encoding(command, deadline, None) {
            Ok(encoding) if is_utf8(&encoding) => None,
            Ok(_) => {
                match java_path_encoding(command, deadline, Some("C.UTF-8")) {
                    Ok(encoding) if !is_utf8(&encoding) => warn(LOCALE_WARNING),
                    Err(_) => return fallback,
                    _ => {}
                }
                Some("C.UTF-8")
            }
            Err(_) => fallback,
        }
    });
    if let Some(locale) = locale {
        command.env("LC_ALL", locale);
    }
}

fn command(cfg: &LspConfig, exclude: &[String], deadline: Instant) -> Result<Command, LspError> {
    command_with_locale_cache(cfg, exclude, deadline, &JAVA_LOCALE, |warning| {
        eprintln!("{warning}")
    })
}

fn command_with_locale_cache(
    cfg: &LspConfig,
    exclude: &[String],
    deadline: Instant,
    locale_cache: &OnceLock<Option<&'static str>>,
    warn: impl FnOnce(&str),
) -> Result<Command, LspError> {
    // Pass standard Windows paths on the Java command line via bsla_core::fs::plain.
    let work = fs::plain(uri::absolute(&cfg.work_dir)?);
    std::fs::create_dir_all(fs::extended(&work)).map_err(|error| LspError::File(error.to_string()))?;
    let jar = fs::plain(uri::absolute(&cfg.jar)?);
    if !fs::extended(&jar).is_file() {
        return Err(LspError::NoJar(fs::display_path(&cfg.jar)));
    }
    let config = work.join(".bsl-language-server.json");
    fs::write_text(
        &config,
        &json!({
            "language":"en", "sendErrors":"never",
            "diagnostics":{"computeTrigger":"never", "mode":"OFF", "analyzeOnStart":false},
            "references":{"commonModuleAccessors":[]}, "excludePaths":exclude
        })
        .to_string(),
    )
    .map_err(|error| LspError::File(error.to_string()))?;
    let java = if cfg.java.components().count() > 1 {
        fs::plain(uri::absolute(&cfg.java)?)
    } else {
        cfg.java.clone()
    };
    let mut command = Command::new(java);
    command
        .args(&cfg.jvm_args)
        .arg(format!("-Duser.home={}", work.display()))
        .arg(format!("-Djava.io.tmpdir={}", work.display()))
        .arg(format!("-Dapp.configuration.path={}", config.display()))
        .env("HOME", &work)
        .env("USERPROFILE", &work)
        .current_dir(work)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // On macOS and Windows, Java filenames are independent of the process locale.
    if cfg!(target_os = "linux") {
        configure_locale(&mut command, deadline, locale_cache, warn);
    }
    command.arg("-jar").arg(jar);
    Ok(command)
}

/// Retry briefly on "Text file busy". Linux can refuse to run a newly written executable while another process
/// holds its write descriptor between fork and exec. Limit retries to two seconds or the remaining startup time,
/// whichever is shorter.
fn spawn_when_executable_is_free(command: &mut Command, deadline: Instant) -> std::io::Result<Child> {
    spawn_retrying(|| command.spawn(), Instant::now, thread::sleep, deadline)
}

/// Retry window for a busy executable.
const SPAWN_RETRY_WINDOW: Duration = Duration::from_secs(2);
/// Pause between attempts. Shorten the last pause to fit the remaining window.
const SPAWN_RETRY_PAUSE: Duration = Duration::from_millis(20);

/// Inject the attempt, clock and sleep functions so tests can check the `SPAWN_RETRY_WINDOW` and deadline passed
/// to `retry_while_busy` with a simulated clock.
fn spawn_retrying<T>(
    attempt: impl FnMut() -> std::io::Result<T>,
    clock: impl Fn() -> Instant,
    pause: impl FnMut(Duration),
    deadline: Instant,
) -> std::io::Result<T> {
    retry_while_busy(attempt, clock, pause, deadline, SPAWN_RETRY_WINDOW)
}

/// Inject the attempt, clock and sleep functions so tests can count attempts without relying on wall-clock timing.
fn retry_while_busy<T>(
    mut attempt: impl FnMut() -> std::io::Result<T>,
    clock: impl Fn() -> Instant,
    mut pause: impl FnMut(Duration),
    deadline: Instant,
    window: Duration,
) -> std::io::Result<T> {
    let timed_out = || std::io::Error::new(std::io::ErrorKind::TimedOut, "Startup timed out");
    let retry_deadline = deadline.min(clock() + window);
    loop {
        if clock() >= deadline {
            return Err(timed_out());
        }
        match attempt() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                let now = clock();
                if now < retry_deadline {
                    pause(SPAWN_RETRY_PAUSE.min(retry_deadline.saturating_duration_since(now)));
                } else if retry_deadline == deadline {
                    // The startup deadline limits the retry window. Handle exhaustion explicitly to avoid
                    // timing-dependent results at the deadline.
                    return Err(timed_out());
                } else {
                    return Err(error);
                }
            }
            result => return result,
        }
    }
}

fn spawn(command: &mut Command, deadline: Instant) -> Result<OwnedChild, LspError> {
    spawn_when_executable_is_free(command, deadline)
        .map(OwnedChild)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                LspError::NoJava(error.to_string())
            } else if error.kind() == std::io::ErrorKind::TimedOut {
                LspError::RequestTimeout("spawn".into())
            } else {
                LspError::Startup(error.to_string())
            }
        })
}

pub(crate) struct ProcessTransport {
    child: OwnedChild,
    outgoing: Option<SyncSender<Vec<Value>>>,
    written: Receiver<Result<(), LspError>>,
    writer: Option<JoinHandle<()>>,
    write_timeout: Duration,
    incoming: Receiver<Result<Value, LspError>>,
    reader: Option<JoinHandle<()>>,
    start: Instant,
}
impl ProcessTransport {
    pub(crate) fn spawn(cfg: &LspConfig, exclude: &[String]) -> Result<Self, LspError> {
        let start = Instant::now();
        validate_timeout(cfg.startup_timeout)?;
        let deadline = start + cfg.startup_timeout;
        let mut command = command(cfg, exclude, deadline)?;
        let stderr_path = uri::absolute(&cfg.work_dir)?.join("stderr.log");
        // Pass the descriptor to the process. The extended form preserves long path support.
        fs::write_text(&stderr_path, "").map_err(|error| LspError::File(error.to_string()))?;
        let stderr = std::fs::OpenOptions::new()
            .write(true)
            .open(fs::extended(stderr_path))
            .map_err(|error| LspError::File(error.to_string()))?;
        command.arg("lsp").stderr(stderr);
        let mut child = spawn(&mut command, deadline)?;
        let mut stdin = child
            .0
            .stdin
            .take()
            .ok_or_else(|| LspError::Startup("Missing stdin".into()))?;
        let stdout = child
            .0
            .stdout
            .take()
            .ok_or_else(|| LspError::Startup("Missing stdout".into()))?;
        let (sender, incoming) = mpsc::channel();
        let reader = thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let message = wire::read_frame(&mut reader);
                let failed = message.is_err();
                if sender.send(message).is_err() || failed {
                    break;
                }
            }
        });
        let (outgoing, messages) = mpsc::sync_channel::<Vec<Value>>(1);
        let (ack, written) = mpsc::channel();
        let writer = thread::spawn(move || {
            while let Ok(message) = messages.recv() {
                let result = wire::write_frames(&mut stdin, &message);
                let failed = result.is_err();
                if ack.send(result).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            outgoing: Some(outgoing),
            written,
            writer: Some(writer),
            write_timeout: cfg.request_timeout,
            incoming,
            reader: Some(reader),
            start,
        })
    }
}
impl Transport for ProcessTransport {
    fn send(&mut self, message: &Value) -> Result<(), LspError> {
        self.send_timeout(message, self.write_timeout)
    }
    fn send_timeout(&mut self, message: &Value, timeout: Duration) -> Result<(), LspError> {
        self.send_window_timeout(std::slice::from_ref(message), timeout)
    }
    fn send_window_timeout(&mut self, messages: &[Value], timeout: Duration) -> Result<(), LspError> {
        validate_timeout(timeout)?;
        let start = Instant::now();
        self.outgoing
            .as_ref()
            .ok_or_else(|| LspError::Stream("stdin closed".into()))?
            .try_send(messages.to_vec())
            .map_err(|error| LspError::Stream(error.to_string()))?;
        match self.written.recv_timeout(timeout.saturating_sub(start.elapsed())) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let _ = self.child.0.kill();
                Err(LspError::RequestTimeout("stdin".into()))
            }
            Err(error) => Err(LspError::Stream(error.to_string())),
        }
    }
    fn receive(&mut self, timeout: Duration) -> Result<Option<Value>, LspError> {
        validate_timeout(timeout)?;
        match self.incoming.recv_timeout(timeout) {
            Ok(message) => message.map(Some),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(error) => Err(LspError::Stream(error.to_string())),
        }
    }
    fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }
    fn finish(&mut self, timeout: Duration) -> Result<(), LspError> {
        validate_timeout(timeout)?;
        let start = Instant::now();
        loop {
            match self.child.0.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => return Err(LspError::Startup(format!("Exit status: {status}"))),
                Err(error) => return Err(LspError::Stream(error.to_string())),
                Ok(None) => {}
            }
            if start.elapsed() >= timeout {
                return Err(LspError::RequestTimeout("exit".into()));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Drop for ProcessTransport {
    fn drop(&mut self) {
        let _ = self.child.0.kill();
        let _ = self.child.0.wait();
        self.outgoing.take();
        // Descriptors inherited from a wrapper can outlive the immediate child. Join only finished threads.
        // Otherwise let the thread close its descriptor at EOF so the process owner never waits indefinitely.
        for worker in [self.reader.take(), self.writer.take()].into_iter().flatten() {
            if worker.is_finished() {
                let _ = worker.join();
            }
        }
    }
}

fn capture(cfg: &LspConfig, java_only: bool) -> Result<String, LspError> {
    validate_timeout(cfg.startup_timeout)?;
    let deadline = Instant::now() + cfg.startup_timeout;
    let mut cmd = if java_only {
        let mut cmd = Command::new(&cfg.java);
        cmd.arg("-version");
        cmd
    } else {
        let mut cmd = command(cfg, &[], deadline)?;
        // Both supported versions use the version command.
        cmd.arg("version");
        cmd
    };
    let (stdout, stderr) = capture_output(&mut cmd, deadline, "version")?;
    let output = format!("{stdout}{stderr}");
    if java_only {
        return parse_java_version(&output).map(str::to_string);
    }
    output
        .lines()
        .find_map(|line| line.trim().strip_prefix("version: ").map(str::to_owned))
        .or_else(|| {
            output
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_owned)
        })
        .ok_or_else(|| LspError::Protocol("Server did not return a version".into()))
}

fn capture_output(
    command: &mut Command,
    deadline: Instant,
    stage: &str,
) -> Result<(String, String), LspError> {
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null());
    let mut child = spawn(command, deadline)?;
    let stdout = child
        .0
        .stdout
        .take()
        .ok_or_else(|| LspError::Startup("Missing stdout".into()))?;
    let stderr = child
        .0
        .stderr
        .take()
        .ok_or_else(|| LspError::Startup("Missing stderr".into()))?;
    let (sender, results) = mpsc::channel();
    for (is_stdout, stream) in [
        (true, Box::new(stdout) as Box<dyn Read + Send>),
        (false, Box::new(stderr)),
    ] {
        let sender = sender.clone();
        thread::spawn(move || {
            let _ = sender.send((is_stdout, read_output(stream)));
        });
    }
    drop(sender);
    let status = loop {
        match child
            .0
            .try_wait()
            .map_err(|error| LspError::Startup(error.to_string()))?
        {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                return Err(LspError::RequestTimeout(stage.into()));
            }
            None => thread::sleep(
                Duration::from_millis(10).min(deadline.saturating_duration_since(Instant::now())),
            ),
        }
    };
    let mut stdout = String::new();
    let mut stderr = String::new();
    for _ in 0..2 {
        let (is_stdout, text) = results
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| LspError::RequestTimeout(format!("{stage}: end of pipe streams")))?;
        if is_stdout {
            stdout = text?;
        } else {
            stderr = text?;
        }
    }
    if !status.success() {
        return Err(LspError::Startup(format!("{status}: {stderr}{stdout}")));
    }
    Ok((stdout, stderr))
}

fn validate_timeout(timeout: Duration) -> Result<(), LspError> {
    Instant::now()
        .checked_add(timeout)
        .map(|_| ())
        .ok_or_else(|| LspError::Protocol("Configured timeout is too large".into()))
}

fn parse_java_version(output: &str) -> Result<&str, LspError> {
    output
        .lines()
        .map(str::trim)
        .find(|line| {
            ["openjdk version ", "java version ", "openjdk ", "java "]
                .iter()
                .any(|prefix| {
                    line.strip_prefix(prefix).is_some_and(|version| {
                        version
                            .trim_start_matches('"')
                            .split(['.', '"', ' ', '-'])
                            .next()
                            .and_then(|major| major.parse::<u32>().ok())
                            .is_some()
                    })
                })
        })
        .ok_or_else(|| LspError::Protocol("Java did not return a version string".into()))
}
fn read_output(mut stream: impl Read) -> Result<String, LspError> {
    let mut text = String::new();
    stream
        .read_to_string(&mut text)
        .map_err(|error| LspError::Stream(error.to_string()))?;
    Ok(text)
}

/// Run the isolated version command with a timeout and return the BSL LS version.
pub fn server_version(cfg: &LspConfig) -> Result<String, LspError> {
    capture(cfg, false)
}
/// Extract the version line from java -version and skip environment messages.
pub fn java_version(cfg: &LspConfig) -> Result<String, LspError> {
    capture(cfg, true)
}

#[cfg(all(test, unix))]
mod tests {
    mod lifecycle;
    mod retry;
    mod support;

    #[cfg(target_os = "linux")]
    use super::*;
    #[cfg(target_os = "linux")]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(target_os = "linux")]
    use support::{TEST_WAIT, fake_java};

    #[cfg(target_os = "linux")]
    #[test]
    fn spawn_waits_until_a_writer_releases_the_executable() {
        let work = tempfile::tempdir().unwrap();
        let script = work.path().join("tool.sh");
        fs::write_text(&script, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let writer = std::fs::OpenOptions::new().write(true).open(&script).unwrap();
        let hold = Duration::from_millis(300);
        let started = Instant::now();
        let (start_hold, wait_hold) = mpsc::channel();
        let release = thread::spawn(move || {
            wait_hold.recv().unwrap();
            thread::sleep(hold);
            drop(writer);
        });
        start_hold.send(()).unwrap();
        let mut child =
            spawn_when_executable_is_free(&mut Command::new(&script), started + TEST_WAIT).unwrap();
        // The kernel refuses to execute a file while it is open for writing. Startup can succeed only after
        // release.
        assert!(started.elapsed() >= hold);
        assert!(child.wait().unwrap().success());
        release.join().unwrap();
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn spawn_reports_a_permanently_busy_executable_after_the_bounded_wait() {
        let work = tempfile::tempdir().unwrap();
        let script = work.path().join("tool.sh");
        fs::write_text(&script, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let writer = std::fs::OpenOptions::new().write(true).open(&script).unwrap();
        // Set a short retry window and a long startup deadline so retries run out first.
        let error = retry_while_busy(
            || Command::new(&script).spawn(),
            Instant::now,
            thread::sleep,
            Instant::now() + TEST_WAIT,
            Duration::from_millis(100),
        )
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::ExecutableFileBusy);
        drop(writer);
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn busy_java_cannot_extend_the_configured_version_timeout() {
        let work = tempfile::tempdir().unwrap();
        let mut cfg = fake_java(work.path(), "#!/bin/sh\nexit 0\n");
        cfg.startup_timeout = Duration::from_secs(1);
        let writer = std::fs::OpenOptions::new().write(true).open(&cfg.java).unwrap();
        // A deadline shorter than the two-second retry window should produce a startup timeout even for a busy
        // file.
        for version in [java_version, server_version] {
            assert!(matches!(
                version(&cfg),
                Err(LspError::RequestTimeout(ref stage)) if stage == "spawn"
            ));
        }
        drop(writer);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn actual_java_encoding_is_probed_once_and_the_child_receives_the_decision() {
        for (encoding, expected_locale, expected_probes, expected_warnings) in [
            ("UTF-8", "ru_RU.UTF-8", 1, Vec::<String>::new()),
            ("repair", "C.UTF-8", 2, vec![]),
            ("ANSI_X3.4-1968", "C.UTF-8", 2, vec![LOCALE_WARNING.to_owned()]),
        ] {
            let work = tempfile::tempdir().unwrap();
            let cfg = fake_java(work.path(), "#!/bin/sh\nexit 0\n");
            let script = format!(
                r#"#!/bin/sh
for argument in "$@"; do
 if [ "$argument" = '-XshowSettings:properties' ]; then
  printf '%s|%s|%s|%s\n' "$LC_ALL" "$HOME" "$USERPROFILE" "$PWD" >> "$HOME/probes"
  encoding='{encoding}'
  if [ "$encoding" = repair ]; then
   encoding=ANSI_X3.4-1968
   if [ "$LC_ALL" = C.UTF-8 ]; then encoding=UTF-8; fi
  fi
  printf '    sun.jnu.encoding = %s\n' "$encoding" >&2
  exit 0
 fi
done
printf '%s\n' "$LC_ALL"
"#
            );
            fs::write_text(&cfg.java, &script).unwrap();
            let cache = OnceLock::new();
            let mut warnings = Vec::new();
            for _ in 0..2 {
                let deadline = Instant::now() + TEST_WAIT;
                let mut child = Command::new(&cfg.java);
                child
                    .env("LC_ALL", "ru_RU.UTF-8")
                    .env("LANG", "ru_RU.UTF-8")
                    .env("HOME", work.path())
                    .env("USERPROFILE", work.path())
                    .current_dir(work.path());
                configure_locale(&mut child, deadline, &cache, |warning| {
                    warnings.push(warning.to_owned())
                });
                assert_eq!(
                    capture_output(&mut child, deadline, "locale").unwrap().0,
                    format!("{expected_locale}\n")
                );
            }
            let probes = fs::read_text(work.path().join("probes")).unwrap();
            let work = work.path().display().to_string();
            let rows: Vec<_> = probes
                .lines()
                .map(|line| line.split('|').collect::<Vec<_>>())
                .collect();
            assert_eq!(rows.len(), expected_probes);
            for (i, row) in rows.iter().enumerate() {
                assert_eq!(
                    &row[..3],
                    &[if i == 0 { "ru_RU.UTF-8" } else { "C.UTF-8" }, &work, &work]
                );
                assert_eq!(
                    std::fs::canonicalize(row[3]).unwrap(),
                    std::fs::canonicalize(&work).unwrap()
                );
            }
            assert_eq!(warnings, expected_warnings);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn failed_encoding_probe_falls_back_to_locale_variables_and_continues() {
        // The next command must still run after failure, invalid output or a hang.
        for failure in [
            "exit 1",
            "printf 'missing property\\n' >&2; exit 0",
            "exec /bin/sleep 30",
        ] {
            for (initial, expected) in [("C", "C.UTF-8"), ("ru_RU.UTF-8", "ru_RU.UTF-8")] {
                let work = tempfile::tempdir().unwrap();
                let cfg = fake_java(work.path(), "#!/bin/sh\nexit 0\n");
                fs::write_text(&cfg.java, &format!("#!/bin/sh\nif [ \"$1\" = '-XshowSettings:properties' ]; then {failure}; fi\nprintf '%s\\n' \"$LC_ALL\"\n")).unwrap();
                let mut command = Command::new(&cfg.java);
                command.env("LC_ALL", initial);
                let deadline = Instant::now() + Duration::from_secs(2);
                configure_locale(&mut command, deadline, &OnceLock::new(), |_| {
                    panic!("A failed probe does not establish that UTF-8 is unavailable")
                });
                assert_eq!(
                    capture_output(&mut command, deadline, "after failure").unwrap().0,
                    format!("{expected}\n")
                );
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn failed_recheck_uses_original_locale_variables_without_warning() {
        let work = tempfile::tempdir().unwrap();
        let cfg = fake_java(work.path(), "#!/bin/sh\nexit 0\n");
        fs::write_text(&cfg.java, "#!/bin/sh\nif [ \"$1\" = '-XshowSettings:properties' ]; then\n if [ \"$LC_ALL\" = C.UTF-8 ]; then exit 1; fi\n printf 'sun.jnu.encoding = ANSI_X3.4-1968\\n' >&2\n exit 0\nfi\nprintf '%s\\n' \"$LC_ALL\"\n").unwrap();
        let mut command = Command::new(&cfg.java);
        command.env("LC_ALL", "ru_RU.UTF-8");
        let deadline = Instant::now() + TEST_WAIT;
        configure_locale(&mut command, deadline, &OnceLock::new(), |_| {
            panic!("A failed second probe does not establish that UTF-8 is unavailable")
        });
        assert_eq!(
            capture_output(&mut command, deadline, "after second probe")
                .unwrap()
                .0,
            "ru_RU.UTF-8\n"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn server_command_actually_passes_the_required_locale_to_java() {
        let work = tempfile::tempdir().unwrap();
        let cfg = fake_java(work.path(), "#!/bin/sh\nexit 0\n");
        fs::write_text(&cfg.java, "#!/bin/sh\nfor argument in \"$@\"; do\n if [ \"$argument\" = '-XshowSettings:properties' ]; then printf 'sun.jnu.encoding = ANSI_X3.4-1968\\n' >&2; exit 0; fi\ndone\nprintf '%s\\n' \"$LC_ALL\"\n").unwrap();
        let deadline = Instant::now() + TEST_WAIT;
        let mut warnings = Vec::new();
        let mut command = command_with_locale_cache(&cfg, &[], deadline, &OnceLock::new(), |warning| {
            warnings.push(warning.to_owned())
        })
        .unwrap();
        let assigned = command
            .get_envs()
            .find(|(name, _)| *name == std::ffi::OsStr::new("LC_ALL"))
            .map(|(_, value)| value);
        assert_eq!(assigned, Some(Some(std::ffi::OsStr::new("C.UTF-8"))));
        assert_eq!(
            capture_output(&mut command, deadline, "server").unwrap().0,
            "C.UTF-8\n"
        );
        assert_eq!(warnings, [LOCALE_WARNING]);
    }
}
