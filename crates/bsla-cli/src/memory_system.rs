//! Build a fresh sysinfo process snapshot on macOS and Windows for each sample.
use super::{Details, Identity, Inventory, Memory, Pid, ProcessData};
use sysinfo::{Process, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind};

fn identity(process: &Process) -> Option<Identity> {
    (!matches!(process.status(), ProcessStatus::Zombie | ProcessStatus::Dead)).then(|| Identity {
        parent: process.parent(),
        started: process.start_time(),
    })
}

pub(super) fn inventory(pids: Option<&[Pid]>) -> Result<Inventory, String> {
    if !sysinfo::IS_SUPPORTED_SYSTEM {
        return Err("platform does not support process sampling".into());
    }
    let mut system = System::new();
    system.refresh_processes_specifics(
        pids.map_or(ProcessesToUpdate::All, ProcessesToUpdate::Some),
        true,
        ProcessRefreshKind::nothing().without_tasks(),
    );
    Ok(system
        .processes()
        .iter()
        .filter_map(|(pid, process)| identity(process).map(|identity| (*pid, identity)))
        .collect())
}

pub(super) fn read(pids: &[Pid], after_identity: &mut impl FnMut(Pid)) -> Details {
    let mut result = Details::new();
    for pid in pids {
        let mut system = System::new();
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[*pid]),
            true,
            ProcessRefreshKind::nothing()
                .without_tasks()
                .with_memory()
                .with_cmd(UpdateKind::Always)
                .with_exe(UpdateKind::Always),
        );
        let data = system
            .process(*pid)
            .and_then(|process| {
                identity(process).map(|identity| {
                    after_identity(*pid);
                    ProcessData {
                        identity,
                        // sysinfo cannot distinguish zero from access denial, so never flag a missing address
                        // space.
                        memory: Memory::Resident(process.memory()),
                        command: process.cmd().to_vec(),
                        executable: process.exe().map(std::path::Path::to_path_buf),
                    }
                })
            })
            .ok_or_else(|| format!("process {pid} exited or is inaccessible"));
        result.insert(*pid, data);
    }
    result
}
