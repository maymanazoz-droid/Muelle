//! Which programs use the processor most, from two readings of every
//! process's processor time, grouped by program as Activity Monitor and
//! Task Manager's Apps list show them (a browser's many processes are one).

/// One process at one moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    /// The program's file name, such as `msedge.exe`.
    pub name: String,
    /// Processor time used since it started, in 100 ns units.
    pub cpu_time: u64,
    /// Private memory in bytes.
    pub memory: u64,
}

/// A program's use between two readings.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub name: String,
    /// Share of the whole processor (all cores), 0 to 100.
    pub cpu: f32,
    pub memory: u64,
}

/// The `count` programs that used the most processor time between `then`
/// and `now`, `elapsed` (100 ns units) apart on `cores` logical processors.
/// Processes that started in between count from zero; ties go to memory.
#[must_use]
pub fn top(then: &[Process], now: &[Process], elapsed: u64, cores: u32, count: usize) -> Vec<Use> {
    let capacity = elapsed as f64 * f64::from(cores.max(1));
    let mut programs: Vec<Use> = Vec::new();
    for process in now {
        // Idle and System have no program to show.
        if process.pid <= 4 {
            continue;
        }
        let before = then
            .iter()
            .find(|old| old.pid == process.pid && old.name == process.name)
            .map_or(0, |old| old.cpu_time);
        let used = process.cpu_time.saturating_sub(before) as f64;
        let share = if capacity > 0.0 {
            (used / capacity * 100.0) as f32
        } else {
            0.0
        };
        let name = process
            .name
            .strip_suffix(".exe")
            .or_else(|| process.name.strip_suffix(".EXE"))
            .unwrap_or(&process.name);
        match programs
            .iter_mut()
            .find(|program| program.name.eq_ignore_ascii_case(name))
        {
            Some(program) => {
                program.cpu += share;
                program.memory += process.memory;
            }
            None => programs.push(Use {
                name: name.to_owned(),
                cpu: share,
                memory: process.memory,
            }),
        }
    }
    for program in &mut programs {
        program.cpu = program.cpu.clamp(0.0, 100.0);
    }
    programs.sort_by(|a, b| {
        b.cpu
            .total_cmp(&a.cpu)
            .then_with(|| b.memory.cmp(&a.memory))
            .then_with(|| a.name.cmp(&b.name))
    });
    programs.truncate(count);
    programs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, name: &str, cpu_time: u64, memory: u64) -> Process {
        Process {
            pid,
            name: name.into(),
            cpu_time,
            memory,
        }
    }

    #[test]
    fn programs_are_ranked_by_processor_use_over_the_interval() {
        let then = [
            process(10, "code.exe", 1_000, 0),
            process(11, "msedge.exe", 0, 0),
            process(12, "msedge.exe", 0, 0),
        ];
        let now = [
            process(10, "code.exe", 1_500, 100),
            process(11, "msedge.exe", 400, 50),
            process(12, "msedge.exe", 400, 70),
            process(4, "System", 9_000, 0),
        ];
        let top = top(&then, &now, 1_000, 2, 5);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].name, "msedge");
        assert!((top[0].cpu - 40.0).abs() < 0.01);
        assert_eq!(top[0].memory, 120);
        assert_eq!(top[1].name, "code");
        assert!((top[1].cpu - 25.0).abs() < 0.01);
    }

    #[test]
    fn new_processes_count_from_zero_and_reused_ids_do_not_go_negative() {
        let then = [process(20, "old.exe", 5_000, 0)];
        let now = [
            process(20, "new.exe", 100, 0),
            process(21, "fresh.exe", 300, 0),
        ];
        let top = top(&then, &now, 1_000, 1, 1);
        assert_eq!(top[0].name, "fresh");
        assert!((top[0].cpu - 30.0).abs() < 0.01);
    }

    #[test]
    fn nothing_elapsed_reads_as_idle_and_memory_breaks_ties() {
        let now = [process(30, "a.exe", 10, 5), process(31, "b.exe", 10, 9)];
        let top = top(&now, &now, 0, 4, 5);
        assert_eq!(top[0].name, "b");
        assert!(top.iter().all(|program| program.cpu == 0.0));
    }
}
