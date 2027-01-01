//! Sample resident memory across the process tree without changing the report model.
use serde::{Serialize, Serializer};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use sysinfo::Pid;

#[cfg(any(target_os = "linux", all(test, unix)))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[path = "memory_linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
use linux as processes;
#[cfg(not(target_os = "linux"))]
#[path = "memory_system.rs"]
mod processes;

const INTERVAL: Duration = Duration::from_millis(250);
const MIB: f64 = 1_048_576.0;
type Reading = Result<Sample, String>;

#[derive(Clone, Copy, Debug, Default)]
struct Sample {
    analyzer: u64,
    lsp: u64,
    total: u64,
}

/// Peaks are independent and may occur in different samples.
#[derive(Clone, Copy, Debug, Default, Serialize)]
struct Peaks {
    #[serde(rename = "memory.analyzer_peak_mb", serialize_with = "megabytes")]
    analyzer: u64,
    #[serde(rename = "memory.lsp_peak_mb", serialize_with = "megabytes")]
    lsp: u64,
    #[serde(rename = "memory.total_peak_mb", serialize_with = "megabytes")]
    total: u64,
    #[serde(rename = "memory.samples")]
    samples: u64,
}

fn megabytes<S: Serializer>(bytes: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f64(rounded_mb(*bytes))
}

fn rounded_mb(bytes: u64) -> f64 {
    (bytes as f64 / MIB * 10.0).round() / 10.0
}

fn peak_text(peaks: &Peaks) -> String {
    use bsla_core::boundaries::decimal;
    format!(
        "Peak memory: {} MB total (analyzer {}, BSL LS {})",
        decimal(rounded_mb(peaks.total), 1),
        decimal(rounded_mb(peaks.analyzer), 1),
        decimal(rounded_mb(peaks.lsp), 1)
    )
}

impl Peaks {
    fn record(&mut self, sample: Sample) {
        self.analyzer = self.analyzer.max(sample.analyzer);
        self.lsp = self.lsp.max(sample.lsp);
        self.total = self.total.max(sample.total);
        self.samples += 1;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Identity {
    parent: Option<Pid>,
    started: u64,
}

/// Represent a missing address space separately so it cannot carry a nonzero byte count. Zero for a live child
/// with no such indication is a measurement failure. Only Linux detects a missing address space via an absent
/// `VmRSS` line. On macOS and Windows, sysinfo returns zero for both process exit and access denial, so always use
/// `Resident`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Memory {
    Resident(u64),
    NoAddressSpace,
}

impl Default for Memory {
    fn default() -> Self {
        Self::Resident(0)
    }
}

impl Memory {
    fn bytes(self) -> u64 {
        match self {
            Self::Resident(bytes) => bytes,
            Self::NoAddressSpace => 0,
        }
    }
}

#[derive(Default)]
struct ProcessData {
    identity: Identity,
    memory: Memory,
    command: Vec<std::ffi::OsString>,
    executable: Option<PathBuf>,
}

type Inventory = BTreeMap<Pid, Identity>;
type Details = BTreeMap<Pid, Result<ProcessData, String>>;

fn tree(root: Pid, inventory: &Inventory) -> Result<BTreeSet<Pid>, String> {
    let Some(identity) = inventory.get(&root) else {
        return Err("cannot access the current process".into());
    };
    if identity.started == 0 {
        return Err("cannot read the start time of the current process".into());
    }
    let mut children: BTreeMap<Pid, Vec<Pid>> = BTreeMap::new();
    for (pid, identity) in inventory {
        if let Some(parent) = identity.parent {
            children.entry(parent).or_default().push(*pid);
        }
    }
    let mut tree = BTreeSet::from([root]);
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        for child in children.get(&parent).into_iter().flatten() {
            let identity = inventory[child];
            if identity.started == 0 {
                return Err(format!("cannot read the start time of process {child}"));
            }
            // Windows retains the parent PID after the parent exits.
            if identity.started >= inventory[&parent].started && tree.insert(*child) {
                pending.push(*child);
            }
        }
    }
    Ok(tree)
}

struct Source {
    root: Pid,
    jar: Option<PathBuf>,
}

impl Source {
    fn sample(&mut self) -> Reading {
        self.sample_with(&mut |_| {})
    }

    fn sample_with(&self, after_identity: &mut impl FnMut(Pid)) -> Reading {
        if !sysinfo::IS_SUPPORTED_SYSTEM {
            return Err("platform does not support process sampling".into());
        }
        let before = processes::inventory(None)?;
        let pids: Vec<_> = tree(self.root, &before)?.into_iter().collect();
        let details = processes::read(&pids, after_identity);
        // Refresh after reading RSS to confirm the process instance and its entire parent chain.
        let after = processes::inventory(Some(&pids))?;
        self.read_tree(&before, details, &after)
    }

