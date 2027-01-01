#![allow(clippy::unwrap_used, clippy::panic)]
use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::Mutex,
};

static PROCESS_TESTS: Mutex<()> = Mutex::new(());

#[path = "../tests/common/mod.rs"]
mod common;

struct Helper(Child, u32);
impl Helper {
    fn start(mode: &str) -> Self {
        Self::start_with_jar(mode, None)
    }

    fn start_with_jar(mode: &str, jar: Option<&Path>) -> Self {
        let mut command = Command::new(std::env::current_exe().unwrap());
        // Keep libtest from printing the test name before the ready line in single-threaded mode.
        command.args([
            "--exact",
            "memory::tests::process_helper",
            "--nocapture",
            "--quiet",
        ]);
        if let Some(jar) = jar {
            let jar = bsla_core::fs::plain(jar);
            command.args(["--", "-jar"]).arg(&jar).arg("lsp");
            if mode == "java-wrapper" {
                command.env("BSL_LS_JAR", jar);
            }
        }
        let mut child = command
            .env("BSLA_MEMORY_HELPER", mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, ready) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let line = line.unwrap();
                if let Some(pid) = line.strip_prefix("MEMORY_READY ") {
                    let _ = send.send(pid.parse::<u32>().unwrap());
                }
            }
        });
        let mut helper = Self(child, 0);
        helper.1 = ready.recv_timeout(Duration::from_secs(30)).unwrap();
        helper
    }
}
impl Drop for Helper {
    fn drop(&mut self) {
        self.0.stdin.take();
        let _ = self.0.wait();
    }
}

#[test]
fn process_helper() {
    let Ok(mode) = std::env::var("BSLA_MEMORY_HELPER") else {
        return;
    };
    let grandchild = (mode == "grandchild").then(|| Helper::start("leaf"));
    let mut java = if mode == "java-wrapper" {
        let Some(jar) = std::env::var_os("BSL_LS_JAR") else {
            eprintln!("Skipped: BSL_LS_JAR is not set");
            return;
        };
        Some(
            Command::new(std::env::var_os("BSLA_TEST_JAVA").unwrap_or_else(|| "java".into()))
                .arg("-jar")
                .arg(jar)
                .arg("lsp")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        )
    } else {
        None
    };
    let bytes = if mode == "leaf" || mode == "java-wrapper" {
        64 * 1_048_576
    } else {
        0
    };
    let mut memory = vec![0_u8; bytes];
    let mut state = 0x1234_5678_9abc_def0_u64;
    for chunk in memory.chunks_mut(8) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        chunk.copy_from_slice(&state.to_ne_bytes());
    }
    println!(
        "MEMORY_READY {}",
        java.as_ref().map_or_else(
            || grandchild.as_ref().map_or(std::process::id(), |child| child.1),
            Child::id
        )
    );
    std::io::stdout().flush().unwrap();
    let (stop, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut input = [0];
        let _ = std::io::stdin().read(&mut input);
        let _ = stop.send(());
    });
    // Keep pages resident even under memory pressure from concurrent builds.
    loop {
        for byte in memory.iter_mut().step_by(4096) {
            *byte = byte.wrapping_add(1);
        }
        std::hint::black_box(&memory);
        if receiver.recv_timeout(Duration::from_millis(5)).is_ok() {
            break;
        }
    }
    drop(grandchild);
    if let Some(java) = java.as_mut() {
        java.stdin.take();
        let _ = java.kill();
        java.wait().unwrap();
    }
}

fn source() -> Source {
    Source {
        root: Pid::from_u32(std::process::id()),
        jar: None,
    }
}

