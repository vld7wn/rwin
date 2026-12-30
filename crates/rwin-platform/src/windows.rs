//! Minimal, read-only Win32 bindings for the initial dependency-free probe.
//! Prefer maintained windows-rs bindings when the platform layer is expanded.

use std::ffi::c_void;
use std::mem::size_of_val;
use std::ptr::null_mut;

use rwin_core::target::{Architecture, HostInfo, HostOs, WindowsDetails};

type Handle = *mut c_void;
const HKEY_LOCAL_MACHINE: Handle = 0x80000002_u32 as i32 as isize as Handle;
const RRF_RT_REG_SZ: u32 = 0x00000002;
const RRF_RT_REG_DWORD: u32 = 0x00000010;
const RRF_SUBKEY_WOW6464KEY: u32 = 0x00010000;
const ERROR_SUCCESS: i32 = 0;
const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: Handle,
        sub_key: *const u16,
        value: *const u16,
        flags: u32,
        value_type: *mut u32,
        data: *mut c_void,
        data_size: *mut u32,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn IsWow64Process2(
        process: Handle,
        process_machine: *mut u16,
        native_machine: *mut u16,
    ) -> i32;
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_string(value: &str) -> Option<String> {
    let sub_key = wide(CURRENT_VERSION);
    let value = wide(value);
    let mut data = [0_u16; 256];
    let capacity = size_of_val(&data);
    let mut bytes = capacity as u32;
    // SAFETY: the predefined HKEY is valid; both UTF-16 names are terminated,
    // the output buffer is initialized and live, and bytes is its capacity.
    // The flags restrict the read to a native-view REG_SZ.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub_key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS
        || bytes < 2
        || bytes % 2 != 0
        || bytes as usize > capacity
    {
        return None;
    }
    let data = &data[..bytes as usize / 2];
    let (0, body) = data.split_last()? else {
        return None;
    };
    if body.contains(&0) {
        return None;
    }
    String::from_utf16(body).ok().filter(|s| !s.is_empty())
}

fn read_dword(value: &str) -> Option<u32> {
    let sub_key = wide(CURRENT_VERSION);
    let value = wide(value);
    let mut data = 0_u32;
    let mut bytes = size_of_val(&data) as u32;
    // SAFETY: the data and size pointers refer to writable u32 values;
    // the names are NUL-terminated, and the flags restrict the returned type.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub_key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD | RRF_SUBKEY_WOW6464KEY,
            null_mut(),
            (&mut data as *mut u32).cast(),
            &mut bytes,
        )
    };
    (status == ERROR_SUCCESS && bytes == 4).then_some(data)
}

fn native_architecture() -> Option<Architecture> {
    let mut process_machine = 0_u16;
    let mut native_machine = 0_u16;
    // SAFETY: GetCurrentProcess returns a process pseudohandle that does not
    // require closing. Both output pointers are writable USHORT storage.
    let success = unsafe {
        IsWow64Process2(
            GetCurrentProcess(),
            &mut process_machine,
            &mut native_machine,
        )
    };
    if success == 0 {
        return None;
    }
    Some(match native_machine {
        0x8664 => Architecture::X86_64,
        0xaa64 => Architecture::Aarch64,
        0x014c => Architecture::X86,
        _ => Architecture::Other,
    })
}

pub(super) fn probe(process_architecture: Architecture) -> HostInfo {
    HostInfo {
        os: HostOs::Windows,
        process_architecture,
        native_architecture: native_architecture(),
        windows: Some(WindowsDetails {
            edition_id: read_string("EditionID"),
            installation_type: read_string("InstallationType"),
            display_version: read_string("DisplayVersion"),
            build: read_string("CurrentBuildNumber").and_then(|value| value.parse().ok()),
            update_build_revision: read_dword("UBR"),
        }),
    }
}
