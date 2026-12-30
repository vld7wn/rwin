//! Constant-space, read-only measurement of the monitor itself.
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub struct Counters {
    pub cpu_ticks: u64, // 100 ns units
    pub working_set: u64,
    pub private_bytes: u64,
    pub logical_processors: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub elapsed: Duration,
    pub samples: u32,
    pub average_cpu: f64,
    pub average_working_set: f64,
    pub max_working_set: u64,
    pub average_private_bytes: f64,
    pub max_private_bytes: u64,
}

pub struct Benchmark {
    first: Counters,
    last: Counters,
    elapsed: Duration,
    samples: u32,
    working_sum: u128,
    private_sum: u128,
    working_max: u64,
    private_max: u64,
}

impl Benchmark {
    pub fn new(first: Counters) -> Option<Self> {
        (first.logical_processors > 0 && first.working_set > 0).then_some(Self {
            first, last: first, elapsed: Duration::ZERO, samples: 1,
            working_sum: u128::from(first.working_set), private_sum: u128::from(first.private_bytes),
            working_max: first.working_set, private_max: first.private_bytes,
        })
    }

    /// Reject changes in processor count and non-monotonic counters/time.
    pub fn observe(&mut self, elapsed: Duration, next: Counters) -> Option<Report> {
        if elapsed <= self.elapsed || next.cpu_ticks < self.last.cpu_ticks
            || next.logical_processors != self.first.logical_processors || next.working_set == 0 {
            return None;
        }
        let count = self.samples.checked_add(1)?;
        self.samples = count;
        self.last = next;
        self.elapsed = elapsed;
        self.working_sum += u128::from(next.working_set);
        self.private_sum += u128::from(next.private_bytes);
        self.working_max = self.working_max.max(next.working_set);
        self.private_max = self.private_max.max(next.private_bytes);
        Some(Report {
            elapsed, samples: count,
            average_cpu: (next.cpu_ticks - self.first.cpu_ticks) as f64 / 10_000_000.0
                / elapsed.as_secs_f64() / f64::from(next.logical_processors) * 100.0,
            average_working_set: self.working_sum as f64 / f64::from(count),
            max_working_set: self.working_max,
            average_private_bytes: self.private_sum as f64 / f64::from(count),
            max_private_bytes: self.private_max,
        })
    }
}

/// Actual Win32 process counters, not a process-list estimate.
#[cfg(windows)]
pub fn self_counters() -> Result<Counters, String> {
    super::windows::self_counters()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn counters(cpu_ticks: u64, working_set: u64, private_bytes: u64) -> Counters {
        Counters { cpu_ticks, working_set, private_bytes, logical_processors: 4 }
    }
    #[test]
    fn averages_and_maxima_use_all_samples_and_cpu_uses_wall_time() {
        let mut b = Benchmark::new(counters(10_000_000, 10, 4)).unwrap();
        b.observe(Duration::from_secs(30), counters(22_000_000, 20, 6)).unwrap();
        let r = b.observe(Duration::from_secs(60), counters(34_000_000, 15, 5)).unwrap();
        assert_eq!(r.samples, 3);
        assert_eq!(r.average_cpu, 1.0);
        assert_eq!(r.average_working_set, 15.0);
        assert_eq!(r.max_working_set, 20);
        assert_eq!(r.average_private_bytes, 5.0);
        assert_eq!(r.max_private_bytes, 6);
    }
    #[test]
    fn rejects_invalid_samples_without_mutating_accumulators() {
        let mut b = Benchmark::new(counters(100, 10, 4)).unwrap();
        assert!(b.observe(Duration::ZERO, counters(200, 30, 20)).is_none());
        assert!(b.observe(Duration::from_secs(1), counters(90, 30, 20)).is_none());
        assert!(b.observe(Duration::from_secs(1), Counters {logical_processors: 2, ..counters(200, 30, 20)}).is_none());
        let r = b.observe(Duration::from_secs(2), counters(300, 20, 6)).unwrap();
        assert_eq!(r.samples, 2);
        assert_eq!(r.average_working_set, 15.0);
        assert!(Benchmark::new(counters(10, 0, 3)).is_none());
    }
}
