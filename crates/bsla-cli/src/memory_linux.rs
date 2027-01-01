//! Use short procfs reads on Linux without caching descriptors or changing RLIMIT_NOFILE.
use super::{Details, Identity, Inventory, Memory, Pid, ProcessData};
use std::os::unix::ffi::OsStringExt;
use std::{ffi::OsString, path::PathBuf};

fn path(pid: Pid, name: &str) -> PathBuf {
    PathBuf::from("/proc").join(pid.to_string()).join(name)
}

fn parse_identity(stat: &str) -> Result<Option<Identity>, String> {
    // comm may contain spaces and parentheses. The state field follows the last closing parenthesis.
    let fields: Vec<_> = stat
        .rsplit_once(')')
        .ok_or("invalid process stat")?
        .1
        .split_whitespace()
        .collect();
    if matches!(fields.first(), Some(&"Z" | &"X" | &"x")) {
        return Ok(None);
    }
    let parent = fields
        .get(1)
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or("missing parent in process stat")?;
    let started = fields
        .get(19)
        .and_then(|value| value.parse().ok())
        .ok_or("missing start time in process stat")?;
    Ok(Some(Identity {
        parent: (parent != 0).then(|| Pid::from_u32(parent)),
        started,
    }))
}

fn identity(pid: Pid) -> Result<Option<Identity>, String> {
    let stat = path(pid, "stat");
    match bsla_core::fs::read_text(&stat) {
        Ok(stat) => parse_identity(&stat),
        Err(error) => {
            // procfs also returns ESRCH for a process instance that has already exited.
            if error.downcast_ref::<std::io::Error>().is_some_and(|error| {
                error.kind() == std::io::ErrorKind::NotFound || error.raw_os_error() == Some(3)
            }) {
                Ok(None)
            } else {
                Err(format!("cannot read details for process {pid}: {error}"))
            }
        }
    }
}

pub(super) fn inventory(pids: Option<&[Pid]>) -> Result<Inventory, String> {
    let all = pids.is_none();
    let selected;
    let pids = match pids {
        Some(pids) => pids,
        None => {
            selected = std::fs::read_dir(bsla_core::fs::extended("/proc"))
                .map_err(|error| format!("cannot list processes: {error}"))?
                .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u32>().ok())
                .map(Pid::from_u32)
                .collect::<Vec<_>>();
            &selected
        }
    };
    let mut result = Inventory::new();
    for pid in pids {
        match identity(*pid) {
            Ok(Some(identity)) => {
                result.insert(*pid, identity);
            }
            Ok(None) => {}
            // Ignore inaccessible processes outside the selected tree.
            Err(_) if all => {}
            Err(error) => return Err(error),
        }
    }
    Ok(result)
}

/// An absent `VmRSS` line indicates a kernel thread or a process that released its address space before reaching
/// state Z. Count zero bytes and pass `NoAddressSpace` explicitly. A malformed line, missing number or kB unit, or
/// overflow is a measurement failure.
fn resident_memory(status: &str) -> Result<Memory, String> {
    let Some(value) = status.lines().find_map(|line| line.strip_prefix("VmRSS:")) else {
        return Ok(Memory::NoAddressSpace);
    };
    value
        .trim()
        .strip_suffix("kB")
        .and_then(|value| value.trim().parse::<u64>().ok())
        .and_then(|value| value.checked_mul(1024))
        .map(Memory::Resident)
        .ok_or_else(|| format!("invalid VmRSS line in process status: {value:?}"))
}

pub(super) fn read(pids: &[Pid], after_identity: &mut impl FnMut(Pid)) -> Details {
    pids.iter()
        .map(|pid| {
            let mut read = || -> Result<ProcessData, String> {
                let identity = identity(*pid)?.ok_or_else(|| format!("process {pid} exited"))?;
                after_identity(*pid);
                let command = std::fs::read(bsla_core::fs::extended(path(*pid, "cmdline")))
                    .map_err(|error| format!("cannot read the command line for process {pid}: {error}"))?
                    .split(|byte| *byte == 0)
                    .filter(|part| !part.is_empty())
                    .map(|part| OsString::from_vec(part.to_vec()))
                    .collect();
                let executable = std::fs::read_link(bsla_core::fs::extended(path(*pid, "exe"))).ok();
                // Read memory last. An exiting process releases its address space once, so an empty command line
                // should coincide with a missing `VmRSS`. During `execve`, a new address space can precede
                // argument setup. Empty cmdline with nonzero memory then fails the sample as an unreadable command
                // line.
                let status = bsla_core::fs::read_text(path(*pid, "status"))
                    .map_err(|error| format!("cannot read memory for process {pid}: {error}"))?;
                let memory = resident_memory(&status).map_err(|error| format!("process {pid}: {error}"))?;
                Ok(ProcessData {
                    identity,
                    memory,
                    command,
                    executable,
                })
            };
            (*pid, read())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn stat_uses_raw_creation_ticks_and_handles_parentheses_and_zombies() {
        let stat = format!("400 (a ) ( process) S 20 {} 987654 0", "0 ".repeat(17));
        assert_eq!(
            parse_identity(&stat).unwrap(),
            Some(Identity {
                parent: Some(Pid::from_u32(20)),
                started: 987654,
            })
        );
        assert_eq!(parse_identity(&stat.replace(") S ", ") Z ")).unwrap(), None);
        assert_eq!(
            parse_identity("400 (short) S 20").unwrap_err(),
            "missing start time in process stat"
        );
        assert_eq!(
            resident_memory("Name:\tworker\nVmRSS:\t65536 kB\n").unwrap(),
            Memory::Resident(64 * 1_048_576)
        );
    }

    #[test]
    fn status_without_vmrss_is_zero_bytes_and_a_broken_line_is_an_error() {
        // Missing VmRSS means zero bytes without an address space. Pass that state explicitly.
        assert_eq!(
            resident_memory("Name:\tworker\n").unwrap(),
            Memory::NoAddressSpace
        );
        assert_eq!(
            resident_memory("Name:\tkthreadd\nState:\tS (sleeping)\nPid:\t2\n").unwrap(),
            Memory::NoAddressSpace
        );
        assert_eq!(resident_memory("").unwrap(), Memory::NoAddressSpace);
        // A present line means a live address space even if the byte count is zero.
        assert_eq!(
            resident_memory("Name:\tw\nVmRSS:\t0 kB\n").unwrap(),
            Memory::Resident(0)
        );
        assert_eq!(
            resident_memory("VmRSS:\t1 kB\nVmSwap:\t7 kB\n").unwrap(),
            Memory::Resident(1024)
        );
        // Report a clear error when the line exists but cannot be parsed.
        for status in [
            "Name:\tw\nVmRSS:\n",
            "Name:\tw\nVmRSS:\tkB\n",
            "Name:\tw\nVmRSS:\t65536\n",
            "Name:\tw\nVmRSS:\tmany kB\n",
            "Name:\tw\nVmRSS:\t-5 kB\n",
            // Multiplication by 1024 overflows u64.
            "Name:\tw\nVmRSS:\t18014398509481985 kB\n",
        ] {
            let error = resident_memory(status).unwrap_err();
            assert!(
                error.starts_with("invalid VmRSS line in process status: "),
                "{status:?}: {error}"
            );
        }
    }
}