    fn read_tree(&self, before: &Inventory, details: Details, after: &Inventory) -> Reading {
        if before.get(&self.root) != after.get(&self.root) {
            return Err("current process changed during sampling".into());
        }
        let confirmed: Inventory = after
            .iter()
            .filter(|(pid, identity)| before.get(pid) == Some(identity))
            .map(|(pid, identity)| (*pid, *identity))
            .collect();
        let confirmed = tree(self.root, &confirmed)?;
        let mut sample = Sample::default();
        for (pid, result) in details {
            // Keep recorded peaks when processes exit, PIDs are reused or parents change.
            if !confirmed.contains(&pid) {
                continue;
            }
            let process = result?;
            if Some(&process.identity) != before.get(&pid) {
                continue;
            }
            let bytes = process.memory.bytes();
            if pid == self.root {
                // Treat zero memory for the current process as a measurement failure below.
                sample.analyzer = bytes;
            } else if process.memory == Memory::NoAddressSpace {
                // On Linux, count a child without an address space as zero bytes. Skip the command line and
                // executable checks because both are empty in this state.
                continue;
            } else if bytes == 0 {
                // Zero for a confirmed live child without this indication means measurement failure. On macOS and
                // Windows it can indicate access denial.
                return Err(format!("cannot read resident memory for process {pid}"));
            } else {
                if process.command.is_empty() {
                    return Err(format!("cannot read the command line for process {pid}"));
                }
                if self.jar.is_some() && process.executable.is_none() {
                    return Err(format!("cannot access the executable for process {pid}"));
                }
                if is_lsp(
                    &process.command,
                    process.executable.as_deref(),
                    self.jar.as_deref(),
                ) {
                    sample.lsp += bytes;
                }
            }
            sample.total += bytes;
        }
        if sample.analyzer == 0 {
            return Err("cannot read resident memory for the current process".into());
        }
        Ok(sample)
    }
}

fn is_lsp(command: &[std::ffi::OsString], executable: Option<&Path>, jar: Option<&Path>) -> bool {
    let Some(jar) = jar else { return false };
    // A wrapper script receives the same arguments. Only the JVM counts toward server memory.
    if !executable
        .and_then(Path::file_name)
        .and_then(OsStr::to_str)
        .is_some_and(|name| {
            ["java", "java.exe", "javaw.exe"]
                .iter()
                .any(|java| name.eq_ignore_ascii_case(java))
        })
    {
        return false;
    }
    // The LSP client passes Java a standard Windows path without the extended prefix.
    #[cfg(windows)]
    let normalized = bsla_core::fs::plain(jar);
    #[cfg(windows)]
    let jar = normalized.as_path();
    command.windows(3).any(|args| {
        args[0] == OsStr::new("-jar") && Path::new(&args[1]) == jar && args[2] == OsStr::new("lsp")
    })
}

/// Sample in the background. Drop releases the thread even on early failure.
pub(crate) struct Monitor {
    stop: Sender<()>,
    worker: Option<JoinHandle<Result<Peaks, String>>>,
    error: Option<String>,
}

impl Monitor {
    pub(crate) fn start(jar: Option<&Path>) -> Self {
        let jar = jar
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os("BSL_LS_JAR").map(PathBuf::from));
        let mut source = Source {
            root: Pid::from_u32(std::process::id()),
            jar: jar.and_then(|path| std::fs::canonicalize(bsla_core::fs::extended(path)).ok()),
        };
        #[cfg(test)]
        if std::env::var_os("BSLA_MEMORY_TEST_UNAVAILABLE").is_some() {
            source.root = Pid::from_u32(u32::MAX);
        }
        Self::spawn(move || source.sample())
    }

    fn spawn(mut sample: impl FnMut() -> Reading + Send + 'static) -> Self {
        let (stop, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("bsla-memory".into())
            .spawn(move || poll(&receiver, &mut sample));
        match worker {
            Ok(worker) => Self {
                stop,
                worker: Some(worker),
                error: None,
            },
            Err(error) => Self {
                stop,
                worker: None,
                error: Some(format!("could not start thread: {error}")),
            },
        }
    }

    fn stop(&mut self) -> Measurement {
        let _ = self.stop.send(());
        let result = match self.worker.take() {
            Some(worker) => worker
                .join()
                .unwrap_or_else(|_| Err("sampling thread panicked".into())),
            None => Err(self
                .error
                .take()
                .unwrap_or_else(|| "sampling thread unavailable".into())),
        };
        match result {
            Ok(peaks) => {
                eprintln!("{}", peak_text(&peaks));
                Measurement { peaks: Some(peaks) }
            }
            Err(reason) => {
                eprintln!(
                    "Could not measure peak memory: {}",
                    reason.replace(['\r', '\n'], " ")
                );
                Measurement { peaks: None }
            }
        }
    }

    pub(crate) fn finish(mut self) -> Measurement {
        self.stop()
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        if self.worker.is_some() || self.error.is_some() {
            self.stop();
        }
    }
}

fn poll(receiver: &Receiver<()>, sample: &mut impl FnMut() -> Reading) -> Result<Peaks, String> {
    let mut peaks = Peaks::default();
    let started = Instant::now();
    loop {
        peaks.record(sample()?);
        match receiver.recv_timeout(until_next_sample(started.elapsed())) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                peaks.record(sample()?);
                return Ok(peaks);
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn until_next_sample(elapsed: Duration) -> Duration {
    // Keep subsequent samples on schedule after missed deadlines.
    INTERVAL - Duration::from_nanos((elapsed.as_nanos() % INTERVAL.as_nanos()) as u64)
}

pub(crate) struct Measurement {
    peaks: Option<Peaks>,
}

impl Measurement {
    pub(crate) fn with_timings<'a, T: Serialize>(&'a self, timings: &'a T) -> impl Serialize + 'a {
        #[derive(Serialize)]
        struct Measured<'a, T> {
            #[serde(flatten)]
            timings: &'a T,
            #[serde(flatten)]
            memory: Option<Peaks>,
        }
        Measured {
            timings,
            memory: self.peaks,
        }
    }
}

#[cfg(test)]
#[path = "memory_tests.rs"]
mod tests;