#[test]
fn child_resident_memory_is_counted_and_removed_without_lowering_peak() {
    let _lock = PROCESS_TESTS.lock().unwrap();
    // Measure in a separate process because other library tests also spawn processes.
    if std::env::var_os("BSLA_MEMORY_CHILD_CASE").is_none() {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "memory::tests::child_resident_memory_is_counted_and_removed_without_lowering_peak",
                "--nocapture",
            ])
            .env("BSLA_MEMORY_CHILD_CASE", "1")
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let mut source = source();
    let before = source.sample().unwrap();
    let child = Helper::start("leaf");
    let live = source.sample().unwrap();
    let mut peaks = Peaks::default();
    peaks.record(before);
    peaks.record(live);
    assert!(
        live.total >= peaks.analyzer + 60 * 1_048_576,
        "{live:?}, {peaks:?}"
    );
    assert!(live.total < before.total + 1024 * 1_048_576, "{live:?}");
    assert_eq!(live.lsp, 0);
    drop(child);
    let after = source.sample().unwrap();
    assert!(after.total + 60 * 1_048_576 <= live.total, "{live:?}, {after:?}");
    let peak = peaks.total;
    peaks.record(after);
    assert_eq!(peaks.total, peak);
    assert_eq!(peaks.samples, 3);
}

#[test]
fn grandchild_resident_memory_is_counted() {
    let _lock = PROCESS_TESTS.lock().unwrap();
    let mut source = source();
    let child = Helper::start("grandchild");
    let live = source.sample().unwrap();
    assert_ne!(child.0.id(), child.1);
    assert!(live.total >= live.analyzer + 60 * 1_048_576, "{live:?}");
    assert!(live.total < live.analyzer + 1024 * 1_048_576, "{live:?}");
    assert_eq!(live.lsp, 0);
}

#[test]
fn sibling_process_is_not_part_of_the_selected_tree() {
    let _lock = PROCESS_TESTS.lock().unwrap();
    let selected = Helper::start("leaf");
    let sibling = Helper::start("leaf");
    let mut source = Source {
        root: Pid::from_u32(selected.0.id()),
        jar: None,
    };
    let reading = source.sample().unwrap();
    assert!(reading.analyzer >= 60 * 1_048_576, "{reading:?}");
    assert_eq!(reading.total, reading.analyzer);
    assert_eq!(reading.lsp, 0);
    drop(sibling);
}

#[test]
fn process_exiting_between_enumeration_and_read_is_ignored() {
    let _lock = PROCESS_TESTS.lock().unwrap();
    let source = source();
    let mut child = Some(Helper::start("leaf"));
    let child_pid = Pid::from_u32(child.as_ref().unwrap().0.id());
    let reading = source
        .sample_with(&mut |pid| {
            if pid == child_pid {
                drop(child.take());
            }
        })
        .unwrap();
    assert!(child.is_none(), "child should exit after its ID is read");
    assert!(
        !processes::inventory(Some(&[child_pid]))
            .unwrap()
            .contains_key(&child_pid)
    );
    assert!(reading.total < reading.analyzer + 60 * 1_048_576, "{reading:?}");
    assert_eq!(reading.lsp, 0);
}

#[test]
fn lsp_requires_exact_jar_and_lsp_mode() {
    let jar = Path::new("server/bsl-ls.jar");
    let cmd = |args: &[&str]| args.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
    assert!(is_lsp(
        &cmd(&["java", "-jar", "server/bsl-ls.jar", "lsp"]),
        Some(Path::new("jdk/bin/java")),
        Some(jar)
    ));
    for args in [
        vec!["java", "-jar", "other.jar", "lsp"],
        vec!["java", "-jar", "server/bsl-ls.jar", "version"],
        vec!["java", "-cp", "server/bsl-ls.jar", "lsp"],
        vec!["java"],
    ] {
        assert!(
            !is_lsp(&cmd(&args), Some(Path::new("jdk/bin/java")), Some(jar)),
            "{args:?}"
        );
    }
    let command = cmd(&["java", "-jar", "server/bsl-ls.jar", "lsp"]);
    assert!(!is_lsp(&command, Some(Path::new("jdk/bin/java")), None));
    for executable in [
        None,
        Some(Path::new("/bin/sh")),
        Some(Path::new("cmd.exe")),
        Some(Path::new("java-wrapper")),
    ] {
        assert!(!is_lsp(&command, executable, Some(jar)));
    }
}

