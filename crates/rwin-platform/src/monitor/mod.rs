//! Read-only metrics and narrowly scoped, explicitly requested process control.
use std::collections::HashMap;
use std::sync::Arc;

pub mod benchmark;

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub mod signatures;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemTicks {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

impl SystemTicks {
    pub fn delta(self, previous: Self) -> Option<(u64, u64)> {
        let total = self.kernel.checked_sub(previous.kernel)?
            .checked_add(self.user.checked_sub(previous.user)?)?;
        let idle = self.idle.checked_sub(previous.idle)?;
        (total > 0 && idle <= total).then(|| (total, total - idle))
    }
}

#[derive(Clone, Debug)]
pub struct RawProcess {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    /// Verified executable image path, queried only in application-group mode.
    pub image: Option<Arc<str>>,
    pub threads: u32,
    pub identity_and_ticks: Option<(u64, u64)>,
    pub working_set: Option<u64>,
    pub private_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
}
impl Memory {
    pub fn used(self) -> u64 { self.total.saturating_sub(self.available) }
    pub fn percent(self) -> Option<f64> {
        (self.total > 0).then(|| self.used() as f64 / self.total as f64 * 100.0)
    }
}

#[derive(Clone,Copy,Debug)]
pub struct SystemInfo {pub logical_processors:u32,pub uptime_ms:u64}

#[derive(Debug)]
pub struct RawSample {
    pub system: Option<SystemInfo>,
    pub ticks: Option<SystemTicks>,
    pub memory: Option<Memory>,
    pub processes: Vec<RawProcess>,
}

#[derive(Clone, Debug)]
pub struct ProcessRow {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    /// Verified executable image path, queried only in application-group mode.
    pub image: Option<Arc<str>>,
    pub threads: u32,
    pub cpu: Option<f64>,
    pub working_set: Option<u64>,
    pub private_bytes: Option<u64>,
    pub cpu_ticks: Option<u64>,
    pub key: Option<ProcessKey>,
}

#[derive(Debug, Default)]
pub struct Snapshot {
    pub system: Option<SystemInfo>,
    pub cpu: Option<f64>,
    pub memory: Option<Memory>,
    pub processes: Vec<ProcessRow>,
}

#[cfg(windows)]
type ImagePaths = HashMap<ProcessKey,Option<Arc<str>>>;

#[derive(Default)]
pub struct Sampler {
    previous_system: Option<SystemTicks>,
    previous_processes: HashMap<(u32, u64), u64>,
    #[cfg(windows)]
    image_paths: ImagePaths,
}

impl Sampler {
    pub fn reset(&mut self) {
        self.previous_system = None;
        self.previous_processes.clear();
        #[cfg(windows)]
        self.image_paths.clear();
    }

    pub fn ingest(&mut self, raw: RawSample) -> Snapshot {
        let delta = raw.ticks.zip(self.previous_system)
            .and_then(|(current, previous)| current.delta(previous));
        let cpu = delta.map(|(total, busy)| busy as f64 / total as f64 * 100.0);
        let mut next = HashMap::with_capacity(raw.processes.len());
        let processes = raw.processes.into_iter().map(|p| {
            let process_cpu = p.identity_and_ticks.and_then(|(identity, ticks)| {
                let key = (p.pid, identity);
                next.insert(key, ticks);
                let elapsed = ticks.checked_sub(*self.previous_processes.get(&key)?)?;
                let (total, _) = delta?;
                // Accounts for all CPUs. Non-simultaneous samples can differ slightly.
                Some((elapsed as f64 / total as f64 * 100.0).clamp(0.0, 100.0))
            });
            ProcessRow { pid: p.pid, parent_pid:p.parent_pid, name: p.name, image:p.image, threads: p.threads,
                cpu: process_cpu, working_set: p.working_set, private_bytes:p.private_bytes,
                cpu_ticks:p.identity_and_ticks.map(|(_,ticks)|ticks),
                key: p.identity_and_ticks.map(|(creation, _)| ProcessKey {pid: p.pid, creation}) }
        }).collect();
        self.previous_processes = next;
        self.previous_system = raw.ticks;
        Snapshot { system:raw.system,cpu, memory: raw.memory, processes }
    }

    #[cfg(windows)]
    pub fn sample(&mut self) -> Result<Snapshot, String> {
        self.sample_with_images(false)
    }

    #[cfg(windows)]
    pub fn sample_with_images(&mut self, enabled:bool) -> Result<Snapshot, String> {
        if !enabled { self.image_paths.clear(); }
        let raw=windows::collect(enabled.then_some(&mut self.image_paths))?;
        let snapshot=self.ingest(raw);
        if enabled {
            // Retain only identities from this complete snapshot. PID reuse
            // never inherits the preceding image, including a failed lookup.
            self.image_paths.retain(|key,_|self.previous_processes.contains_key(&(key.pid,key.creation)));
        }
        Ok(snapshot)
    }
}


#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ProcessKey {
    pub pid: u32,
    pub creation: u64,
}

