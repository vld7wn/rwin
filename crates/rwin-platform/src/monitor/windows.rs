//! Native documented Windows APIs. Polling is query-only; explicit termination
//! has its own validated handle and never requests privilege elevation.
use super::{ProcessCategory, WindowInfo, ImagePaths, Memory, ProcessKey, RawProcess, RawSample, SystemInfo, SystemTicks, process_action_allowed};
use std::{collections::HashMap, ffi::c_void, sync::Arc};
use std::mem::size_of;
use std::time::{Duration,Instant};

pub(super) mod signature;

type Handle = *mut c_void;
const INVALID_HANDLE_VALUE: Handle = -1_isize as Handle;
const TH32CS_SNAPPROCESS: u32 = 0x2;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const PROCESS_TERMINATE: u32 = 1;
const SYNCHRONIZE: u32 = 0x00100000;
const TOKEN_QUERY: u32 = 8;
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
struct ProcessMemoryEx {
    size: u32, page_faults: u32, peak_working_set: usize, working_set: usize,
    peak_paged_pool: usize, paged_pool: usize, peak_nonpaged_pool: usize,
    nonpaged_pool: usize, pagefile: usize, peak_pagefile: usize, private_usage: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
    fn GetLastError() -> u32;
    fn GetCurrentProcess() -> Handle;
    fn GetWindowsDirectoryW(buffer: *mut u16, size: u32) -> u32;
    fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
    fn QueryFullProcessImageNameW(process: Handle, flags: u32, path: *mut u16, size: *mut u32) -> i32;
    fn IsProcessCritical(process: Handle, critical: *mut i32) -> i32;
    fn TerminateProcess(process: Handle, code: u32) -> i32;
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GetActiveProcessorCount(group: u16) -> u32;
    fn GetTickCount64() -> u64;
    fn GetProcessIoCounters(process: Handle, counters: *mut [u64;6]) -> i32;
    fn GetProcessTimes(process: Handle, creation: *mut FileTime, exit: *mut FileTime,
        kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    fn K32GetProcessMemoryInfo(process: Handle, counters: *mut ProcessMemoryEx, size: u32) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(callback: unsafe extern "system" fn(Handle,isize)->i32, data:isize)->i32;
    fn IsWindowVisible(hwnd:Handle)->i32;
    fn GetWindow(hwnd:Handle,command:u32)->Handle;
    fn GetWindowThreadProcessId(hwnd:Handle,pid:*mut u32)->u32;
    fn GetWindowLongPtrW(hwnd:Handle,index:i32)->isize;
    fn GetWindowTextW(hwnd:Handle,buffer:*mut u16,count:i32)->i32;
}
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmGetWindowAttribute(hwnd:Handle,attribute:u32,value:*mut u32,size:u32)->i32;
}
/// One bounded enumeration of the current desktop; no messages to other apps.
fn visible_windows()->Option<HashMap<ProcessKey,WindowInfo>> {
    unsafe extern "system" fn visit(hwnd:Handle,data:isize)->i32 {
        // SAFETY: EnumWindows runs synchronously with a live exclusive map.
        let map=unsafe{&mut *(data as *mut HashMap<ProcessKey,WindowInfo>)};
        if map.len()>=512 {return 0;}
        let (mut pid,mut cloaked,mut title)=(0,0,[0u16;256]);
        // SAFETY: live callback HWND, writable outputs, read-only window queries.
        let n=unsafe {
            if IsWindowVisible(hwnd)==0 || !GetWindow(hwnd,4).is_null()
                || GetWindowLongPtrW(hwnd,-20)&0x80!=0
                || (DwmGetWindowAttribute(hwnd,14,&mut cloaked,4)>=0 && cloaked!=0) {return 1;}
            if GetWindowThreadProcessId(hwnd,&mut pid)==0 || pid==0 {return 1;}
            GetWindowTextW(hwnd,title.as_mut_ptr(),title.len() as i32)
        };
        if n<=0 {return 1;}
        // SAFETY: query-only access to the observed PID.
        let Some(handle)=OwnedHandle::new(unsafe{OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,pid)}) else{return 1;};
        let (mut c,mut e,mut k,mut u)=(FileTime::default(),FileTime::default(),FileTime::default(),FileTime::default());
        let mut verify=0;
        // SAFETY: live query handle, initialized outputs, recheck HWND PID.
        if unsafe{GetProcessTimes(handle.0,&mut c,&mut e,&mut k,&mut u)==0
            || GetWindowThreadProcessId(hwnd,&mut verify)==0} || verify!=pid || c.ticks()==0 {return 1;}
        let title=String::from_utf16_lossy(&title[..n as usize]);
        if title.trim().is_empty(){return 1;}
        map.entry(ProcessKey{pid,creation:c.ticks()}).and_modify(|w|w.count=w.count.saturating_add(1))
            .or_insert_with(||WindowInfo{title:Arc::from(title),count:1});
        1
    }
    let mut map=HashMap::new();
    // SAFETY: synchronous enumeration; callback cannot outlive this map.
    (unsafe{EnumWindows(visit,(&mut map as *mut HashMap<ProcessKey,WindowInfo>) as isize)}!=0).then_some(map)
}
/// Window topology is slower-changing than CPU and memory. Avoid crawling
/// the desktop twenty times a second in the 50-ms mode. Creation identity
/// still gates every association with the fresh process snapshot.
#[derive(Default)]
pub(super) struct WindowInventory {
    checked:Option<Instant>,
    windows:Option<HashMap<ProcessKey,WindowInfo>>,
    root:Option<String>,
}
impl WindowInventory {
    fn refresh(&mut self){
        if self.checked.is_none_or(|t|t.elapsed()>=Duration::from_millis(250)){
            self.windows=visible_windows();
            if self.root.is_none(){self.root=windows_dir().map(|s|format!("{}\\",s.trim_end_matches('\\')).to_lowercase());}
            self.checked=Some(Instant::now());
        }
    }
}
fn category(pid:u32,image:Option<&str>,window:bool,enumerated:bool,root:Option<&str>)->ProcessCategory {
    if matches!(pid,0|4) {return ProcessCategory::Windows;}
    if window {return ProcessCategory::Application;}
    let (Some(image),Some(root))=(image,root) else{return ProcessCategory::Unknown;};
    let path=image.to_lowercase();
    if path.starts_with(root) {return ProcessCategory::Windows;}
    if enumerated {ProcessCategory::Background}else{ProcessCategory::Unknown}
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn GetTokenInformation(token: Handle, class: u32, info: *mut c_void, size: u32, needed: *mut u32) -> i32;
    fn EqualSid(a: *const c_void, b: *const c_void) -> i32;
}

