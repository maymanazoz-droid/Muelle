//! Every process's processor time and private memory, for the system
//! monitor's panel (see `muelle_core::processes::top`). Read only while that
//! panel is open.

use muelle_core::processes::Process;
use windows::Win32::{
    Foundation::{CloseHandle, FILETIME},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::{
            GetActiveProcessorCount, GetProcessTimes, OpenProcess,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
};

/// Logical processors, for turning processor time into a share.
#[must_use]
pub fn cores() -> u32 {
    // SAFETY: A plain query. 0xFFFF counts every processor group.
    unsafe { GetActiveProcessorCount(0xFFFF) }.max(1)
}

/// Every process that can be queried; others (protected ones) are left out.
#[must_use]
pub fn snapshot() -> Vec<Process> {
    let mut processes = Vec::new();
    // SAFETY: The snapshot is closed below; `entry` has its size set.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return processes;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let len = entry
                .szExeFile
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if let Some((cpu_time, memory)) = usage(entry.th32ProcessID) {
                processes.push(Process {
                    pid: entry.th32ProcessID,
                    name,
                    cpu_time,
                    memory,
                });
            }
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    processes
}

fn usage(pid: u32) -> Option<(u64, u64)> {
    // SAFETY: The handle is closed before returning; the out parameters
    // are locals of the right types.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let times = GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user);
        let mut counters = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let memory = GetProcessMemoryInfo(process, (&raw mut counters).cast(), counters.cb);
        let _ = CloseHandle(process);
        times.ok()?;
        let ticks =
            |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
        Some((
            ticks(kernel) + ticks(user),
            memory.map_or(0, |()| counters.PrivateUsage as u64),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_listed_with_its_time_and_memory() {
        let pid = std::process::id();
        let processes = snapshot();
        let this = processes.iter().find(|process| process.pid == pid);
        assert!(this.is_some_and(|process| process.memory > 0));
        assert!(cores() >= 1);
    }
}
