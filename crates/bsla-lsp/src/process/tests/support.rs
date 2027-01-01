//! Shared process test helpers for timeouts, simulated Java and process liveness.
use super::super::*;
use std::os::unix::fs::PermissionsExt;

pub(super) const TEST_WAIT: Duration = Duration::from_secs(30);
pub(super) const TIMEOUT: Duration = Duration::from_millis(250);
/// Allow ample time but less than the simulated processes sleep (at least 30 seconds).
pub(super) const HANG_LIMIT: Duration = Duration::from_secs(20);

/// Wait for a condition and fail with a clear message on timeout. This guards against hangs and
/// centralizes real-time waits.
pub(super) fn wait_for<T>(limit: Duration, what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(value) = probe() {
            return value;
        }
        let expired = started.elapsed() >= limit;
        assert!(!expired, "{what}: condition still false after {limit:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

/// Guard a worker thread against hangs. Return the result or fail with a message.
pub(super) fn finishes_within<T: Send + 'static>(
    limit: Duration,
    what: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (done, finished) = mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(work());
    });
    match finished.recv_timeout(limit) {
        Ok(value) => value,
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("{what}: did not finish within {limit:?}"),
        Err(mpsc::RecvTimeoutError::Disconnected) => panic!("{what}: operation panicked"),
    }
}

pub(super) fn is_alive(pid: &str) -> bool {
    Command::new("/bin/kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

pub(super) fn fake_java(work: &std::path::Path, script: &str) -> LspConfig {
    let java = work.join("java.sh");
    // Ordinary scenarios answer locale probes immediately without simulating diagnostics.
    let script = script.replacen("#!/bin/sh\n", "#!/bin/sh\nfor argument in \"$@\"; do\n if [ \"$argument\" = '-XshowSettings:properties' ]; then\n  printf '    sun.jnu.encoding = UTF-8\\n' >&2\n  exit 0\n fi\ndone\n", 1);
    fs::write_text(&java, &script).unwrap();
    std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o700)).unwrap();
    let jar = work.join("server.jar");
    fs::write_text(&jar, "").unwrap();
    LspConfig {
        java,
        jar,
        jvm_args: vec![],
        startup_timeout: TEST_WAIT,
        request_timeout: TEST_WAIT,
        max_passes: 2,
        pipeline: 32,
        work_dir: work.join("isolated"),
    }
}
