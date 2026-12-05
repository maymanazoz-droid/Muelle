//! GPU use, as Task Manager computes it: the "GPU Engine" counters give each
//! process's use of each engine of each adapter; the uses of one engine add
//! up, and the busiest engine of any adapter (integrated or discrete) is
//! the GPU's use. The query exists only while the GPU is shown.

use windows::{
    Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW,
    },
    core::w,
};

pub(super) struct Gpu {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Gpu {
    pub(super) fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: The query is closed in Drop; the counter belongs to it.
        unsafe {
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(
                query,
                w!(r"\GPU Engine(*)\Utilization Percentage"),
                0,
                &mut counter,
            ) != 0
            {
                let _ = PdhCloseQuery(query);
                return None;
            }
            // Rates need a first collection to compare with.
            let _ = PdhCollectQueryData(query);
        }
        Some(Self { query, counter })
    }

    /// The use since the last call.
    pub(super) fn sample(&self) -> Option<u8> {
        // SAFETY: Our open query.
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let (mut size, mut count) = (0u32, 0u32);
        // SAFETY: Asks for the size first, then fills a buffer of that size.
        unsafe {
            let status = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                None,
            );
            if status != PDH_MORE_DATA || size == 0 {
                return None;
            }
            // u64 words keep the items aligned.
            let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
            let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                Some(items),
            ) != 0
            {
                return None;
            }
            let items = std::slice::from_raw_parts(items, count as usize);
            let readings: Vec<(String, f64)> = items
                .iter()
                .filter(|item| item.FmtValue.CStatus == 0)
                .filter_map(|item| {
                    let name = item.szName.to_string().ok()?;
                    Some((name, item.FmtValue.Anonymous.doubleValue))
                })
                .collect();
            busiest_engine(readings.iter().map(|(name, value)| (name.as_str(), *value)))
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // SAFETY: Closes the query opened in `open`, with its counter.
        unsafe {
            let _ = PdhCloseQuery(self.query);
        }
    }
}

/// `pid_1234_luid_0x0_0xD1C3_phys_0_eng_0_engtype_3D`: the engine is
/// everything after the process.
fn engine(instance: &str) -> &str {
    instance
        .strip_prefix("pid_")
        .and_then(|rest| rest.split_once('_'))
        .map_or(instance, |(_, engine)| engine)
}

pub(super) fn busiest_engine<'a>(readings: impl IntoIterator<Item = (&'a str, f64)>) -> Option<u8> {
    let mut engines: Vec<(&str, f64)> = Vec::new();
    for (instance, value) in readings {
        let key = engine(instance);
        match engines.iter_mut().find(|(engine, _)| *engine == key) {
            Some((_, total)) => *total += value,
            None => engines.push((key, value)),
        }
    }
    engines
        .iter()
        .map(|(_, total)| total.round().clamp(0.0, 100.0) as u8)
        .max()
}

#[cfg(test)]
mod tests {
    use super::busiest_engine;

    #[test]
    fn processes_add_up_per_engine_and_the_busiest_engine_wins() {
        let readings = [
            ("pid_10_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 20.0),
            ("pid_11_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 15.4),
            ("pid_10_luid_0x0_0x1_phys_0_eng_3_engtype_VideoDecode", 50.0),
            ("pid_12_luid_0x0_0x2_phys_0_eng_0_engtype_3D", 5.0),
        ];
        assert_eq!(busiest_engine(readings), Some(50));
        assert_eq!(busiest_engine(readings[..2].iter().copied()), Some(35));
    }

    #[test]
    fn no_engines_means_no_reading_and_totals_cap_at_100() {
        assert_eq!(busiest_engine([]), None);
        let busy = [("pid_1_luid_a_eng_0", 80.0), ("pid_2_luid_a_eng_0", 70.0)];
        assert_eq!(busiest_engine(busy), Some(100));
    }
}
