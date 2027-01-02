//! Native, on-demand process commands. No polling, resident worker or new
//! static shell/COM dependency. Menu actions never run the selected image.
use super::{Handle, Point, wide};
use std::mem::size_of;
use std::ptr::{null, null_mut};

#[link(name = "user32")]
unsafe extern "system" {
    fn CreatePopupMenu() -> Handle;
    fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
    fn DestroyMenu(menu: Handle) -> i32;
    fn TrackPopupMenu(menu: Handle, flags: u32, x: i32, y: i32, reserved: i32, hwnd: Handle, rect: Handle) -> u32;
    fn OpenClipboard(hwnd: Handle) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, data: Handle) -> Handle;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalLock(memory: Handle) -> Handle;
    fn GlobalUnlock(memory: Handle) -> i32;
    fn GlobalFree(memory: Handle) -> Handle;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> Handle;
    fn FreeLibrary(module: Handle) -> i32;
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Command {
    Details = 1, CopyPid, CopyName, CopyPath, Location, Properties, Terminate,
}
impl Command {
    fn from_id(id: u32) -> Option<Self> {
        match id {
            1 => Some(Self::Details), 2 => Some(Self::CopyPid), 3 => Some(Self::CopyName),
            4 => Some(Self::CopyPath), 5 => Some(Self::Location), 6 => Some(Self::Properties),
            7 => Some(Self::Terminate), _ => None,
        }
    }
}

struct Menu(Handle);
impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns one popup menu.
        unsafe { DestroyMenu(self.0); }
    }
}
impl Menu {
    fn new(details: bool, terminate: bool) -> Option<Self> {
        // SAFETY: creates an independent native popup, owned by this wrapper.
        let handle = unsafe { CreatePopupMenu() };
        if handle.is_null() { return None; }
        let menu = Self(handle);
        let add = |item: Option<(Command, &str, bool)>| {
            let (flags, id, label) = match item {
                Some((cmd, label, enabled)) => (if enabled { 0 } else { 0x3 }, cmd as usize, wide(label)),
                None => (0x800, 0, Vec::new()), // MF_SEPARATOR
            };
            // SAFETY: live menu; AppendMenu copies the NUL-terminated label.
            unsafe { AppendMenuW(menu.0, flags, id, if label.is_empty() { null() } else { label.as_ptr() }) != 0 }
        };
        use Command::*;
        let items = [
            Some((Details, "Перейти к подробностям", details)),
            None,
            Some((CopyPid, "Копировать PID", true)),
            Some((CopyName, "Копировать имя процесса", true)),
            Some((CopyPath, "Копировать путь к файлу", true)),
            Some((Location, "Открыть расположение файла", true)),
            Some((Properties, "Свойства файла", true)),
            None,
            Some((Terminate, "Завершить процесс", terminate)),
        ];
        items.into_iter().all(add).then_some(menu)
    }
}

/// Returns a command only from this modal menu, or None on cancel.
pub(super) fn choose(hwnd: Handle, screen: Point, details: bool, terminate: bool) -> Option<Command> {
    let menu = Menu::new(details, terminate)?;
    // SAFETY: valid menu/HWND; no UI state borrow is held during the modal loop.
    // TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON.
    let id = unsafe { TrackPopupMenu(menu.0, 0x100 | 0x80 | 0x2, screen.x, screen.y, 0, hwnd, null_mut()) };
    Command::from_id(id).filter(|c| (*c != Command::Terminate || terminate) && (*c != Command::Details || details))
}

