//! Disk activity and throughput from the disks' own performance counters
//! (`IOCTL_DISK_PERFORMANCE`), the numbers Task Manager shows. The disks are
//! opened once with no access rights, which needs no elevation, and closed
//! with the sampler.

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Storage::FileSystem::{
            CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
            OPEN_EXISTING,
        },
        System::{
            IO::DeviceIoControl,
            Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE},
        },
    },
    core::HSTRING,
};

/// Physical disks looked for: `\\.\PhysicalDrive0` to this.
const MAX_DISKS: u32 = 16;

/// What one sample of every disk adds up to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DiskTotals {
    pub read: u64,
    pub written: u64,
    /// For each disk, its idle time and the clock, in 100 ns units, in the
    /// order the disks were opened.
    pub busy: [(u64, u64); MAX_DISKS as usize],
    pub disks: usize,
}

pub(super) struct Disks {
    handles: Vec<HANDLE>,
}

impl Disks {
    pub(super) fn open() -> Self {
        let handles = (0..MAX_DISKS)
            .filter_map(|index| {
                let path = HSTRING::from(format!(r"\\.\PhysicalDrive{index}"));
                // SAFETY: Opens a device for queries only; closed in Drop.
                unsafe {
                    CreateFileW(
                        &path,
                        0,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        None,
                        OPEN_EXISTING,
                        FILE_FLAGS_AND_ATTRIBUTES(0),
                        None,
                    )
                }
                .ok()
            })
            .collect();
        Self { handles }
    }

    pub(super) fn totals(&self) -> Option<DiskTotals> {
        let mut totals = DiskTotals::default();
        for handle in &self.handles {
            let mut performance = DISK_PERFORMANCE::default();
            let mut returned = 0;
            // SAFETY: The output buffer is a DISK_PERFORMANCE of the size given.
            let read = unsafe {
                DeviceIoControl(
                    *handle,
                    IOCTL_DISK_PERFORMANCE,
                    None,
                    0,
                    Some((&raw mut performance).cast()),
                    size_of::<DISK_PERFORMANCE>() as u32,
                    Some(&mut returned),
                    None,
                )
            };
            if read.is_err() || totals.disks == MAX_DISKS as usize {
                continue;
            }
            totals.read = totals
                .read
                .saturating_add(performance.BytesRead.max(0) as u64);
            totals.written = totals
                .written
                .saturating_add(performance.BytesWritten.max(0) as u64);
            totals.busy[totals.disks] = (
                performance.IdleTime.max(0) as u64,
                performance.QueryTime.max(0) as u64,
            );
            totals.disks += 1;
        }
        (totals.disks > 0).then_some(totals)
    }
}

impl Drop for Disks {
    fn drop(&mut self) {
        for handle in self.handles.drain(..) {
            // SAFETY: Each handle was opened above and is closed once.
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
    }
}

/// The busiest disk's active share between two samples, as Task Manager's
/// "Active time": 100 less the share of the elapsed time it was idle.
pub(super) fn activity(then: &DiskTotals, now: &DiskTotals) -> Option<u8> {
    if then.disks != now.disks {
        return None;
    }
    then.busy[..then.disks]
        .iter()
        .zip(&now.busy[..now.disks])
        .filter_map(|((idle_then, clock_then), (idle_now, clock_now))| {
            let elapsed = clock_now.checked_sub(*clock_then)?;
            let idle = idle_now.checked_sub(*idle_then)?;
            (elapsed > 0).then(|| {
                let busy = 1.0 - (idle as f64 / elapsed as f64).min(1.0);
                (busy * 100.0).round().clamp(0.0, 100.0) as u8
            })
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(disks: &[(u64, u64)]) -> DiskTotals {
        let mut totals = DiskTotals {
            disks: disks.len(),
            ..DiskTotals::default()
        };
        totals.busy[..disks.len()].copy_from_slice(disks);
        totals
    }

    #[test]
    fn activity_is_the_busiest_disks_non_idle_share() {
        let then = sample(&[(0, 0), (0, 0)]);
        let now = sample(&[(900, 1000), (500, 1000)]);
        assert_eq!(activity(&then, &now), Some(50));
    }

    #[test]
    fn activity_is_unknown_without_time_or_when_disks_change() {
        let then = sample(&[(10, 10)]);
        assert_eq!(activity(&then, &sample(&[(10, 10)])), None);
        assert_eq!(activity(&then, &sample(&[(10, 20), (0, 5)])), None);
        // Idle beyond the clock (counter quirks) reads as fully idle.
        assert_eq!(activity(&sample(&[(0, 0)]), &sample(&[(20, 10)])), Some(0));
    }
}
