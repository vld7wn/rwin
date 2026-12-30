//! Native documented Windows APIs. All handles are query-only and closed on drop.
use super::{Memory, RawProcess, RawSample, SystemTicks};
use std::ffi::c_void;
use std::mem::size_of;

type Handle = *mut c_void;
const INVALID_HANDLE_VALUE: Handle = -1_isize as Handle;
const TH32CS_SNAPPROCESS: u32 = 0x2;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const ERROR_NO_MORE_FILES: u32 = 18;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct FileTime { low: u32, high: u32 }
impl FileTime { fn ticks(self) -> u64 { u64::from(self.low) | (u64::from(self.high) << 32) } }

#[repr(C)]
struct ProcessEntry {
    size: u32, usage: u32, pid: u32, heap: usize, module: u32,
    threads: u32, parent_pid: u32, priority: i32, flags: u32, name: [u16; 260],
}
#[repr(C)]
#[derive(Default)]
struct MemoryStatus {
    length: u32, load: u32, total_phys: u64, avail_phys: u64,
    total_page: u64, avail_page: u64, total_virtual: u64,
    avail_virtual: u64, avail_extended_virtual: u64,
}
#[repr(C)]
#[derive(Default)]
struct ProcessMemory {
    size: u32, page_faults: u32, peak_working_set: usize, working_set: usize,
    peak_paged_pool: usize, paged_pool: usize, peak_nonpaged_pool: usize,
    nonpaged_pool: usize, pagefile: usize, peak_pagefile: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetLastError() -> u32;
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GetActiveProcessorCount(group: u16) -> u32;
    fn GetProcessTimes(process: Handle, creation: *mut FileTime, exit: *mut FileTime,
        kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    fn K32GetProcessMemoryInfo(process: Handle, counters: *mut ProcessMemory, size: u32) -> i32;
}

struct OwnedHandle(Handle);
impl OwnedHandle {
    fn new(handle: Handle) -> Option<Self> {
        (!handle.is_null() && handle != INVALID_HANDLE_VALUE).then_some(Self(handle))
    }
}
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns only valid real handles, never pseudohandles.
        unsafe { CloseHandle(self.0); }
    }
}
fn system_ticks() -> Option<SystemTicks> {
    let (mut idle, mut kernel, mut user) = (FileTime::default(), FileTime::default(), FileTime::default());
    // SAFETY: pointers are valid initialized FILETIME outputs. CPU percentages
    // are intentionally unavailable for multiple processor groups.
    let ok = unsafe {
        GetActiveProcessorCount(0xffff) <= 64 && GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0
    };
    ok.then_some(SystemTicks { idle: idle.ticks(), kernel: kernel.ticks(), user: user.ticks() })
}
fn memory() -> Option<Memory> {
    let mut m = MemoryStatus { length: size_of::<MemoryStatus>() as u32, ..Default::default() };
    // SAFETY: MEMORYSTATUSEX is initialized with its ABI size.
    let ok = unsafe { GlobalMemoryStatusEx(&mut m) != 0 };
    ok.then_some(Memory { total: m.total_phys, available: m.avail_phys })
}
fn process_metrics(pid: u32) -> (Option<(u64, u64)>, Option<u64>) {
    // SAFETY: only query-limited access requested, no inheritance or write access.
    let Some(handle) = OwnedHandle::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) }) else {
        return (None, None);
    };
    let (mut creation, mut exit, mut kernel, mut user) =
        (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
    let mut m = ProcessMemory { size: size_of::<ProcessMemory>() as u32, ..Default::default() };
    // SAFETY: held valid process handle and correctly sized initialized outputs.
    let (ok_time, ok_mem) = unsafe {
        (GetProcessTimes(handle.0, &mut creation, &mut exit, &mut kernel, &mut user) != 0,
        K32GetProcessMemoryInfo(handle.0, &mut m, size_of::<ProcessMemory>() as u32) != 0)
    };
    (ok_time.then(|| (creation.ticks(), kernel.ticks().saturating_add(user.ticks()))),
        ok_mem.then_some(m.working_set as u64))
}
pub(super) fn collect() -> Result<RawSample, String> {
    let ticks = system_ticks();
    let memory = memory();
    // SAFETY: process-only Toolhelp snapshot, PID argument ignored for this flag.
    let snapshot = OwnedHandle::new(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) })
        .ok_or_else(|| format!("Process snapshot failed: {}", std::io::Error::last_os_error()))?;
    // SAFETY: all fields are integral/pointer-sized integers and fixed UTF-16,
    // so zero initialization is valid; the API requires the size field.
    let mut entry: ProcessEntry = unsafe { std::mem::zeroed() };
    entry.size = size_of::<ProcessEntry>() as u32;
    let mut processes = Vec::with_capacity(128);
    // SAFETY: valid snapshot and initialized output record with ABI size.
    let mut ok = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while ok != 0 {
        let len = entry.name.iter().position(|&x| x == 0).unwrap_or(entry.name.len());
        let (identity_and_ticks, working_set) = process_metrics(entry.pid);
        processes.push(RawProcess { pid: entry.pid, name: String::from_utf16_lossy(&entry.name[..len]),
            threads: entry.threads, identity_and_ticks, working_set });
        // SAFETY: same valid snapshot and reusable record.
        ok = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    // SAFETY: immediately after failed Toolhelp call, its thread-local error is available.
    if unsafe { GetLastError() } != ERROR_NO_MORE_FILES {
        return Err("Process enumeration incomplete".into());
    }
    Ok(RawSample { ticks, memory, processes })
}

// Assert the x64 ABI used by our supported client target.
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<ProcessEntry>() == 568);
    assert!(size_of::<MemoryStatus>() == 64);
    assert!(size_of::<ProcessMemory>() == 72);
};
