//! Testable filtering, ordering, and scrolling independent of Win32.
use rwin_platform::monitor::{ProcessKey, ProcessRow};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort { Name, Pid, Cpu, Memory, Threads, Parent, CpuTime, Private }

#[derive(Clone,Copy,Debug,Eq,PartialEq,Default)]
pub enum Tab { #[default] Processes, Performance, Details }
impl Tab {
    pub const ALL:[Self;3]=[Self::Processes,Self::Performance,Self::Details];
    pub fn next(self)->Self {match self {Self::Processes=>Self::Performance,Self::Performance=>Self::Details,Self::Details=>Self::Processes}}
    pub fn label(self)->&'static str {match self {Self::Processes=>"Процессы",Self::Performance=>"Производительность",Self::Details=>"Подробности"}}
    pub fn bounds(self)->(i32,i32) {match self {Self::Processes=>(16,116),Self::Performance=>(116,280),Self::Details=>(280,407)}}
    pub fn hit(x:i32,y:i32)->Option<Self> {
        (CAPTION_HEIGHT..74).contains(&y).then(||Self::ALL.into_iter().find(|t|{let(l,r)=t.bounds();(l..r).contains(&x)})).flatten()
    }
    pub fn is_list(self)->bool {self!=Self::Performance}
    pub fn accepts_sort(self,s:Sort)->bool {
        match self {Self::Processes=>matches!(s,Sort::Name|Sort::Pid|Sort::Cpu|Sort::Memory|Sort::Threads),
            Self::Details=>matches!(s,Sort::Name|Sort::Pid|Sort::Parent|Sort::Cpu|Sort::CpuTime|Sort::Memory|Sort::Private|Sort::Threads),
            Self::Performance=>false}
    }
}

pub struct View {
    pub sort: Sort,
    pub descending: bool,
    pub query: String,
    pub offset: usize,
    pub indices: Vec<usize>,
    pub selected: Option<ProcessKey>,
}
impl Default for View {
    fn default() -> Self {
        Self { sort: Sort::Memory, descending: true, query: String::new(), offset: 0, indices: Vec::new(), selected: None }
    }
}
impl View {
    pub fn choose_sort(&mut self, sort: Sort) {
        if self.sort == sort { self.descending = !self.descending; } else {
            self.sort = sort;
            self.descending = matches!(sort, Sort::Cpu | Sort::Memory | Sort::Threads | Sort::Private | Sort::CpuTime);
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
                Sort::Parent => (a.parent_pid.cmp(&b.parent_pid),true),
                Sort::CpuTime => optional_cmp(a.cpu_ticks,b.cpu_ticks,u64::cmp),
                Sort::Private => optional_cmp(a.private_bytes,b.private_bytes,u64::cmp),
                Sort::Cpu => optional_cmp(a.cpu, b.cpu, f64::total_cmp),
                Sort::Memory => optional_cmp(a.working_set, b.working_set, u64::cmp),
            };
            let order = if directional && self.descending { order.reverse() } else { order };
            order.then_with(|| a.pid.cmp(&b.pid))
        });
        if let Some(key) = self.selected {
            if !self.indices.iter().any(|&i| rows[i].key == Some(key)) {
                self.selected = None;
            }
        }
        self.clamp(visible);
    }
    pub fn select_line(&mut self, line: usize, rows: &[ProcessRow]) {
        self.selected = self.indices.get(self.offset.saturating_add(line))
            .and_then(|&i| rows.get(i)).and_then(|row| row.key);
    }
    pub fn selected_row<'a>(&self, rows: &'a [ProcessRow]) -> Option<&'a ProcessRow> {
        let key = self.selected?;
        rows.iter().find(|row| row.key == Some(key))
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Caption { Minimize, Maximize, Close }
pub const CAPTION_HEIGHT: i32 = 39;
pub const CAPTION_BUTTON_WIDTH: i32 = 43;
pub fn caption_button(width: i32, x: i32, y: i32) -> Option<Caption> {
    if !(0..CAPTION_HEIGHT).contains(&y) || !(0..width).contains(&x) { return None; }
    match (width - 1 - x) / CAPTION_BUTTON_WIDTH {
        0 => Some(Caption::Close),
        1 => Some(Caption::Maximize),
        2 => Some(Caption::Minimize),
        _ => None,
    }
}