struct OwnedHandle(Handle);
impl OwnedHandle {
    fn new(handle: Handle) -> Option<Self> {
        if !handle.is_null() && handle != INVALID_HANDLE_VALUE { Some(Self(handle)) } else { None }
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
#[derive(Default)]
struct ProcessMetrics {identity_and_ticks:Option<(u64,u64)>,working_set:Option<u64>,private_bytes:Option<u64>,image:Option<Arc<str>>,io_bytes:Option<u64>}
fn process_metrics(pid: u32, images:Option<&mut ImagePaths>,overview:bool) -> ProcessMetrics {
    // SAFETY: only query-limited access requested, no inheritance or write access.
    let Some(handle) = OwnedHandle::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) }) else {
        return ProcessMetrics::default();
    };
    let (mut creation, mut exit, mut kernel, mut user) =
        (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
    let mut m = ProcessMemoryEx { size: size_of::<ProcessMemoryEx>() as u32, ..Default::default() };
    // SAFETY: held valid process handle and correctly sized initialized outputs.
    let (ok_time, ok_mem) = unsafe {
        (GetProcessTimes(handle.0, &mut creation, &mut exit, &mut kernel, &mut user) != 0,
        K32GetProcessMemoryInfo(handle.0, &mut m, size_of::<ProcessMemoryEx>() as u32) != 0)
    };
    let image=if ok_time && creation.ticks()!=0 {
        images.and_then(|cache| cache.entry(ProcessKey{pid,creation:creation.ticks()})
            .or_insert_with(||image_path(handle.0).map(Arc::from)).clone())
    } else {None};
    let mut io=[0u64;6];
    // SAFETY: IO_COUNTERS consists of six consecutive unsigned 64-bit counters.
    let io_bytes=if overview && unsafe{GetProcessIoCounters(handle.0,&mut io)}!=0 {
        io[3].checked_add(io[4])
    } else {None};
    ProcessMetrics {io_bytes,identity_and_ticks:ok_time.then(|| (creation.ticks(),kernel.ticks().saturating_add(user.ticks()))),
        working_set:ok_mem.then_some(m.working_set as u64),private_bytes:ok_mem.then_some(m.private_usage as u64),image}
}
/// PROCESS_MEMORY_COUNTERS_EX and process CPU ticks for the current process.
pub(super) fn self_counters() -> Result<super::benchmark::Counters, String> {
    let (mut creation, mut exit, mut kernel, mut user) =
        (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
    let mut m = ProcessMemoryEx { size: size_of::<ProcessMemoryEx>() as u32, ..Default::default() };
    // SAFETY: the current process pseudohandle is not owned; all outputs
    // are writable and correctly sized. Only read-only APIs are called.
    let (ok, processors) = unsafe {
        let process = GetCurrentProcess();
        (GetProcessTimes(process, &mut creation, &mut exit, &mut kernel, &mut user) != 0
            && K32GetProcessMemoryInfo(process, &mut m, size_of::<ProcessMemoryEx>() as u32) != 0,
            GetActiveProcessorCount(0xffff))
    };
    if !ok || processors == 0 { return Err("Process counters unavailable".into()); }
    Ok(super::benchmark::Counters {
        cpu_ticks: kernel.ticks().checked_add(user.ticks()).ok_or("CPU counter overflow")?,
        working_set: m.working_set as u64,
        private_bytes: m.private_usage as u64,
        logical_processors: processors,
    })
}

pub(super) fn collect(mut images:Option<&mut ImagePaths>,inventory:Option<&mut WindowInventory>) -> Result<RawSample, String> {
    let ticks = system_ticks();
    let memory = memory();
    // SAFETY: value-only read-only system queries.
    let (cores,uptime)=unsafe {(GetActiveProcessorCount(0xffff),GetTickCount64())};
    let system=(cores>0).then_some(SystemInfo{logical_processors:cores,uptime_ms:uptime});
    // SAFETY: process-only Toolhelp snapshot, PID argument ignored for this flag.
    let snapshot = OwnedHandle::new(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) })
        .ok_or_else(|| format!("Process snapshot failed: {}", std::io::Error::last_os_error()))?;
    // SAFETY: all fields are integral/pointer-sized integers and fixed UTF-16,
    // so zero initialization is valid; the API requires the size field.
    let mut entry: ProcessEntry = unsafe { std::mem::zeroed() };
    entry.size = size_of::<ProcessEntry>() as u32;
    let overview=inventory.is_some();
    let (windows,root)=inventory.map_or((None,None),|i|{
        i.refresh();(i.windows.as_ref(),i.root.as_deref())
    });
    let mut processes = Vec::with_capacity(128);
    // SAFETY: valid snapshot and initialized output record with ABI size.
    let mut ok = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while ok != 0 {
        let len = entry.name.iter().position(|&x| x == 0).unwrap_or(entry.name.len());
        let m=process_metrics(entry.pid,images.as_deref_mut(),overview);
        let window=m.identity_and_ticks.and_then(|(creation,_)|windows?.get(&ProcessKey{pid:entry.pid,creation}).cloned());
        let category=category(entry.pid,m.image.as_deref(),window.is_some(),windows.is_some(),root);
        processes.push(RawProcess { pid: entry.pid, parent_pid:entry.parent_pid, name: String::from_utf16_lossy(&entry.name[..len]),
            image:m.image, category,window,io_bytes:m.io_bytes, threads: entry.threads, identity_and_ticks:m.identity_and_ticks, working_set:m.working_set,private_bytes:m.private_bytes });
        // SAFETY: same valid snapshot and reusable record.
        ok = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    // SAFETY: immediately after failed Toolhelp call, its thread-local error is available.
    if unsafe { GetLastError() } != ERROR_NO_MORE_FILES {
        return Err("Process enumeration incomplete".into());
    }
    Ok(RawSample { system,ticks, memory, processes })
}