pub(super) fn copy_text(hwnd: Handle, value: &str) -> Result<(), &'static str> {
    if value.contains('\0') { return Err("Недопустимый текст"); }
    let text = wide(value);
    // SAFETY: allocate movable memory required by CF_UNICODETEXT.
    let mem = unsafe { GlobalAlloc(0x2, text.len() * size_of::<u16>()) };
    if mem.is_null() { return Err("Не удалось выделить память"); }
    // SAFETY: handle is owned, writable locked memory has the requested size.
    let ptr = unsafe { GlobalLock(mem) }.cast::<u16>();
    if ptr.is_null() {
        // SAFETY: ownership has not been transferred.
        unsafe { GlobalFree(mem); }
        return Err("Не удалось подготовить буфер");
    }
    // SAFETY: disjoint source/destination, both sized for text including NUL.
    unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), ptr, text.len()); GlobalUnlock(mem); }
    // SAFETY: this process owns the HWND; clipboard is opened only for this action.
    let opened = unsafe { OpenClipboard(hwnd) != 0 };
    if !opened {
        // SAFETY: clipboard did not acquire the memory.
        unsafe { GlobalFree(mem); }
        return Err("Буфер обмена занят");
    }
    // SAFETY: clipboard is open, memory is movable and initialized.
    // Windows owns the memory ONLY if SetClipboardData succeeds.
    let copied = unsafe { EmptyClipboard() != 0 && !SetClipboardData(13, mem).is_null() };
    // SAFETY: matching CloseClipboard; free only on failure before transfer.
    unsafe {
        CloseClipboard();
        if !copied { GlobalFree(mem); }
    }
    if copied { Ok(()) } else { Err("Не удалось записать в буфер обмена") }
}

struct Module(Handle);
impl Module {
    fn system(name: &str) -> Option<Self> {
        // SAFETY: explicit System32-only DLL lookup, not the current directory.
        let handle = unsafe { LoadLibraryExW(wide(name).as_ptr(), null_mut(), 0x800) };
        if handle.is_null() { None } else { Some(Self(handle)) }
    }
    fn proc(&self, name: &[u8]) -> Option<Handle> {
        if name.last() != Some(&0) { return None; }
        // SAFETY: live module and NUL-terminated ASCII API name.
        let ptr = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        (!ptr.is_null()).then_some(ptr)
    }
}
impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: one reference acquired from LoadLibraryExW.
        unsafe { FreeLibrary(self.0); }
    }
}
#[repr(C)]
struct ShellExecuteInfo {
    size: u32, mask: u32, hwnd: Handle, verb: *const u16, file: *const u16,
    parameters: *const u16, directory: *const u16, show: i32, instance: Handle,
    id_list: Handle, class_name: *const u16, class_key: Handle, hot_key: u32,
    icon_or_monitor: Handle, process: Handle,
}
type ShellExecute = unsafe extern "system" fn(*mut ShellExecuteInfo) -> i32;
type CoInit = unsafe extern "system" fn(Handle, u32) -> i32;
type CoUninit = unsafe extern "system" fn();

fn local_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.len() < 4 || !bytes[0].is_ascii_alphabetic() || bytes.get(1..3) != Some(b":\\")
        || path[3..].contains([':', '/', '\0', '"']) {
        return false;
    }
    if path[3..].split('\\').any(|p| p.is_empty() || p == "." || p == "..") { return false; }
    // SAFETY: ASCII drive root plus NUL; rejects unavailable and network drives.
    matches!(unsafe { GetDriveTypeW(wide(&path[..3]).as_ptr()) }, 2 | 3 | 6)
}

type ParseDisplayName = unsafe extern "system" fn(*const u16, Handle, *mut Handle, u32, *mut u32) -> i32;
type OpenFolder = unsafe extern "system" fn(Handle, u32, *const Handle, u32) -> i32;
type FreePidl = unsafe extern "system" fn(Handle);