/// Win32 hit codes: client=1, caption=2, sizing edges/corners=10..17.
pub fn frame_hit(width: i32, height: i32, x: i32, y: i32, maximized: bool) -> isize {
    if !maximized {
        let (left,right,top,bottom) = (x < 7, x >= width-7, y < 7, y >= height-7);
        match (left,right,top,bottom) {
            (true,_,true,_) => return 13,
            (_,true,true,_) => return 14,
            (true,_,_,true) => return 16,
            (_,true,_,true) => return 17,
            (true,_,_,_) => return 10,
            (_,true,_,_) => return 11,
            (_,_,true,_) => return 12,
            (_,_,_,true) => return 15,
            _ => {}
        }
    }
    if (0..CAPTION_HEIGHT).contains(&y) && caption_button(width,x,y).is_none() {
        2
    } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(pid: u32, cpu: Option<f64>) -> ProcessRow {
        ProcessRow { pid, parent_pid:pid/2, name: format!("app{pid}"), threads: pid, cpu, working_set: cpu.map(|v| v as u64), private_bytes:cpu.map(|v|v as u64*2),cpu_ticks:cpu.map(|v|v as u64*100), key: Some(ProcessKey { pid, creation: 5 }) }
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
    fn selection_is_identity_based_and_clears_on_pid_reuse() {
        let mut data = [row(1, Some(2.0)), row(2, Some(10.0))];
        let mut v = View::default();
        v.rebuild(&data, 2);
        v.select_line(0, &data);
        assert_eq!(v.selected_row(&data).map(|p| p.pid), Some(2));
        v.choose_sort(Sort::Pid);
        v.rebuild(&data, 2);
        assert_eq!(v.selected_row(&data).map(|p| p.pid), Some(2));
        data[1].key = Some(ProcessKey { pid: 2, creation: 6 });
        v.rebuild(&data, 2);
        assert_eq!(v.selected, None);
    }
    #[test]
    fn caption_controls_and_resize_regions_do_not_overlap() {
        assert_eq!(frame_hit(900,600,0,0,false),13);
        assert_eq!(frame_hit(900,600,899,599,false),17);
        assert_eq!(frame_hit(900,600,300,20,false),2);
        assert_eq!(frame_hit(900,600,880,20,false),1);
        assert_eq!(caption_button(900,880,20),Some(Caption::Close));
        assert_eq!(caption_button(900,790,20),Some(Caption::Minimize));
        assert_eq!(frame_hit(900,600,0,0,true),2);
    }
    #[test]
    fn tab_navigation_and_details_sort() {
        assert_eq!(Tab::hit(18,50),Some(Tab::Processes));
        assert_eq!(Tab::hit(180,50),Some(Tab::Performance));
        assert_eq!(Tab::hit(300,50),Some(Tab::Details));
        assert_eq!(Tab::hit(430,50),None);
        assert_eq!(Tab::Processes.next().next(),Tab::Details);
        assert_eq!(Tab::Details.label(),"Подробности");
        assert!(!Tab::Performance.is_list());
        assert!(Tab::Details.is_list());
        assert!(!Tab::Processes.accepts_sort(Sort::Private));
        assert!(Tab::Details.accepts_sort(Sort::Private));
        let data=[row(42,Some(7.0)),row(7,None),row(8,Some(12.0))];
        let mut v=View::default();
        for sort in [Sort::Private,Sort::CpuTime] {
            v.choose_sort(sort);v.rebuild(&data,3);assert_eq!(v.indices,[2,0,1]);
        }
    }
    #[test]
    fn sorts_other_columns() {
        let data = [row(9, Some(10.0)), row(2, None)];
        let mut v = View::default();
        for sort in [Sort::Name, Sort::Pid, Sort::Threads, Sort::Memory,Sort::Parent] {
            v.choose_sort(sort);
            v.rebuild(&data, 2);
            assert_eq!(v.indices.len(), 2);
        }
    }
}