/// Cheap preflight; the native operation also validates identity, owner,
/// session, image location and critical status on its exact opened handle.
pub fn process_action_allowed(key: ProcessKey, name: &str, own_pid: u32) -> bool {
    if key.pid <= 4 || key.pid == own_pid || key.creation == 0 || name.is_empty() {
        return false;
    }
    const PROTECTED: &[&str] = &[
        "system", "system idle process", "registry", "smss.exe", "csrss.exe",
        "wininit.exe", "winlogon.exe", "lsass.exe", "services.exe", "svchost.exe",
        "dwm.exe", "explorer.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe",
        "searchhost.exe", "searchapp.exe", "searchui.exe", "searchindexer.exe",
        "systemsettings.exe", "shellappruntime.exe", "runtimebroker.exe", "taskhostw.exe",
        "sihost.exe", "ctfmon.exe", "msmpeng.exe", "securityhealthservice.exe",
        "securityhealthsystray.exe", "logonui.exe", "lsaiso.exe",
    ];
    !PROTECTED.iter().any(|entry| name.eq_ignore_ascii_case(entry))
}

/// Explicit single-process termination. Never used by polling or integration.
/// Caller must obtain confirmation from the interactive user before calling.
#[cfg(windows)]
pub fn terminate_selected(key: ProcessKey, expected_name: &str) -> Result<(), String> {
    windows::terminate_selected(key, expected_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn raw(total: u64, idle: u64, identity: u64, ticks: u64) -> RawSample {
        RawSample { system:Some(SystemInfo{logical_processors:4,uptime_ms:1000}), ticks: Some(SystemTicks { idle, kernel: total, user: 0 }),
            memory: Some(Memory { total: 100, available: 30 }),
            processes: vec![RawProcess { pid: 7, parent_pid:5, name: "test.exe".into(), image:None, threads: 2,
                identity_and_ticks: Some((identity, ticks)), working_set: Some(12),private_bytes:Some(8) }] }
    }
    #[cfg(windows)]
    #[test]
    fn image_paths_are_cached_only_for_verified_current_identities() {
        let mut sampler=Sampler::default();
        let own=std::process::id();
        let first=sampler.sample_with_images(true).expect("first snapshot");
        let row=first.processes.iter().find(|r|r.pid==own).expect("self process");
        let image=row.image.as_ref().expect("own image path");
        let key=row.key.expect("own creation identity");
        let second=sampler.sample_with_images(true).expect("second snapshot");
        let row2=second.processes.iter().find(|r|r.key==Some(key)).expect("same process");
        assert!(Arc::ptr_eq(image,row2.image.as_ref().expect("cached image")));
        assert!(sampler.sample().expect("flat snapshot").processes.iter().all(|r|r.image.is_none()));
        assert!(sampler.image_paths.is_empty());
    }
    #[test]
    fn first_sample_and_reused_pid_stay_unknown() {
        let mut s = Sampler::default();
        assert_eq!(s.ingest(raw(100, 50, 1, 10)).processes[0].cpu, None);
        let second = s.ingest(raw(200, 80, 1, 30));
        assert_eq!(second.cpu, Some(70.0));
        assert_eq!(second.processes[0].cpu, Some(20.0));
        assert_eq!(second.processes[0].private_bytes, Some(8));
        assert_eq!(second.processes[0].cpu_ticks, Some(30));
        assert_eq!(second.processes[0].parent_pid, 5);
        assert_eq!(second.system.unwrap().logical_processors,4);
        let reused = s.ingest(raw(300, 100, 2, 60));
        assert_eq!(reused.processes[0].cpu, None);
        assert_eq!(reused.processes[0].key, Some(ProcessKey { pid: 7, creation: 2 }));
    }
    #[test]
    fn reset_discards_old_counters_and_regressions() {
        let mut s = Sampler::default();
        s.ingest(raw(100, 50, 1, 10));
        assert_eq!(s.ingest(raw(90, 40, 1, 5)).cpu, None);
        s.reset();
        assert_eq!(s.ingest(raw(200, 80, 1, 30)).cpu, None);
    }
    #[test]
    fn preflight_refuses_self_and_shell() {
        let key = ProcessKey { pid: 120, creation: 40 };
        assert!(!process_action_allowed(key, "Explorer.EXE", 10));
        assert!(!process_action_allowed(key, "app.exe", 120));
        assert!(!process_action_allowed(ProcessKey { pid: 4, ..key }, "app.exe", 120));
        assert!(!process_action_allowed(ProcessKey { creation: 0, ..key }, "app.exe", 10));
        assert!(process_action_allowed(key, "app.exe", 10));
    }
    #[test]
    fn missing_metrics_and_memory_percent() {
        let mut s = Sampler::default();
        let data = s.ingest(RawSample { system:None,ticks: None, memory: None, processes: vec![] });
        assert!(data.cpu.is_none() && data.memory.is_none());
        assert_eq!(Memory { total: 100, available: 30 }.percent(), Some(70.0));
        assert_eq!(Memory { total: 0, available: 0 }.percent(), None);
    }
}