// Assert the x64 ABI used by our supported client target.
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<ProcessEntry>() == 568);
    assert!(size_of::<MemoryStatus>() == 64);
    assert!(size_of::<ProcessMemoryEx>() == 80);
};

fn session_id(pid: u32) -> Option<u32> {
    let mut session = 0;
    // SAFETY: the session output is valid and the PID is a numeric identifier.
    let ok = unsafe { ProcessIdToSessionId(pid, &mut session) != 0 };
    ok.then_some(session)
}
fn token_for(process: Handle) -> Option<OwnedHandle> {
    let mut token = std::ptr::null_mut();
    // SAFETY: valid process handle/pseudohandle, writable handle output.
    let ok = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) != 0 };
    if ok { OwnedHandle::new(token) } else { None }
}
fn same_user(process: Handle) -> bool {
    // SAFETY: GetCurrentProcess gives a valid non-owning pseudohandle.
    let Some(own) = token_for(unsafe { GetCurrentProcess() }) else { return false; };
    let Some(target) = token_for(process) else { return false; };
    // Aligned stack buffers for TOKEN_USER and its SID, valid until EqualSid returns.
    let (mut a, mut b) = ([0_usize; 128], [0_usize; 128]);
    let (mut needed_a, mut needed_b) = (0_u32, 0_u32);
    let bytes = size_of::<[usize; 128]>() as u32;
    // SAFETY: token handles are valid, buffers are aligned and appropriately sized.
    // On success TOKEN_USER contains a SID pointer into the buffer.
    unsafe {
        GetTokenInformation(own.0, 1, a.as_mut_ptr().cast(), bytes, &mut needed_a) != 0
            && GetTokenInformation(target.0, 1, b.as_mut_ptr().cast(), bytes, &mut needed_b) != 0
            && a[0] != 0 && b[0] != 0
            && EqualSid(a[0] as *const c_void, b[0] as *const c_void) != 0
    }
}
fn image_path(process: Handle) -> Option<String> {
    let mut buffer = [0_u16; 2048];
    let mut size = buffer.len() as u32;
    // SAFETY: valid process handle, writable UTF-16 buffer and capacity.
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) != 0 };
    if !ok || size == 0 || size as usize >= buffer.len() { return None; }
    String::from_utf16(&buffer[..size as usize]).ok()
}
pub(super) fn selected_image_path(key: ProcessKey) -> Result<String, String> {
    if key.pid <= 4 || key.creation == 0 { return Err("Идентификатор недоступен".into()); }
    // SAFETY: query and non-mutating liveness check only; no elevation or inheritance.
    let handle = OwnedHandle::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, 0, key.pid) })
        .ok_or("Процесс завершился или доступ запрещён")?;
    let (mut creation, mut exit, mut kernel, mut user) =
        (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
    // SAFETY: live held process object, initialized writable FILETIME outputs.
    // WAIT_TIMEOUT with zero timeout means the process is still running.
    let valid = unsafe {
        GetProcessTimes(handle.0, &mut creation, &mut exit, &mut kernel, &mut user) != 0
            && creation.ticks() == key.creation && WaitForSingleObject(handle.0, 0) == 258
    };
    if !valid { return Err("Процесс завершился или его PID был переиспользован".into()); }
    let path = image_path(handle.0).ok_or("Путь к файлу недоступен")?;
    // SAFETY: same held object, zero-time check after the path was read.
    if unsafe { WaitForSingleObject(handle.0, 0) } != 258 { return Err("Процесс завершился".into()); }
    Ok(path)
}

