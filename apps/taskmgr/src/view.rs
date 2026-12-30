//! Testable filtering, ordering, and scrolling independent of Win32.
use rwin_platform::monitor::ProcessRow;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort { Name, Pid, Cpu, Memory, Threads }

pub struct View {
    pub sort: Sort,
    pub descending: bool,
    pub query: String,
    pub offset: usize,
    pub indices: Vec<usize>,
}
impl Default for View {
    fn default() -> Self {
        Self { sort: Sort::Memory, descending: true, query: String::new(), offset: 0, indices: Vec::new() }
    }
}
impl View {
    pub fn choose_sort(&mut self, sort: Sort) {
        if self.sort == sort { self.descending = !self.descending; } else {
            self.sort = sort;
            self.descending = matches!(sort, Sort::Cpu | Sort::Memory | Sort::Threads);
        }
        self.offset = 0;
    }
    pub fn rebuild(&mut self, rows: &[ProcessRow], visible: usize) {
        let q = self.query.to_lowercase();
        self.indices.clear();
        self.indices.extend(rows.iter().enumerate().filter(|(_, row)| {
            q.is_empty() || row.name.to_lowercase().contains(&q) || row.pid.to_string().contains(&q)
        }).map(|(i, _)| i));
        self.indices.sort_unstable_by(|&a, &b| {
            let (a, b) = (&rows[a], &rows[b]);
            // Missing metrics remain last in either direction.
            let (order, directional) = match self.sort {
                Sort::Name => (a.name.cmp(&b.name), true),
                Sort::Pid => (a.pid.cmp(&b.pid), true),
                Sort::Threads => (a.threads.cmp(&b.threads), true),
                Sort::Cpu => optional_cmp(a.cpu, b.cpu, f64::total_cmp),
                Sort::Memory => optional_cmp(a.working_set, b.working_set, u64::cmp),
            };
            let order = if directional && self.descending { order.reverse() } else { order };
            order.then_with(|| a.pid.cmp(&b.pid))
        });
        self.clamp(visible);
    }
    pub fn clamp(&mut self, visible: usize) {
        self.offset = self.offset.min(self.indices.len().saturating_sub(visible.max(1)));
    }
    pub fn scroll(&mut self, delta: isize, visible: usize) {
        self.offset = self.offset.saturating_add_signed(delta);
        self.clamp(visible);
    }
}
fn optional_cmp<T>(a: Option<T>, b: Option<T>, cmp: impl Fn(&T, &T) -> std::cmp::Ordering) -> (std::cmp::Ordering, bool) {
    use std::cmp::Ordering;
    match (a, b) {
        (Some(a), Some(b)) => (cmp(&a, &b), true),
        (Some(_), None) => (Ordering::Less, false),
        (None, Some(_)) => (Ordering::Greater, false),
        (None, None) => (Ordering::Equal, false),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn row(pid: u32, cpu: Option<f64>) -> ProcessRow {
        ProcessRow { pid, name: format!("app{pid}"), threads: pid, cpu, working_set: cpu.map(|v| v as u64) }
    }
    #[test]
    fn unavailable_metrics_last_and_filter_clamps_offset() {
        let data = [row(1, None), row(2, Some(5.0)), row(3, Some(10.0))];
        let mut v = View::default();
        v.choose_sort(Sort::Cpu);
        v.rebuild(&data, 1);
        assert_eq!(v.indices, [2, 1, 0]);
        v.choose_sort(Sort::Cpu);
        v.rebuild(&data, 1);
        assert_eq!(v.indices, [1, 2, 0]);
        v.scroll(99, 1);
        assert_eq!(v.offset, 2);
        v.query = "app2".into();
        v.rebuild(&data, 1);
        assert_eq!(v.indices, [1]);
        assert_eq!(v.offset, 0);
    }
    #[test]
    fn sorts_other_columns() {
        let data = [row(9, Some(10.0)), row(2, None)];
        let mut v = View::default();
        for sort in [Sort::Name, Sort::Pid, Sort::Threads, Sort::Memory] {
            v.choose_sort(sort);
            v.rebuild(&data, 2);
            assert_eq!(v.indices.len(), 2);
        }
    }
}