#[test]
fn matching_arguments_without_a_jvm_are_not_lsp() {
    let _lock = PROCESS_TESTS.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let jar = dir.path().join("server.jar");
    let mut source = source();
    // Real helpers use the same argument layout.
    source.jar = Some(jar.clone());
    let first = Helper::start_with_jar("leaf", Some(&jar));
    let second = Helper::start_with_jar("leaf", Some(&jar));
    let ordinary = Helper::start("leaf");
    let both = source.sample().unwrap();
    assert_eq!(both.lsp, 0, "{both:?}");
    assert!(both.total >= both.analyzer + 180 * 1_048_576, "{both:?}");
    drop(first);
    let one = source.sample().unwrap();
    assert_eq!(one.lsp, 0, "{one:?}");
    drop(second);
    assert_eq!(source.sample().unwrap().lsp, 0);
    drop(ordinary);
}

#[cfg(windows)]
#[test]
fn windows_lsp_jar_matches_the_launchers_plain_drive_and_unc_paths() {
    for (canonical, argument) in [
        (r"\\?\C:\Сервер BSL\server.jar", r"C:\Сервер BSL\server.jar"),
        (r"\\?\UNC\server\share\server.jar", r"\\server\share\server.jar"),
    ] {
        let command = ["java", "-jar", argument, "lsp"].map(std::ffi::OsString::from);
        assert!(is_lsp(
            &command,
            Some(Path::new(r"C:\jdk\bin\java.exe")),
            Some(Path::new(canonical))
        ));
    }
}