/// Shell operations are only on a local path. SHOpenFolderAndSelectItems
/// reveals the executable within its parent; it does not execute that file.
pub(super) fn shell_action(hwnd: Handle, path: &str, properties: bool) -> Result<(), &'static str> {
    if !local_drive_path(path) { return Err("Неподдерживаемый или сетевой путь"); }
    let shell = Module::system("shell32.dll").ok_or("Компонент оболочки недоступен")?;
    let ole = Module::system("ole32.dll").ok_or("COM недоступен")?;
    // SAFETY: known ABI signatures for these exact system exports.
    let (init, uninit): (CoInit, CoUninit) = unsafe {
        (std::mem::transmute::<Handle, CoInit>(ole.proc(b"CoInitializeEx\0").ok_or("COM недоступен")?),
         std::mem::transmute::<Handle, CoUninit>(ole.proc(b"CoUninitialize\0").ok_or("COM недоступен")?))
    };
    // SAFETY: initialize COM only for this user-initiated operation on the UI thread.
    if unsafe { init(null_mut(), 0x2 | 0x4) } < 0 { return Err("Не удалось открыть интерфейс оболочки"); }
    // Hold initialization until the shell call completes, even on a missing export.
    struct Apartment(CoUninit);
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: matching successful CoInitializeEx, same UI thread.
            unsafe { (self.0)(); }
        }
    }
    let _apartment = Apartment(uninit);
    let target = wide(path);
    let ok = if properties {
        // SAFETY: exact ABI for ShellExecuteExW.
        let execute: ShellExecute = unsafe { std::mem::transmute::<Handle, ShellExecute>(shell.proc(b"ShellExecuteExW\0").ok_or("Операция недоступна")?) };
        let verb = wide("properties");
        let mut info = ShellExecuteInfo {
            size: size_of::<ShellExecuteInfo>() as u32, mask: 0x100 | 0x400 | 0xc,
            hwnd, verb: verb.as_ptr(), file: target.as_ptr(), parameters: null(), directory: null(), show: 1,
            instance: null_mut(), id_list: null_mut(), class_name: null(), class_key: null_mut(), hot_key: 0,
            icon_or_monitor: null_mut(), process: null_mut(),
        };
        // SAFETY: initialized SHELLEXECUTEINFOW and live strings; only the
        // properties verb is requested, never execution.
        unsafe { execute(&mut info) != 0 }
    } else {
        // SAFETY: exact ABI signatures for the named Windows shell/COM exports.
        let (parse, open, free): (ParseDisplayName, OpenFolder, FreePidl) = unsafe {
            (std::mem::transmute::<Handle, ParseDisplayName>(shell.proc(b"SHParseDisplayName\0").ok_or("Операция недоступна")?),
             std::mem::transmute::<Handle, OpenFolder>(shell.proc(b"SHOpenFolderAndSelectItems\0").ok_or("Операция недоступна")?),
             std::mem::transmute::<Handle, FreePidl>(ole.proc(b"CoTaskMemFree\0").ok_or("Операция недоступна")?))
        };
        let mut pidl = null_mut();
        // SAFETY: NUL-terminated local path and writable PIDL output.
        let parsed = unsafe { parse(target.as_ptr(), null_mut(), &mut pidl, 0, null_mut()) >= 0 };
        // SAFETY: an absolute PIDL with zero child items requests that the
        // shell reveal the item in its parent. Free the returned task memory.
        unsafe {
            let opened = parsed && !pidl.is_null() && open(pidl, 0, null(), 0) >= 0;
            if !pidl.is_null() { free(pidl); }
            opened
        }
    };
    if ok { Ok(()) } else { Err("Windows не удалось выполнить действие") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetMenuState(menu: Handle, id: u32, flags: u32) -> u32;
    }
    #[test]
    fn native_menu_creation_and_command_ids() {
        let menu = Menu::new(true, false).expect("popup");
        assert!(!menu.0.is_null());
        // SAFETY: menu exists and both IDs were inserted by its constructor.
        unsafe {
            assert_ne!(GetMenuState(menu.0, Command::Terminate as u32, 0), u32::MAX);
            assert_ne!(GetMenuState(menu.0, Command::Terminate as u32, 0) & 3, 0);
            assert_eq!(GetMenuState(menu.0, Command::Details as u32, 0) & 3, 0);
        }
        for command in [Command::Details,Command::CopyPid,Command::CopyName,Command::CopyPath,
            Command::Location,Command::Properties,Command::Terminate] {
            assert_eq!(Command::from_id(command as u32), Some(command));
        }
        assert_eq!(Command::from_id(0), None);
        assert_eq!(Command::from_id(8), None);
    }
    #[test]
    fn reject_unsafe_shell_paths() {
        for path in [r"\\server\share\app.exe", r"\\?\C:\app.exe", r"C:\..\app.exe", r"C:\app.exe:stream", "app.exe", r"C:/app.exe"] {
            assert!(!local_drive_path(path));
        }
    }
}
