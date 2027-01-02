//! Testable filtering, ordering, and scrolling independent of Win32.
use rwin_platform::monitor::{ProcessCategory, ProcessKey, ProcessRow};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort { Name, Pid, Cpu, Memory, Threads, Parent, CpuTime, Private, Io, Windows }

/// Three user-selectable sampling intervals; fast is opt-in to preserve
/// the low-resource default. History samples are independent of UI speed.
#[derive(Clone,Copy,Debug,Eq,PartialEq,Default)]
pub enum PollRate { #[default] Balanced, Fast, Eco }
impl PollRate {
    pub fn next(self)->Self {match self {Self::Balanced=>Self::Fast,Self::Fast=>Self::Eco,Self::Eco=>Self::Balanced}}
    pub fn interval_ms(self)->u32 {match self {Self::Balanced=>250,Self::Fast=>50,Self::Eco=>3000}}
    pub fn history_ms(self)->u64 {if self==Self::Eco{3000}else{1000}}
    pub fn label(self)->&'static str {match self {Self::Balanced=>"250 мс",Self::Fast=>"50 мс",Self::Eco=>"Эко 3с"}}
}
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
        match self {Self::Processes=>matches!(s,Sort::Name|Sort::Pid|Sort::Cpu|Sort::Memory|Sort::Threads|Sort::Io|Sort::Windows),
            Self::Details=>matches!(s,Sort::Name|Sort::Pid|Sort::Parent|Sort::Cpu|Sort::CpuTime|Sort::Memory|Sort::Private|Sort::Threads),
            Self::Performance=>false}
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq,Default)]
pub enum ProcessMode { #[default] Overview, List, Tree, Applications }
impl ProcessMode {
    pub fn next(self)->Self {match self {Self::Overview=>Self::List,Self::List=>Self::Tree,Self::Tree=>Self::Applications,Self::Applications=>Self::Overview}}
    pub fn label(self)->&'static str {match self {Self::Overview=>"Обзор",Self::List=>"Список",Self::Tree=>"Дерево",Self::Applications=>"Приложения"}}
}

/// Aggregate only complete counters: inaccessible/unsampled members are not zero.
#[derive(Clone,Debug)]
pub struct GroupSummary {
    pub image:Arc<str>,
    pub count:usize,
    pub cpu:Option<f64>,
    pub working_set:Option<u64>,
    pub threads:u64,
    pub io:Option<f64>,
    pub windows:u32,
    pub category:ProcessCategory,
}
struct Bucket {first:usize, rest:Vec<usize>, summary:Option<GroupSummary>}
impl Bucket {
    fn add(&mut self, index:usize, row:&ProcessRow) {
        self.rest.push(index);
        if let Some(g)=&mut self.summary {
            g.count+=1;
            g.io=g.io.zip(row.io_bytes_per_sec).map(|(a,b)|a+b);
            g.windows=g.windows.saturating_add(row.window.as_ref().map_or(0,|w|w.count));
            g.category=g.category.min(row.category);
            g.cpu=g.cpu.zip(row.cpu).map(|(a,b)|a+b);
            g.working_set=g.working_set.zip(row.working_set).and_then(|(a,b)|a.checked_add(b));
            g.threads=g.threads.saturating_add(u64::from(row.threads));
        }
    }
}

pub struct View {
    pub sort: Sort,
    pub descending: bool,
    pub query: String,
    pub offset: usize,
    pub indices: Vec<usize>,
    pub selected: Option<ProcessKey>,
    tree_rows: Vec<TreeRow>,
    collapsed: HashSet<(u32, u64)>,
    group_rows:Vec<Option<GroupSummary>>,
    expanded_groups:HashSet<Arc<str>>,
    sections:HashMap<usize,(ProcessCategory,usize)>,
    sectioned:bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeRow {
    pub depth: usize,
    pub expandable: bool,
    pub collapsed: bool,
}
impl Default for View {
    fn default() -> Self {
        Self { sort: Sort::Memory, descending: true, query: String::new(), offset: 0, indices: Vec::new(), selected: None,
            tree_rows: Vec::new(), collapsed: HashSet::new(),group_rows:Vec::new(),expanded_groups:HashSet::new(),sections:HashMap::new(),sectioned:false }
    }
}
impl View {
    pub fn choose_sort(&mut self, sort: Sort) {
        if self.sort == sort { self.descending = !self.descending; } else {
            self.sort = sort;
            self.descending = matches!(sort, Sort::Cpu | Sort::Memory | Sort::Threads | Sort::Private | Sort::CpuTime | Sort::Io | Sort::Windows);
        }
        self.offset = 0;
    }
    pub fn rebuild(&mut self, rows: &[ProcessRow], visible: usize) {
        self.tree_rows.clear();
        self.group_rows.clear();
        self.sections.clear();self.sectioned=false;
        self.sort_rows(rows, true);
        self.finish_rebuild(rows, visible);
    }
    fn sort_rows(&mut self, rows: &[ProcessRow], filter: bool) {
        let q = self.query.to_lowercase();
        self.indices.clear();
        self.indices.extend(rows.iter().enumerate().filter(|(_, row)| {
            !filter || matches_query(row, &q)
        }).map(|(i, _)| i));
        self.indices.sort_unstable_by(|&a, &b| {
            let (a, b) = (&rows[a], &rows[b]);
            // Missing metrics remain last in either direction.
            let (order, directional) = match self.sort {
                Sort::Name => (display_name(a).cmp(display_name(b)), true),
                Sort::Io => optional_cmp(a.io_bytes_per_sec,b.io_bytes_per_sec,f64::total_cmp),
                Sort::Windows => (a.window.as_ref().map_or(0,|w|w.count).cmp(&b.window.as_ref().map_or(0,|w|w.count)),true),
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
    }
    fn finish_rebuild(&mut self, rows: &[ProcessRow], visible: usize) {
        if let Some(key) = self.selected {
            if !self.indices.iter().enumerate().any(|(pos,&i)| !self.synthetic(pos) && rows[i].key == Some(key)) {
                self.selected = None;
            }
        }
        self.clamp(visible);
    }

    /// Build a forest from the current snapshot, not from stale PID-only links.
    /// Links require verified identities and an older parent; unknown or
    /// ambiguous links stay at root level. Sorting applies within sibling sets.
    pub fn rebuild_tree(&mut self, rows: &[ProcessRow], visible: usize) {
        self.group_rows.clear();
        self.sections.clear();self.sectioned=false;
        self.sort_rows(rows, false);
        let by_pid: HashMap<u32, usize> = rows.iter().enumerate().map(|(i, r)| (r.pid, i)).collect();
        let mut parents = vec![None; rows.len()];
        for (i, row) in rows.iter().enumerate() {
            if let Some(&j) = by_pid.get(&row.parent_pid) {
                if let (Some(child), Some(parent)) = (row.key, rows[j].key) {
                    // Strict ordering also makes malformed cyclic input impossible.
                    if child.creation > parent.creation && parent.creation != 0 && j != i {
                        parents[i] = Some(j);
                    }
                }
            }
        }
        self.collapsed.retain(|&(pid, creation)| {
            by_pid.get(&pid).is_some_and(|&i| rows[i].key == Some(ProcessKey { pid, creation }))
        });
        let q = self.query.to_lowercase();
        let filtering = !q.is_empty();
        let mut include = vec![!filtering; rows.len()];
        if filtering {
            for (i, row) in rows.iter().enumerate() {
                if matches_query(row, &q) {
                    let mut current = Some(i);
                    while let Some(node) = current {
                        if include[node] { break; }
                        include[node] = true;
                        current = parents[node];
                    }
                }
            }
        }
        let mut roots = Vec::new();
        let mut children = vec![Vec::new(); rows.len()];
        for &i in &self.indices {
            if !include[i] { continue; }
            if let Some(parent) = parents[i] {
                if include[parent] { children[parent].push(i); continue; }
            }
            roots.push(i);
        }
        self.indices.clear();
        self.tree_rows.clear();
        let mut stack: Vec<(usize, usize)> = roots.into_iter().rev().map(|i| (i, 0)).collect();
        while let Some((i, depth)) = stack.pop() {
            let expandable = !children[i].is_empty();
            let collapsed = expandable && !filtering && rows[i].key.is_some_and(|k| self.collapsed.contains(&(k.pid, k.creation)));
            self.indices.push(i);
            self.tree_rows.push(TreeRow { depth, expandable, collapsed });
            if !collapsed {
                stack.extend(children[i].iter().rev().map(|&child| (child, depth + 1)));
            }
        }
        self.finish_rebuild(rows, visible);
    }

    pub fn tree_row(&self, position: usize) -> TreeRow {
        self.tree_rows.get(position).copied().unwrap_or_default()
    }

    pub fn toggle_tree_line(&mut self, line: usize, rows: &[ProcessRow], visible: usize) -> bool {
        if !self.query.is_empty() { return false; }
        let position = self.offset.saturating_add(line);
        if !self.tree_row(position).expandable { return false; }
        let Some(key) = self.indices.get(position).and_then(|&i| rows.get(i)).and_then(|r| r.key) else { return false; };
        if !self.collapsed.remove(&(key.pid, key.creation)) {
            self.collapsed.insert((key.pid, key.creation));
        }
        self.rebuild_tree(rows, visible);
        true
    }
    /// Group identical verified image paths, never names or unknown paths.
    /// A header is a synthetic row, not a process target. Its aggregate is
    /// over all members even while searching for a participant by PID/name.
    pub fn rebuild_groups(&mut self, rows:&[ProcessRow], visible:usize) {
        self.rebuild_buckets(rows,visible,false);
    }
    pub fn rebuild_sections(&mut self,rows:&[ProcessRow],visible:usize) {
        self.rebuild_buckets(rows,visible,true);
    }
    fn rebuild_buckets(&mut self,rows:&[ProcessRow],visible:usize,sectioned:bool) {
        self.sectioned=sectioned;self.sections.clear();
        self.sort_rows(rows,false);
        let mut by_image:HashMap<&str,usize>=HashMap::new();
        let mut buckets:Vec<Bucket>=Vec::new();
        for &i in &self.indices {
            let row=&rows[i];
            let image=row.image.as_ref().filter(|p|!p.is_empty() && row.key.is_some_and(|k|k.creation!=0));
            if let Some(path)=image {
                if let Some(&j)=by_image.get(path.as_ref()) {
                    buckets[j].add(i,row);
                    continue;
                }
                by_image.insert(path.as_ref(),buckets.len());
            }
            let summary=image.map(|path|GroupSummary{image:Arc::clone(path),count:1,cpu:row.cpu,
                working_set:row.working_set,threads:u64::from(row.threads),io:row.io_bytes_per_sec,windows:row.window.as_ref().map_or(0,|w|w.count),category:row.category});
            buckets.push(Bucket{first:i,rest:Vec::new(),summary});
        }
        self.expanded_groups.retain(|path|by_image.get(path.as_ref()).is_some_and(|&j|!buckets[j].rest.is_empty()));
        // Sibling sorting has already ordered individual members. Sort roots
        // independently by the values shown in their aggregate columns.
        buckets.sort_unstable_by(|a,b| {
            let (ar,br)=(&rows[a.first],&rows[b.first]);
            let group=|bucket:&Bucket|!bucket.rest.is_empty();
            let cpu=|bucket:&Bucket,row:&ProcessRow|bucket.summary.as_ref().map_or(row.cpu,|g|g.cpu);
            let ram=|bucket:&Bucket,row:&ProcessRow|bucket.summary.as_ref().map_or(row.working_set,|g|g.working_set);
            let threads=|bucket:&Bucket,row:&ProcessRow|bucket.summary.as_ref().map_or(u64::from(row.threads),|g|g.threads);
            let category=|bucket:&Bucket,row:&ProcessRow|bucket.summary.as_ref().map_or(row.category,|g|g.category);
            if sectioned {
                let order=category(a,ar).cmp(&category(b,br));
                if order!=std::cmp::Ordering::Equal {return order;}
            }
            let io=|bucket:&Bucket,row:&ProcessRow|bucket.summary.as_ref().map_or(row.io_bytes_per_sec,|g|g.io);
            let windows=|bucket:&Bucket,row:&ProcessRow|bucket.summary.as_ref().map_or(row.window.as_ref().map_or(0,|w|w.count),|g|g.windows);
            let (order,directional)=match self.sort {
                Sort::Io=>optional_cmp(io(a,ar),io(b,br),f64::total_cmp),
                Sort::Windows=>(windows(a,ar).cmp(&windows(b,br)),true),
                Sort::Cpu=>optional_cmp(cpu(a,ar),cpu(b,br),f64::total_cmp),
                Sort::Memory=>optional_cmp(ram(a,ar),ram(b,br),u64::cmp),
                Sort::Threads=>(threads(a,ar).cmp(&threads(b,br)),true),
                Sort::Pid=>optional_cmp((!group(a)).then_some(ar.pid),(!group(b)).then_some(br.pid),u32::cmp),
                _=>(display_name(ar).cmp(display_name(br)),true),
            };
            (if directional && self.descending {order.reverse()} else {order})
                .then_with(||ar.pid.cmp(&br.pid))
        });
        self.indices.clear();self.tree_rows.clear();self.group_rows.clear();
        let q=self.query.to_lowercase();
        let filtering=!q.is_empty();
        let mut last_section=None;
        for bucket in buckets {
            let members=std::iter::once(bucket.first).chain(bucket.rest.iter().copied());
            if !members.clone().any(|i|matches_query(&rows[i],&q)) {continue;}
            if sectioned {
                let cat=bucket.summary.as_ref().map_or(rows[bucket.first].category,|g|g.category);
                if last_section.is_none_or(|(c,_)|c!=cat) {
                    let pos=self.indices.len();
                    self.sections.insert(pos,(cat,0));
                    self.indices.push(bucket.first);
                    self.tree_rows.push(TreeRow::default());
                    self.group_rows.push(None);
                    last_section=Some((cat,pos));
                }
                if let Some((_,pos))=last_section {self.sections.get_mut(&pos).unwrap().1+=1;}
            }
            if let Some(summary)=bucket.summary.filter(|g|g.count>1) {
                let expanded=filtering || self.expanded_groups.contains(summary.image.as_ref());
                self.indices.push(bucket.first);
                self.tree_rows.push(TreeRow{depth:0,expandable:true,collapsed:!expanded});
                self.group_rows.push(Some(summary));
                if expanded {
                    for i in members.filter(|&i|matches_query(&rows[i],&q)) {
                        self.indices.push(i);
                        self.tree_rows.push(TreeRow{depth:1,..TreeRow::default()});
                        self.group_rows.push(None);
                    }
                }
            } else {
                self.indices.push(bucket.first);
                self.tree_rows.push(TreeRow::default());
                self.group_rows.push(None);
            }
        }
        self.finish_rebuild(rows,visible);
    }
    pub fn section_row(&self,position:usize)->Option<(ProcessCategory,usize)> {self.sections.get(&position).copied()}
    pub fn synthetic(&self,position:usize)->bool {self.sections.contains_key(&position)||self.group_row(position).is_some()}
    pub fn group_row(&self,position:usize)->Option<&GroupSummary> {
        self.group_rows.get(position).and_then(Option::as_ref)
    }
    pub fn toggle_group_line(&mut self,line:usize,rows:&[ProcessRow],visible:usize)->bool {
        if !self.query.is_empty(){return false;}
        let Some(image)=self.group_row(self.offset.saturating_add(line)).map(|g|Arc::clone(&g.image)) else {return false;};
        if !self.expanded_groups.remove(image.as_ref()) {self.expanded_groups.insert(image);}
        self.selected=None;
        self.rebuild_buckets(rows,visible,self.sectioned);
        true
    }
    pub fn select_line(&mut self, line: usize, rows: &[ProcessRow]) {
        let position=self.offset.saturating_add(line);
        if self.synthetic(position){self.selected=None;return;}
        self.selected = self.indices.get(position)
            .and_then(|&i| rows.get(i)).and_then(|row| row.key);
    }
    pub fn selected_row<'a>(&self, rows: &'a [ProcessRow]) -> Option<&'a ProcessRow> {
        let key = self.selected?;
        rows.iter().find(|row| row.key == Some(key))
    }
    /// Find a real row by identity, not by PID or a synthetic group/section.
    pub fn position_of(&self, key: ProcessKey, rows: &[ProcessRow]) -> Option<usize> {
        self.indices.iter().enumerate().position(|(pos, &i)| {
            !self.synthetic(pos) && rows.get(i).is_some_and(|r| r.key == Some(key))
        })
    }
    /// Reveal the exact row after changing tabs or sorting.
    pub fn focus_key(&mut self, key: ProcessKey, rows: &[ProcessRow], visible: usize) -> bool {
        let Some(pos) = self.position_of(key, rows) else { self.selected = None; return false; };
        self.selected = Some(key);
        if pos < self.offset { self.offset = pos; }
        else if pos >= self.offset.saturating_add(visible.max(1)) {
            self.offset = pos.saturating_sub(visible.max(1) - 1);
        }
        self.clamp(visible);
        true
    }
    pub fn clamp(&mut self, visible: usize) {
        self.offset = self.offset.min(self.indices.len().saturating_sub(visible.max(1)));
    }
    pub fn scroll(&mut self, delta: isize, visible: usize) {
        self.offset = self.offset.saturating_add_signed(delta);
        self.clamp(visible);
    }
}
pub fn display_name(row:&ProcessRow)->&str {
    row.presentation.as_ref().and_then(|p|p.description.as_deref()).unwrap_or(&row.name)
}
fn matches_query(row: &ProcessRow, q: &str) -> bool {
    q.is_empty() || row.name.to_lowercase().contains(q) || row.pid.to_string().contains(q) || display_name(row).to_lowercase().contains(q) || row.window.as_ref().is_some_and(|w|w.title.to_lowercase().contains(q))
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
        ProcessRow { pid, parent_pid:pid/2, name: format!("app{pid}"), image:None, category:ProcessCategory::Unknown,window:None,io_bytes_per_sec:None,presentation:None, threads: pid, cpu, working_set: cpu.map(|v| v as u64), private_bytes:cpu.map(|v|v as u64*2),cpu_ticks:cpu.map(|v|v as u64*100), key: Some(ProcessKey { pid, creation: 5 }) }
    }
    #[test]
    fn fast_polling_has_independent_history_interval() {
        let normal=PollRate::default();
        assert_eq!((normal.interval_ms(),normal.history_ms(),normal.label()),(250,1000,"250 мс"));
        let fast=normal.next();
        assert_eq!((fast.interval_ms(),fast.history_ms(),fast.label()),(50,1000,"50 мс"));
        let eco=fast.next();
        assert_eq!((eco.interval_ms(),eco.history_ms()),(3000,3000));
        assert_eq!(eco.next(),normal);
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
    fn focus_exact_process_reveals_row_and_rejects_reused_pid() {
        let mut data = [row(1, Some(2.0)), row(2, Some(10.0)), row(3, Some(1.0))];
        let key = data[2].key.unwrap();
        let mut v = View::default();
        v.rebuild(&data, 1);
        assert!(v.focus_key(key, &data, 1));
        assert_eq!(v.position_of(key, &data), Some(v.offset));
        assert_eq!(v.selected, Some(key));
        data[2].key = Some(ProcessKey { creation: key.creation + 1, ..key });
        v.rebuild(&data, 1);
        assert!(!v.focus_key(key, &data, 1));
        assert_eq!(v.selected, None);
        v.query = "app2".into();
        v.rebuild(&data, 1);
        assert!(!v.focus_key(data[0].key.unwrap(), &data, 1));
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
        for sort in [Sort::Name, Sort::Pid, Sort::Threads, Sort::Memory,Sort::Parent,Sort::Io,Sort::Windows] {
            v.choose_sort(sort);
            v.rebuild(&data, 2);
            assert_eq!(v.indices.len(), 2);
        }
    }

    #[test]
    fn tree_orders_siblings_and_preserves_parent_context_for_search() {
        let mut data = [row(1, Some(1.0)), row(2, Some(20.0)), row(3, Some(30.0)), row(4, Some(40.0))];
        for p in &mut data { p.key = Some(ProcessKey { pid:p.pid, creation:u64::from(p.pid)*10 }); }
        data[0].parent_pid=0;
        data[1].parent_pid=1;
        data[2].parent_pid=1;
        data[3].parent_pid=2;
        let mut v=View::default();
        v.rebuild_tree(&data, 8);
        assert_eq!(v.indices,[0,2,1,3]);
        assert_eq!(v.tree_row(0),TreeRow{depth:0,expandable:true,collapsed:false});
        assert_eq!(v.tree_row(3).depth,2);
        assert!(v.toggle_tree_line(0,&data,8));
        assert_eq!(v.indices,[0]);
        assert!(v.tree_row(0).collapsed);
        v.query="app4".into();
        v.rebuild_tree(&data,8);
        assert_eq!(v.indices,[0,1,3]);
        assert!(!v.toggle_tree_line(0,&data,8));
        v.query.clear();
        v.rebuild_tree(&data,8);
        assert_eq!(v.indices,[0]);
        assert!(v.toggle_tree_line(0,&data,8));
        assert_eq!(v.indices,[0,2,1,3]);
    }

    #[test]
    fn tree_rejects_reused_or_unknown_parent_identity_and_prunes_collapses() {
        let mut data=[row(10,Some(3.0)),row(11,Some(4.0)),row(12,None)];
        data[0].key=Some(ProcessKey{pid:10,creation:20});
        data[1].key=Some(ProcessKey{pid:11,creation:30});
        data[1].parent_pid=10;
        data[2].key=None;
        data[2].parent_pid=10;
        let mut v=View::default();
        v.rebuild_tree(&data,8);
        assert_eq!(v.indices,[0,1,2]);
        assert!(v.toggle_tree_line(0,&data,8));
        assert_eq!(v.indices,[0,2]);
        data[0].key=Some(ProcessKey{pid:10,creation:40});
        v.rebuild_tree(&data,8);
        assert_eq!(v.indices,[1,0,2]);
        assert!(v.collapsed.is_empty());
        assert!(!v.tree_row(0).expandable);
        assert_eq!(v.tree_row(0).depth,0);
        v.rebuild(&data,8);
        assert_eq!(v.tree_row(0),TreeRow::default());
    }
    #[test]
    fn application_groups_use_verified_images_and_aggregate_complete_metrics() {
        let mut data=[row(10,Some(3.0)),row(11,Some(4.0)),row(12,Some(5.0)),row(13,None),row(14,Some(1.0))];
        for p in &mut data {p.name="same.exe".into();}
        let path:Arc<str>=Arc::from(r"C:\Apps\same.exe");
        data[0].image=Some(Arc::clone(&path));data[1].image=Some(Arc::clone(&path));
        data[2].image=Some(Arc::from(r"D:\Other\same.exe"));
        data[3].image=Some(Arc::clone(&path));data[3].key=None;
        let mut v=View::default();v.rebuild_groups(&data,10);
        assert_eq!(v.indices.len(),4);
        let g=v.group_row(0).expect("highest aggregate");
        assert_eq!((g.count,g.cpu,g.working_set,g.threads),(2,Some(7.0),Some(7),21));
        v.select_line(0,&data);assert!(v.selected.is_none());
        assert!(!v.focus_key(data[0].key.unwrap(),&data,10));
        assert!(v.toggle_group_line(0,&data,10));
        assert!(v.focus_key(data[0].key.unwrap(),&data,10));
        assert_eq!(v.indices.len(),6);
        v.select_line(1,&data);assert!(v.selected.is_some());
        assert!(v.toggle_group_line(0,&data,10));assert!(v.selected.is_none());
        v.query="11".into();v.rebuild_groups(&data,10);
        assert_eq!(v.indices.len(),2);assert_eq!(v.group_row(0).unwrap().count,2);
        assert_eq!(data[v.indices[1]].pid,11);
        assert!(!v.toggle_group_line(0,&data,10));
        v.query.clear();v.rebuild_groups(&data,10);assert!(v.tree_row(0).collapsed);
        data[1].cpu=None;v.rebuild_groups(&data,10);
        assert_eq!(v.group_row(0).unwrap().cpu,None);
        v.rebuild(&data,10);assert!(v.group_row(0).is_none());
    }
    #[test]
    fn overview_sections_remain_ordered_and_headers_are_not_targets() {
        use ProcessCategory::*;
        let mut data=[row(10,Some(1.0)),row(11,Some(2.0)),row(12,Some(90.0)),row(13,Some(7.0)),row(14,None)];
        let image:Arc<str>=Arc::from(r"C:\Apps\app.exe");
        data[0].category=Background;data[0].image=Some(Arc::clone(&image));
        data[1].category=Application;data[1].image=Some(image);
        data[1].window=Some(rwin_platform::monitor::WindowInfo{title:Arc::from("Editor title"),count:2});
        data[0].io_bytes_per_sec=Some(10.0);data[1].io_bytes_per_sec=Some(20.0);
        data[2].category=Background;data[3].category=Windows;
        let mut v=View::default();v.rebuild_sections(&data,20);
        assert_eq!(v.section_row(0),Some((Application,1)));
        assert_eq!(v.section_row(2),Some((Background,1)));
        assert_eq!(v.section_row(4),Some((Windows,1)));
        assert_eq!(v.section_row(6),Some((Unknown,1)));
        assert_eq!(v.group_row(1).unwrap().io,Some(30.0));
        assert_eq!(v.group_row(1).unwrap().windows,2);
        v.select_line(0,&data);assert!(v.selected.is_none());
        v.select_line(1,&data);assert!(v.selected.is_none());
        assert!(v.toggle_group_line(1,&data,20));assert_eq!(v.indices.len(),10);
        v.select_line(2,&data);assert!(v.selected.is_some());
        assert!(v.toggle_group_line(1,&data,20));
        data[0].io_bytes_per_sec=None;
        v.rebuild_sections(&data,20);assert_eq!(v.group_row(1).unwrap().io,None);
        v.query="editor title".into();v.rebuild_sections(&data,20);
        assert_eq!(v.indices.len(),3);
        assert_eq!(data[v.indices[2]].pid,11);
        v.rebuild(&data,20);assert!(v.section_row(0).is_none());
    }
    #[test]
    fn application_group_mode_cycles_and_no_guessing_from_names() {
        let mut v=View::default();let mut data=[row(20,Some(3.0)),row(21,Some(3.0))];
        data[1].name=data[0].name.clone();v.rebuild_groups(&data,8);
        assert_eq!(v.indices.len(),2);assert!(v.group_row(0).is_none());
        assert_eq!(ProcessMode::List.next().next().next().next(),ProcessMode::List);
        assert_eq!(ProcessMode::Applications.label(),"Приложения");
    }

}