#[test]
fn poll_is_periodic_and_always_takes_a_final_sample() {
    let (stop, receiver) = mpsc::channel();
    let (sampled, samples) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let worker = thread::spawn(move || {
        let mut count = 0;
        poll(&receiver, &mut || {
            count += 1;
            sampled.send(Instant::now()).unwrap();
            if count == 2 {
                resume.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            Ok(Sample {
                analyzer: 1,
                total: 1,
                ..Default::default()
            })
        })
    });
    let first = samples.recv_timeout(Duration::from_secs(5)).unwrap();
    let second = samples.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(second.duration_since(first) >= Duration::from_millis(200));
    assert!(second.duration_since(first) < Duration::from_millis(750));
    stop.send(()).unwrap();
    release.send(()).unwrap();
    let peaks = worker.join().unwrap().unwrap();
    assert_eq!(peaks.samples, 3);
    assert_eq!(peaks.total, 1);
    assert_eq!(peaks.analyzer, 1);
    assert_eq!(peaks.lsp, 0);
}

#[test]
fn deadlines_keep_the_original_250_ms_grid_after_late_wakeups() {
    for (elapsed_ms, wait_ms) in [
        (0, 250),
        (260, 240),
        (517, 233),
        (780, 220),
        (1000, 250),
        (1749, 1),
    ] {
        assert_eq!(
            until_next_sample(Duration::from_millis(elapsed_ms)),
            Duration::from_millis(wait_ms)
        );
    }
}

fn identified(parent: u32, started: u64) -> Identity {
    Identity {
        parent: Some(Pid::from_u32(parent)),
        started,
    }
}

#[test]
fn older_children_and_reused_or_reparented_pids_are_not_counted() {
    let source = Source {
        root: Pid::from_u32(400),
        jar: None,
    };
    let before = Inventory::from([
        (source.root, identified(1, 100)),
        (Pid::from_u32(401), identified(400, 99)),
        (Pid::from_u32(402), identified(401, 101)),
        (Pid::from_u32(403), identified(400, 101)),
        (Pid::from_u32(404), identified(400, 102)),
        (Pid::from_u32(405), identified(400, 103)),
        (Pid::from_u32(406), identified(405, 104)),
    ]);
    assert_eq!(
        tree(source.root, &before).unwrap(),
        [400, 403, 404, 405, 406].map(Pid::from_u32).into()
    );
    let mut after = before.clone();
    after.insert(Pid::from_u32(403), identified(400, 105));
    after.insert(Pid::from_u32(404), identified(1, 102));
    after.insert(Pid::from_u32(405), identified(400, 106));
    let details = before
        .iter()
        .map(|(pid, identity)| {
            (
                *pid,
                Ok(ProcessData {
                    identity: *identity,
                    memory: Memory::Resident(1024),
                    command: vec!["worker".into()],
                    ..Default::default()
                }),
            )
        })
        .collect();
    let reading = source.read_tree(&before, details, &after).unwrap();
    assert_eq!((reading.analyzer, reading.total, reading.lsp), (1024, 1024, 0));
}

#[test]
fn failed_read_is_ignored_only_after_the_same_process_has_gone() {
    let source = Source {
        root: Pid::from_u32(400),
        jar: None,
    };
    let child = Pid::from_u32(1234);
    let before = Inventory::from([
        (source.root, identified(1, 100)),
        (
            child,
            Identity {
                parent: Some(source.root),
                started: 101,
            },
        ),
    ]);
    let details = || {
        Details::from([
            (
                source.root,
                Ok(ProcessData {
                    identity: before[&source.root],
                    memory: Memory::Resident(1024),
                    ..Default::default()
                }),
            ),
            (child, Err("access denied to a live process".into())),
        ])
    };
    assert_eq!(
        source.read_tree(&before, details(), &before).unwrap_err(),
        "access denied to a live process"
    );
    let mut after = before.clone();
    after.remove(&child);
    let mut peaks = Peaks {
        total: 64 * 1_048_576,
        ..Default::default()
    };
    peaks.record(source.read_tree(&before, details(), &after).unwrap());
    assert_eq!((peaks.total, peaks.samples), (64 * 1_048_576, 1));
}

#[test]
fn zero_rss_or_empty_command_is_an_error_only_for_a_confirmed_live_child() {
    let source = Source {
        root: Pid::from_u32(400),
        jar: None,
    };
    let child = Pid::from_u32(401);
    let before = Inventory::from([(source.root, identified(1, 100)), (child, identified(400, 101))]);
    let after = Inventory::from([(source.root, before[&source.root])]);
    // Zero memory without the Linux no-address-space flag invalidates the sample, as does an empty
    // command line with nonzero memory. On macOS and Windows zero can also mean access denied.
    for (memory, command, error) in [
        (
            Memory::Resident(0),
            vec!["git".into()],
            "cannot read resident memory for process 401",
        ),
        (
            Memory::Resident(1024),
            Vec::new(),
            "cannot read the command line for process 401",
        ),
    ] {
        let details = || {
            Details::from([
                (
                    source.root,
                    Ok(ProcessData {
                        identity: before[&source.root],
                        memory: Memory::Resident(1024),
                        ..Default::default()
                    }),
                ),
                (
                    child,
                    Ok(ProcessData {
                        identity: before[&child],
                        memory,
                        command: command.clone(),
                        ..Default::default()
                    }),
                ),
            ])
        };
        assert_eq!(source.read_tree(&before, details(), &before).unwrap_err(), error);
        let reading = source.read_tree(&before, details(), &after).unwrap();
        assert_eq!((reading.analyzer, reading.total, reading.lsp), (1024, 1024, 0));
    }
    // A confirmed live child without an address space contributes zero bytes whether its command is git
    // or empty.
    for command in [vec!["git".into()], Vec::new()] {
        let details = Details::from([
            (
                source.root,
                Ok(ProcessData {
                    identity: before[&source.root],
                    memory: Memory::Resident(1024),
                    ..Default::default()
                }),
            ),
            (
                child,
                Ok(ProcessData {
                    identity: before[&child],
                    memory: Memory::NoAddressSpace,
                    command,
                    ..Default::default()
                }),
            ),
        ]);
        let reading = source.read_tree(&before, details, &before).unwrap();
        assert_eq!((reading.analyzer, reading.total, reading.lsp), (1024, 1024, 0));
    }
}

/// The tree includes the root, BSL LS, an exiting process with no memory and a process whose memory read
/// fails.
fn exiting_process_tree() -> (Source, Inventory, [Pid; 3]) {
    let source = Source {
        root: Pid::from_u32(400),
        jar: Some(PathBuf::from("server/bsl-ls.jar")),
    };
    let pids = [401, 402, 403].map(Pid::from_u32);
    let inventory = Inventory::from([
        (source.root, identified(1, 100)),
        (pids[0], identified(400, 101)),
        (pids[1], identified(400, 102)),
        (pids[2], identified(400, 103)),
    ]);
    (source, inventory, pids)
}

/// The root, a 5 MiB BSL LS JVM and an exiting process with memory `exiting` and empty cmdline and exe.
fn exiting_process_details(
    source: &Source,
    inventory: &Inventory,
    root_bytes: u64,
    exiting: Memory,
) -> Details {
    let lsp = ["java", "-jar", "server/bsl-ls.jar", "lsp"].map(std::ffi::OsString::from);
    let data = |pid: Pid, memory, command: Vec<_>, executable: Option<&str>| {
        (
            pid,
            Ok(ProcessData {
                identity: inventory[&pid],
                memory,
                command,
                executable: executable.map(PathBuf::from),
            }),
        )
    };
    Details::from([
        data(
            source.root,
            Memory::Resident(root_bytes),
            vec!["bsl-architect".into()],
            None,
        ),
        data(
            Pid::from_u32(401),
            Memory::Resident(5 * 1_048_576),
            lsp.to_vec(),
            Some("jdk/bin/java"),
        ),
        data(Pid::from_u32(402), exiting, Vec::new(), None),
    ])
}

#[test]
fn process_without_resident_memory_counts_as_zero_and_does_not_fail_the_sample() {
    let (source, mut inventory, [_, exiting, failing]) = exiting_process_tree();
    inventory.remove(&failing);
    let details = exiting_process_details(&source, &inventory, 3 * 1_048_576, Memory::NoAddressSpace);
    // A process without an address space contributes zero bytes. Sum the other two.
    let reading = source.read_tree(&inventory, details, &inventory).unwrap();
    assert_eq!(
        (reading.analyzer, reading.lsp, reading.total),
        (3 * 1_048_576, 5 * 1_048_576, 8 * 1_048_576)
    );
    let mut peaks = Peaks::default();
    peaks.record(reading);
    assert_eq!(
        (peaks.analyzer, peaks.lsp, peaks.total, peaks.samples),
        (3 * 1_048_576, 5 * 1_048_576, 8 * 1_048_576, 1)
    );
    // The BSL LS peak should equal the JVM's memory alone.
    assert_eq!(
        serde_json::to_string(
            &Measurement { peaks: Some(peaks) }.with_timings(&BTreeMap::from([("total", 0.5)]))
        )
        .unwrap(),
        "{\"total\":0.5,\"memory.analyzer_peak_mb\":3.0,\"memory.lsp_peak_mb\":5.0,\"memory.total_peak_mb\":8.0,\"memory.samples\":1}"
    );
    // The extra process leaves the measurement unchanged.
    let mut without = inventory.clone();
    without.remove(&exiting);
    let mut details = exiting_process_details(&source, &inventory, 3 * 1_048_576, Memory::NoAddressSpace);
    details.remove(&exiting);
    let same = source.read_tree(&without, details, &without).unwrap();
    assert_eq!(
        (same.analyzer, same.lsp, same.total),
        (3 * 1_048_576, 5 * 1_048_576, 8 * 1_048_576)
    );
}

#[test]
fn real_read_failure_of_a_live_process_still_fails_next_to_a_process_without_memory() {
    let (source, inventory, [_, _, failing]) = exiting_process_tree();
    let details = || {
        let mut details = exiting_process_details(&source, &inventory, 3 * 1_048_576, Memory::NoAddressSpace);
        details.insert(failing, Err("access denied to a live process".into()));
        details
    };
    // The process is still listed, so the read failure invalidates the sample.
    assert_eq!(
        source.read_tree(&inventory, details(), &inventory).unwrap_err(),
        "access denied to a live process"
    );
    // The process disappeared. Ignore its read failure and count the others.
    let mut after = inventory.clone();
    after.remove(&failing);
    let reading = source.read_tree(&inventory, details(), &after).unwrap();
    assert_eq!(
        (reading.analyzer, reading.lsp, reading.total),
        (3 * 1_048_576, 5 * 1_048_576, 8 * 1_048_576)
    );
}

#[test]
fn child_with_zero_memory_but_no_marker_fails_the_sample() {
    let (source, mut inventory, [_, _, failing]) = exiting_process_tree();
    inventory.remove(&failing);
    // On macOS and Windows an unflagged zero can mean exit or access denied. For a confirmed live child,
    // report the failure reason and omit all memory figures.
    let details = exiting_process_details(&source, &inventory, 3 * 1_048_576, Memory::Resident(0));
    assert_eq!(
        source.read_tree(&inventory, details, &inventory).unwrap_err(),
        "cannot read resident memory for process 402"
    );
    // The process disappeared from the latest list. Count the others.
    let mut after = inventory.clone();
    after.remove(&Pid::from_u32(402));
    let details = exiting_process_details(&source, &inventory, 3 * 1_048_576, Memory::Resident(0));
    let reading = source.read_tree(&inventory, details, &after).unwrap();
    assert_eq!(
        (reading.analyzer, reading.lsp, reading.total),
        (3 * 1_048_576, 5 * 1_048_576, 8 * 1_048_576)
    );
}

#[test]
fn own_process_without_resident_memory_is_still_a_failed_measurement() {
    let (source, mut inventory, [_, _, failing]) = exiting_process_tree();
    inventory.remove(&failing);
    let details = exiting_process_details(&source, &inventory, 0, Memory::NoAddressSpace);
    assert_eq!(
        source.read_tree(&inventory, details, &inventory).unwrap_err(),
        "cannot read resident memory for the current process"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn low_descriptor_limit_is_unchanged_and_leaves_room_for_pipeline_files() {
    if std::env::var_os("BSLA_MEMORY_LOW_LIMIT").is_none() {
        let output = Command::new("/bin/sh")
            .args(["-c", "ulimit -S -n 64; exec \"$@\"", "memory-limit"])
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "memory::tests::low_descriptor_limit_is_unchanged_and_leaves_room_for_pipeline_files",
                "--nocapture",
            ])
            .env("BSLA_MEMORY_LOW_LIMIT", "1")
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let source = source();
    let before = bsla_core::fs::read_text("/proc/self/limits").unwrap();
    let mut files = Vec::new();
    let reading = source
        .sample_with(&mut |pid| {
            if pid == source.root {
                for _ in 0..40 {
                    files.push(std::fs::File::open(bsla_core::fs::extended("/dev/null")).unwrap());
                }
            }
        })
        .unwrap();
    assert_eq!(files.len(), 40);
    assert!(reading.analyzer > 0);
    assert_eq!(bsla_core::fs::read_text("/proc/self/limits").unwrap(), before);
}

#[test]
#[ignore = "requires BSL_LS_JAR"]
fn live_lsp_wrappers_count_only_jvms() {
    let Some(jar) = std::env::var_os("BSL_LS_JAR") else {
        eprintln!("Skipped: BSL_LS_JAR is not set");
        return;
    };
    let _lock = PROCESS_TESTS.lock().unwrap();
    let jar = std::fs::canonicalize(bsla_core::fs::extended(jar)).unwrap();
    let mut source = source();
    source.jar = Some(jar.clone());
    let first = Helper::start_with_jar("java-wrapper", Some(&jar));
    let second = Helper::start_with_jar("java-wrapper", Some(&jar));
    let both = source.sample().unwrap();
    assert!(both.lsp > 0, "{both:?}");
    assert!(
        both.total >= both.analyzer + both.lsp + 120 * 1_048_576,
        "{both:?}"
    );
    drop(first);
    let one = source.sample().unwrap();
    assert!(one.lsp > 0, "{one:?}");
    assert!(one.total >= one.analyzer + one.lsp + 60 * 1_048_576, "{one:?}");
    drop(second);
    assert_eq!(source.sample().unwrap().lsp, 0);
}

#[test]
fn unavailable_process_and_panicked_worker_omit_only_memory_keys() {
    let timings = BTreeMap::from([("total", 0.125)]);
    let mut missing = Source {
        root: Pid::from_u32(u32::MAX),
        jar: None,
    };
    assert_eq!(missing.sample().unwrap_err(), "cannot access the current process");
    let failed = Monitor::spawn(move || missing.sample()).finish();
    assert_eq!(
        serde_json::to_string(&failed.with_timings(&timings)).unwrap(),
        "{\"total\":0.125}"
    );
    let panicked = Monitor::spawn(|| panic!("simulate thread failure")).finish();
    assert_eq!(
        serde_json::to_string(&panicked.with_timings(&timings)).unwrap(),
        "{\"total\":0.125}"
    );
}

#[test]
fn independent_peaks_have_one_decimal_and_integer_samples() {
    let mut peaks = Peaks::default();
    peaks.record(Sample {
        analyzer: 1_048_576,
        lsp: 2_097_152,
        total: 4_194_304,
    });
    peaks.record(Sample {
        analyzer: 3_145_728,
        lsp: 0,
        total: 3_145_728,
    });
    peaks.record(Sample {
        analyzer: 1_179_648,
        lsp: 0,
        total: 1_179_648,
    });
    let measurement = Measurement { peaks: Some(peaks) };
    assert_eq!(
        serde_json::to_string(&measurement.with_timings(&BTreeMap::from([("total", 0.5)]))).unwrap(),
        "{\"total\":0.5,\"memory.analyzer_peak_mb\":3.0,\"memory.lsp_peak_mb\":2.0,\"memory.total_peak_mb\":4.0,\"memory.samples\":3}"
    );
    assert_eq!(serde_json::to_string(&PeakForTest(1_179_648)).unwrap(), "1.1");
}
#[derive(Serialize)]
struct PeakForTest(#[serde(serialize_with = "megabytes")] u64);

#[test]
#[ignore = "requires BSL_LS_JAR"]
fn live_failure_preserves_exit_files_and_query_stdout() {
    let Some(jar) = std::env::var_os("BSL_LS_JAR") else {
        eprintln!("Skipped: BSL_LS_JAR is not set");
        return;
    };
    if std::env::var_os("BSLA_MEMORY_ENTRY_CHILD").is_some() {
        let args: Vec<_> = std::env::args_os()
            .skip_while(|arg| arg != "--")
            .skip(1)
            .collect();
        std::process::exit(crate::entry(args).into());
    }
    let _lock = PROCESS_TESTS.lock().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/diff-conditional-methods");
    fn copy(source: &Path, target: &common::Repo, prefix: &Path) {
        for entry in std::fs::read_dir(bsla_core::fs::extended(source)).unwrap() {
            let entry = entry.unwrap();
            let relative = prefix.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), target, &relative);
            } else {
                target.write(
                    &relative.to_string_lossy(),
                    &bsla_core::fs::read_text(entry.path()).unwrap(),
                );
            }
        }
    }
    for mode in ["analyze", "diff", "query"] {
        let repo = common::Repo::new();
        copy(&fixture.join("base"), &repo, Path::new(""));
        let base = repo.commit();
        copy(&fixture.join("head"), &repo, Path::new(""));
        repo.commit();
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let run = |out: &Path, fail: bool| {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command.args([
                "--exact",
                "memory::tests::live_failure_preserves_exit_files_and_query_stdout",
                "--ignored",
                "--nocapture",
                "--",
                "bsl-architect",
                mode,
            ]);
            if mode == "diff" {
                command.arg("--base").arg(&base);
            }
            if mode == "query" {
                command.arg("*");
            }
            command
                .arg("--repo")
                .arg(repo.dir.path())
                .arg("--out")
                .arg(out)
                .arg("--cache-dir")
                .arg(&cache)
                .arg("--bsl-ls-jar")
                .arg(&jar)
                .env("BSLA_MEMORY_ENTRY_CHILD", "1");
            if let Some(java) = std::env::var_os("BSLA_TEST_JAVA") {
                command.arg("--java").arg(java);
            }
            if fail {
                command.env("BSLA_MEMORY_TEST_UNAVAILABLE", "1");
            }
            command.output().unwrap()
        };
        let first = run(&dir.path().join("good"), false);
        let failed = run(&dir.path().join("failed"), true);
        assert_eq!(
            first.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&first.stderr)
        );
        assert_eq!(first.status.code(), failed.status.code());
        // libtest prints its own slow startup notice to stdout.
        let cli_stdout = |bytes: &[u8]| {
            String::from_utf8(bytes.to_vec()).unwrap().replace(
                "test memory::tests::live_failure_preserves_exit_files_and_query_stdout has been running for over 60 seconds\n",
                "",
            )
        };
        assert_eq!(cli_stdout(&first.stdout), cli_stdout(&failed.stdout));
        for file in ["architecture.json", "architecture.html"]
            .into_iter()
            .chain((mode != "query").then_some("mr-comment.md"))
        {
            assert_eq!(
                std::fs::read(bsla_core::fs::extended(dir.path().join("good").join(file))).unwrap(),
                std::fs::read(bsla_core::fs::extended(dir.path().join("failed").join(file))).unwrap(),
                "{mode}: {file}"
            );
        }
        let read = |name: &str| -> serde_json::Value {
            serde_json::from_str(
                &bsla_core::fs::read_text(dir.path().join(name).join("timings.json")).unwrap(),
            )
            .unwrap()
        };
        let good = read("good");
        let bad = read("failed");
        // A successful run reports any failure to measure peak memory on stderr.
        for key in [
            "memory.analyzer_peak_mb",
            "memory.lsp_peak_mb",
            "memory.total_peak_mb",
            "memory.samples",
        ] {
            assert!(
                good.get(key).is_some(),
                "{mode}: successful run missing key {key}. Run stderr:\n{}",
                String::from_utf8_lossy(&first.stderr)
            );
        }
        assert!(good["memory.lsp_peak_mb"].as_f64().unwrap() > 0.0);
        assert!(good["memory.samples"].as_u64().unwrap() > 0);
        for key in [
            "memory.analyzer_peak_mb",
            "memory.lsp_peak_mb",
            "memory.total_peak_mb",
        ] {
            assert!(good["memory.total_peak_mb"].as_f64().unwrap() >= good[key].as_f64().unwrap());
            assert!(bad.get(key).is_none());
        }
        assert!(bad.get("memory.samples").is_none());
        let expected_line = format!(
            "Peak memory: {} MB total (analyzer {}, BSL LS {})",
            bsla_core::boundaries::decimal(good["memory.total_peak_mb"].as_f64().unwrap(), 1),
            bsla_core::boundaries::decimal(good["memory.analyzer_peak_mb"].as_f64().unwrap(), 1),
            bsla_core::boundaries::decimal(good["memory.lsp_peak_mb"].as_f64().unwrap(), 1)
        );
        assert_eq!(
            String::from_utf8_lossy(&first.stderr)
                .lines()
                .filter(|line| line.starts_with("Peak memory")
                    || line.starts_with("Could not measure peak memory"))
                .collect::<Vec<_>>(),
            vec![expected_line]
        );
        let stderr = String::from_utf8(failed.stderr).unwrap();
        assert_eq!(
            stderr
                .lines()
                .filter(|line| line.starts_with("Peak memory")
                    || line.starts_with("Could not measure peak memory"))
                .collect::<Vec<_>>(),
            vec!["Could not measure peak memory: cannot access the current process"]
        );
        let warm = run(&dir.path().join("warm"), false);
        assert_eq!(warm.status.code(), first.status.code());
        assert_eq!(read("warm")["memory.lsp_peak_mb"], 0.0);
    }
}

#[test]
fn peak_text_uses_decimal_points_without_changing_json_numbers() {
    let peaks = Peaks {
        total: 2_228_224,
        analyzer: 1_048_576,
        lsp: 0,
        samples: 1,
    };
    assert_eq!(
        peak_text(&peaks),
        "Peak memory: 2.1 MB total (analyzer 1.0, BSL LS 0.0)"
    );
    assert_eq!(serde_json::to_value(peaks).unwrap()["memory.total_peak_mb"], 2.1);
}