fn windows_dir() -> Option<String> {
    let mut buffer = [0_u16; 1024];
    // SAFETY: initialized writable UTF-16 buffer with declared capacity.
    let n = unsafe { GetWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if n == 0 || n >= buffer.len() { return None; }
    String::from_utf16(&buffer[..n]).ok()
}
fn ordinary_image(path: &str, windows: &str) -> bool {
    let norm = |s: &str| s.replace('/', "\\").to_lowercase();
    let path = norm(path);
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    let windows = norm(windows);
    let root = windows.trim_end_matches('\\');
    // Reject non-drive paths and all images under the Windows directory.
    path.as_bytes().get(1..3) == Some(b":\\") &&
        !path.eq(root) && !path.starts_with(&format!("{root}\\"))
}

pub(super) fn terminate_selected(key: ProcessKey, expected_name: &str) -> Result<(), String> {
    let own_pid = std::process::id();
    if !process_action_allowed(key, expected_name, own_pid) { return Err("Process protected".into()); }
    let own_session = session_id(own_pid).filter(|s| *s != 0).ok_or("Session unavailable")?;
    if session_id(key.pid) != Some(own_session) { return Err("Different or unknown session".into()); }
    // SAFETY: one explicitly selected PID; exact query + termination rights, no inheritance.
    // No action occurs until all checks on this same handle succeed.
    let handle = OwnedHandle::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, 0, key.pid) })
        .ok_or("Access denied or process disappeared")?;
    let (mut creation, mut exit, mut kernel, mut user) =
        (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
    let mut critical = 1;
    // SAFETY: same held process handle and writable outputs.
    let valid = unsafe {
        GetProcessTimes(handle.0, &mut creation, &mut exit, &mut kernel, &mut user) != 0
            && creation.ticks() == key.creation
            && IsProcessCritical(handle.0, &mut critical) != 0 && critical == 0
    };
    if !valid || session_id(key.pid) != Some(own_session) || !same_user(handle.0) {
        return Err("Process identity, owner, session or critical status could not be verified".into());
    }
    let path = image_path(handle.0).ok_or("Image path unavailable")?;
    let name = path.rsplit(['\\', '/']).next().ok_or("Image name unavailable")?;
    let windows = windows_dir().ok_or("Windows directory unavailable")?;
    if !name.eq_ignore_ascii_case(expected_name)
        || !process_action_allowed(key, name, own_pid) || !ordinary_image(&path, &windows) {
        return Err("System image or different process".into());
    }
    // SAFETY: exact process object is held open; identity, user, session, path
    // and noncritical status were checked; caller explicitly confirmed this action.
    if unsafe { TerminateProcess(handle.0, 1) } == 0 {
        return Err("Termination refused by Windows".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};
    use std::time::Duration;

    #[test]
    fn selected_image_path_requires_exact_live_identity() {
        let own = std::process::id();
        let mut sampler = super::super::Sampler::default();
        let sample = sampler.sample().expect("snapshot");
        let key = sample.processes.iter().find(|r| r.pid == own).and_then(|r| r.key).expect("own identity");
        let actual = selected_image_path(key).expect("own image");
        assert!(actual.to_ascii_lowercase().ends_with(".exe"));
        assert!(selected_image_path(ProcessKey { creation: key.creation ^ 1, ..key }).is_err());
        assert!(selected_image_path(ProcessKey { pid: 0, creation: 0 }).is_err());
    }

    #[test]
    fn windows_directory_and_non_drive_images_are_refused() {
        assert!(!ordinary_image(r"C:\Windows\System32\notepad.exe", r"C:\Windows"));
        assert!(!ordinary_image(r"\\?\C:\WINDOWS\System32\notepad.exe", r"C:\Windows"));
        assert!(!ordinary_image(r"\\server\share\app.exe", r"C:\Windows"));
        assert!(ordinary_image(r"C:\Users\Tester\app.exe", r"C:\Windows"));
        assert!(ordinary_image(r"C:\WindowsApps\app.exe", r"C:\Windows"));
    }

    #[test]
    fn control_child_waits() {
        if std::env::var_os("RWIN_CONTROL_SMOKE_CHILD").is_some() {
            std::thread::sleep(Duration::from_secs(15));
        }
    }

    struct ChildGuard(Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn process_control_only_tests_its_own_child() {
        let own=std::process::id();
        assert!(terminate_selected(ProcessKey {pid:own,creation:1}, "anything.exe").is_err());
        let child=Command::new(std::env::current_exe().expect("test exe"))
            .args(["--exact","monitor::windows::tests::control_child_waits"])
            .env("RWIN_CONTROL_SMOKE_CHILD","1")
            .spawn().expect("launch disposable test child");
        let mut child=ChildGuard(child);
        let id=child.0.id();
        let process=(0..20).find_map(|_|{
            let result=collect(None,None).ok()?.processes.into_iter().find(|r|r.pid==id && r.identity_and_ticks.is_some());
            if result.is_none(){std::thread::sleep(Duration::from_millis(50));}
            result
        }).expect("observe the test child");
        let (creation,_)=process.identity_and_ticks.expect("child identity");
        let key=ProcessKey{pid:id,creation};
        assert!(terminate_selected(ProcessKey {creation:creation.wrapping_add(1),..key},&process.name).is_err());
        assert!(child.0.try_wait().expect("child status").is_none());
        let result=terminate_selected(key,&process.name);
        if session_id(own).is_some_and(|s|s!=0) {
            result.expect("allowed child termination");
            assert!(!child.0.wait().expect("child exit").success());
        } else {
            // Hosted service runners may have session 0; production must refuse.
            assert!(result.is_err());
            assert!(child.0.try_wait().expect("child status").is_none());
        }
    }
}
