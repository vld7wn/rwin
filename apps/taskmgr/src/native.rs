//! Single-window GDI host. No embedded browser, GPU dependency or render thread.
//! Unsafe calls are confined to this ABI boundary.
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use rwin_platform::monitor::{Sampler, Snapshot};
use rwin_ui::{Color, Motion, Quality, Theme, ThemeMode};
use rwin_ui::glass::{GlassFrame, Panel};
use crate::view::{Sort, View};

type Handle = *mut c_void;
type Wparam = usize;
type Lparam = isize;
type Lresult = isize;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }
impl Rect {
    fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self { Self { left, top, right, bottom } }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point { x: i32, y: i32 }
#[repr(C)]
struct Message { hwnd: Handle, message: u32, wparam: Wparam, lparam: Lparam, time: u32, point: Point, private: u32 }
#[repr(C)]
struct WindowClass {
    style: u32, proc: Option<unsafe extern "system" fn(Handle, u32, Wparam, Lparam) -> Lresult>,
    class_extra: i32, window_extra: i32, instance: Handle, icon: Handle,
    cursor: Handle, background: Handle, menu_name: *const u16, class_name: *const u16,
}
#[repr(C)]
struct Paint { dc: Handle, erase: i32, rect: Rect, restore: i32, update: i32, reserved: [u8; 32] }
#[repr(C)]
struct MinMaxInfo { reserved: Point, max_size: Point, max_position: Point, min_track: Point, max_track: Point }
#[repr(C)]
struct BitmapHeader {
    size: u32, width: i32, height: i32, planes: u16, bit_count: u16,
    compression: u32, size_image: u32, xppm: i32, yppm: i32, colors_used: u32, colors_important: u32,
}
#[repr(C)]
struct BitmapInfo { header: BitmapHeader, colors: [u32; 1] }

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WindowClass) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32,
        x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, instance: Handle, param: Handle) -> Handle;
    fn DefWindowProcW(hwnd: Handle, message: u32, wparam: Wparam, lparam: Lparam) -> Lresult;
    fn ShowWindow(hwnd: Handle, command: i32) -> i32;
    fn UpdateWindow(hwnd: Handle) -> i32;
    fn DestroyWindow(hwnd: Handle) -> i32;
    fn GetMessageW(msg: *mut Message, hwnd: Handle, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Message) -> i32;
    fn DispatchMessageW(msg: *const Message) -> Lresult;
    fn PostQuitMessage(code: i32);
    fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
    fn GetClientRect(hwnd: Handle, rect: *mut Rect) -> i32;
    fn BeginPaint(hwnd: Handle, paint: *mut Paint) -> Handle;
    fn EndPaint(hwnd: Handle, paint: *const Paint) -> i32;
    fn InvalidateRect(hwnd: Handle, rect: *const Rect, erase: i32) -> i32;
    fn SetTimer(hwnd: Handle, id: usize, milliseconds: u32, proc: Handle) -> usize;
    fn KillTimer(hwnd: Handle, id: usize) -> i32;
    fn DrawTextW(dc: Handle, text: *const u16, count: i32, rect: *mut Rect, format: u32) -> i32;
    fn FillRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetStockObject(index: i32) -> Handle;
    fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32, weight: i32,
        italic: u32, underline: u32, strike_out: u32, charset: u32, output_precision: u32,
        clip_precision: u32, quality: u32, pitch: u32, face: *const u16) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn SelectObject(dc: Handle, object: Handle) -> Handle;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
    fn SetDCBrushColor(dc: Handle, color: u32) -> u32;
    fn SetStretchBltMode(dc: Handle, mode: i32) -> i32;
    fn StretchDIBits(dc: Handle, x: i32, y: i32, dw: i32, dh: i32,
        sx: i32, sy: i32, sw: i32, sh: i32, bits: *const c_void,
        info: *const BitmapInfo, usage: u32, rop: u32) -> i32;
}

const TIMER: usize = 1;
const ROW_HEIGHT: i32 = 29;
const HEADER_Y: i32 = 225;
const ROWS_Y: i32 = 255;
const FOOTER: i32 = 28;
const MARGIN: i32 = 16;
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000f;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_TIMER: u32 = 0x0113;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_MOUSEWHEEL: u32 = 0x020a;

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }
fn rgb(Color(r, g, b): Color) -> u32 { u32::from(r) | (u32::from(g)<<8) | (u32::from(b)<<16) }

struct Font(Handle);
impl Font {
    fn new(size: i32, weight: i32) -> Self {
        let face = wide("Segoe UI");
        // SAFETY: face is NUL terminated; other parameters are value types.
        Self(unsafe { CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) })
    }
}
impl Drop for Font {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: owned font, restored from each DC before drop.
            unsafe { DeleteObject(self.0); }
        }
    }
}
struct Fonts { normal: Font, bold: Font, large: Font }
impl Fonts {
    fn new() -> Self { Self { normal: Font::new(15, 400), bold: Font::new(15, 600), large: Font::new(27, 600) } }
}

struct State {
    sampler: Sampler,
    snapshot: Snapshot,
    view: View,
    theme: Theme,
    frame: Option<(i32, i32, GlassFrame)>,
    fonts: Fonts,
    timer_running: bool,
    eco: bool,
    width: i32,
    height: i32,
    error: Option<String>,
    pending_surrogate: Option<u16>,
    wheel_remainder: i32,
}
impl State {
    fn new() -> Self {
        Self { sampler: Sampler::default(), snapshot: Snapshot::default(), view: View::default(),
            theme: Theme::new(ThemeMode::Dark, Quality::Balanced, Motion::Reduced), frame: None,
            fonts: Fonts::new(), timer_running: false, eco: false, width: 900, height: 640,
            error: None, pending_surrogate: None, wheel_remainder: 0 }
    }
    fn visible(&self) -> usize { ((self.height - FOOTER - ROWS_Y).max(0) / ROW_HEIGHT) as usize }
    fn refresh_view(&mut self) {
        let visible = self.visible();
        self.view.rebuild(&self.snapshot.processes, visible);
    }
    fn refresh(&mut self) {
        match self.sampler.sample() {
            Ok(data) => { self.snapshot = data; self.error = None; }
            Err(err) => { self.sampler.reset(); self.error = Some(err); }
        }
        self.refresh_view();
    }
    fn invalidate(&self, hwnd: Handle) {
        // SAFETY: valid window on owning UI thread, no erasing or callbacks here.
        unsafe { InvalidateRect(hwnd, null(), 0); }
    }
    fn start_timer(&mut self, hwnd: Handle) {
        if !self.timer_running {
            // SAFETY: window is on its owning thread; NULL callback posts WM_TIMER.
            self.timer_running = unsafe { SetTimer(hwnd, TIMER, if self.eco { 3000 } else { 1000 }, null_mut()) != 0 };
        }
    }
    fn stop_timer(&mut self, hwnd: Handle) {
        if self.timer_running {
            // SAFETY: known timer identifier associated with this window.
            unsafe { KillTimer(hwnd, TIMER); }
        }
        self.timer_running = false;
    }
    fn toggle_eco(&mut self, hwnd: Handle) {
        let was_running = self.timer_running;
        self.stop_timer(hwnd);
        self.eco = !self.eco;
        if was_running { self.start_timer(hwnd); }
    }
    fn toggle_theme(&mut self) {
        let mode = if self.theme.mode == ThemeMode::Dark { ThemeMode::Light } else { ThemeMode::Dark };
        self.theme = Theme::new(mode, self.theme.quality, Motion::Reduced);
        self.frame = None;
    }
    fn toggle_material(&mut self) {
        let quality = match self.theme.quality {
            Quality::Balanced => Quality::Solid, Quality::Solid => Quality::High, Quality::High => Quality::Balanced
        };
        self.theme = Theme::new(self.theme.mode, quality, Motion::Reduced);
        self.frame = None;
    }
    fn panels(&self) -> [Panel; 4] {
        let card_w = (self.width - MARGIN * 4) / 3;
        let card = |i| Panel { x: MARGIN + (card_w + MARGIN) * i, y: 65, width: card_w, height: 101, radius: 16 };
        [card(0), card(1), card(2), Panel { x: MARGIN, y: 179, width: self.width - MARGIN * 2,
            height: (self.height - 179 - FOOTER).max(0), radius: 16 }]
    }
    fn columns(&self) -> [i32; 6] {
        let left = MARGIN + 12;
        let right = self.width - MARGIN - 18;
        let avail = (right - left).max(10);
        [left, left + avail * 43 / 100, left + avail * 55 / 100,
            left + avail * 69 / 100, left + avail * 87 / 100, right]
    }
    fn scroll(&mut self, delta: isize) {
        let visible = self.visible();
        self.view.scroll(delta, visible);
    }
    fn stream_char(&mut self, code: u16) {
        if code == 8 {
            self.pending_surrogate = None;
            self.view.query.pop();
        } else if code == 27 {
            self.pending_surrogate = None;
            self.view.query.clear();
        } else if (0xd800..=0xdbff).contains(&code) {
            self.pending_surrogate = Some(code);
            return;
        } else if self.view.query.chars().count() < 80 {
            let c = if let Some(high) = self.pending_surrogate.take() {
                char::decode_utf16([high, code]).next().and_then(Result::ok)
            } else { char::from_u32(u32::from(code)) };
            if let Some(c) = c.filter(|c| !c.is_control()) { self.view.query.push(c); }
        }
        self.view.offset = 0;
        self.refresh_view();
    }
    fn click(&mut self, hwnd: Handle, x: i32, y: i32) {
        if (12..=55).contains(&y) {
            let right = self.width - MARGIN;
            if x >= right - 90 { self.toggle_eco(hwnd); }
            else if x >= right - 184 { self.toggle_material(); }
            else if x >= right - 270 { self.toggle_theme(); }
        } else if (HEADER_Y..ROWS_Y).contains(&y) {
            let columns = self.columns();
            for (i, sort) in [Sort::Name, Sort::Pid, Sort::Cpu, Sort::Memory, Sort::Threads].into_iter().enumerate() {
                if (columns[i]..columns[i+1]).contains(&x) { self.view.choose_sort(sort); self.refresh_view(); break; }
            }
        }
    }
    fn paint(&mut self, dc: Handle, w: i32, h: i32) {
        if w <= 0 || h <= 0 { return; }
        if self.width != w || self.height != h { self.width = w; self.height = h; self.refresh_view(); }
        let panels = self.panels();
        if self.frame.as_ref().is_none_or(|(a,b,_)| *a != w || *b != h) {
            self.frame = Some((w,h,GlassFrame::render(w as u32,h as u32,&panels,self.theme)));
        }
        let palette = self.theme.palette;
        if let Some((_,_,frame)) = &self.frame {
            let info = BitmapInfo { header: BitmapHeader { size: size_of::<BitmapHeader>() as u32,
                width: frame.width as i32, height: -(frame.height as i32), planes: 1, bit_count: 32, compression: 0,
                size_image: 0, xppm: 0, yppm: 0, colors_used: 0, colors_important: 0 }, colors: [0] };
            // SAFETY: DC is valid inside BeginPaint; top-down 32-bit DIB has exactly width*height pixels.
            // COLORONCOLOR avoids extra full-size image buffers.
            unsafe {
                SetStretchBltMode(dc, 3);
                StretchDIBits(dc, 0, 0, w, h, 0, 0, frame.width as i32, frame.height as i32,
                    frame.pixels.as_ptr().cast(), &info, 0, 0x00cc0020);
            }
        }
        let large = &self.fonts.large;
        let normal = &self.fonts.normal;
        let bold = &self.fonts.bold;
        text(dc, Rect::new(22, 7, w-290, 58), "RWin  /  Диспетчер процессов", large, palette.text, false);
        let right = w-MARGIN;
        text(dc,Rect::new(right-270,12,right-184,55),"Тема F2",normal,palette.secondary_text,true);
        let material = match self.theme.quality { Quality::Solid => "Solid F3", Quality::Balanced => "Glass F3", Quality::High => "High F3" };
        text(dc,Rect::new(right-184,12,right-90,55),material,normal,palette.secondary_text,true);
        text(dc,Rect::new(right-90,12,right,55),if self.eco {"Эко 3с F4"} else {"1с F4"},normal,palette.accent,true);
        let cpu = self.snapshot.cpu.map_or("—".into(), |v| format!("{v:.1}%"));
        let mem = self.snapshot.memory.map_or("—".into(), |m| format!("{:.1} / {:.1} ГиБ", m.used() as f64/1073741824.0, m.total as f64/1073741824.0));
        let mem_percent = self.snapshot.memory.and_then(|m| m.percent());
        let count = self.snapshot.processes.len().to_string();
        for (i,(label,value,percent)) in [("ЦП",cpu,self.snapshot.cpu),("Память",mem,mem_percent),("Процессы",count,None)].into_iter().enumerate() {
            let p = panels[i];
            text(dc, Rect::new(p.x+14,p.y+9,p.x+p.width-12,p.y+35),label,normal,palette.secondary_text,false);
            text(dc, Rect::new(p.x+14,p.y+34,p.x+p.width-12,p.y+77),&value,large,palette.text,false);
            if let Some(v)=percent {
                let left = p.x+14;
                let width = (p.width-28).max(0);
                fill(dc, Rect::new(left,p.y+83,left+width,p.y+87),palette.border);
                fill(dc, Rect::new(left,p.y+83,left+(width as f64*v.clamp(0.0,100.0)/100.0) as i32,p.y+87),palette.accent);
            }
        }
        let filter = if self.view.query.is_empty() { "Фильтр: начните печатать имя или PID".into() }
            else { format!("Фильтр: {}   (Esc — очистить)", self.view.query) };
        text(dc, Rect::new(28,186,w-155,222),&filter,normal,palette.text,false);
        text(dc, Rect::new(w-150,186,w-28,222),&format!("{} / {}",self.view.indices.len(),self.snapshot.processes.len()),normal,palette.secondary_text,true);
        let columns = self.columns();
        for (i,(label,sort)) in [("Имя процесса",Sort::Name),("PID",Sort::Pid),("ЦП, %",Sort::Cpu),("Память, МиБ",Sort::Memory),("Потоки",Sort::Threads)].into_iter().enumerate() {
            let title = if self.view.sort == sort { format!("{label} {}",if self.view.descending {"↓"} else {"↑"}) } else { label.into() };
            text(dc, Rect::new(columns[i]+3,HEADER_Y,columns[i+1]-5,ROWS_Y),&title,bold,palette.accent,i!=0);
        }
        fill(dc,Rect::new(MARGIN+12,ROWS_Y-1,w-MARGIN-12,ROWS_Y),palette.border);
        for (line,&index) in self.view.indices.iter().skip(self.view.offset).take(self.visible()).enumerate() {
            let row = &self.snapshot.processes[index];
            let y = ROWS_Y + line as i32 * ROW_HEIGHT;
            if y+ROW_HEIGHT > h-FOOTER { break; }
            let values = [&row.name, &row.pid.to_string(),
                &row.cpu.map_or("—".into(),|v|format!("{v:.1}")),
                &row.working_set.map_or("—".into(),|v|format!("{:.1}",v as f64/1048576.0)),
                &row.threads.to_string()];
            for (i,value) in values.into_iter().enumerate() {
                text(dc,Rect::new(columns[i]+3,y,columns[i+1]-5,y+ROW_HEIGHT),value,normal,
                    if i==0 {palette.text} else {palette.secondary_text},i!=0);
            }
        }
        let total=self.view.indices.len();
        let visible=self.visible().max(1);
        if total>visible {
            let y0=ROWS_Y;
            let track=(h-FOOTER-y0-4).max(1);
            let thumb=((track as usize*visible/total) as i32).max(12).min(track);
            let y=y0+((track-thumb) as usize*self.view.offset/(total-visible)) as i32;
            fill(dc,Rect::new(w-MARGIN-7,y,w-MARGIN-3,y+thumb),palette.accent);
        }
        let footer = if self.error.is_some() {"Ошибка опроса · данные могут устареть"}
            else if !self.timer_running {"Опрос приостановлен"} else {"Только чтение · колёсико / ↑↓ · сортировка по заголовкам"};
        let own = self.snapshot.processes.iter().find(|r| r.pid == std::process::id());
        let own_mem = own.and_then(|r| r.working_set).map_or("—".into(),|v|format!("{:.1} МиБ",v as f64/1048576.0));
        let own_cpu = own.and_then(|r| r.cpu).map_or("—".into(),|v|format!("{v:.1}%"));
        text(dc,Rect::new(20,h-FOOTER,w-230,h),footer,normal,palette.secondary_text,false);
        text(dc,Rect::new(w-230,h-FOOTER,w-20,h),&format!("RWin: {own_mem} · {own_cpu}"),normal,palette.accent,true);
    }
}
fn text(dc: Handle, mut bounds: Rect, value: &str, font: &Font, color: Color, right: bool) {
    if bounds.right<=bounds.left || bounds.bottom<=bounds.top { return; }
    let text = wide(value);
    // SAFETY: live DC and font; UTF-16 buffer and RECT remain valid for synchronous calls.
    // Restore previous selected font to preserve GDI ownership.
    unsafe {
        let chosen = if font.0.is_null() { GetStockObject(17) } else { font.0 };
        let old = SelectObject(dc, chosen);
        SetTextColor(dc,rgb(color));
        SetBkMode(dc,1);
        DrawTextW(dc,text.as_ptr(),(text.len()-1) as i32,&mut bounds,0x20|0x4|0x8000|0x800|if right {2} else {0});
        if !old.is_null() { SelectObject(dc,old); }
    }
}
fn fill(dc: Handle, bounds: Rect, color: Color) {
    // SAFETY: DC and RECT valid; DC_BRUSH is a shared stock object, not owned.
    unsafe { SetDCBrushColor(dc,rgb(color)); FillRect(dc,&bounds,GetStockObject(18)); }
}

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

fn with_state<R>(f: impl FnOnce(&mut State)->R) -> Option<R> {
    STATE.with(|slot| slot.try_borrow_mut().ok().and_then(|mut slot| slot.as_mut().map(f)))
}
unsafe extern "system" fn window_proc(hwnd: Handle,msg:u32,wp:Wparam,lp:Lparam)->Lresult {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| dispatch(hwnd,msg,wp,lp))) {
        Ok(value) => value,
        Err(_) => {
            // SAFETY: posted on this UI thread; never unwind over the FFI boundary.
            unsafe { PostQuitMessage(1); }
            0
        }
    }
}
fn dispatch(hwnd:Handle,msg:u32,wp:Wparam,lp:Lparam)->Lresult {
    match msg {
        WM_CREATE => { with_state(|s| { s.refresh(); s.start_timer(hwnd); }); 0 }
        WM_DESTROY => {
            with_state(|s| s.stop_timer(hwnd));
            // SAFETY: this is the owning thread's single top-level window.
            unsafe { PostQuitMessage(0); }
            0
        }
        WM_CLOSE => {
            // SAFETY: hwnd is a live window; no state borrow is held.
            unsafe { DestroyWindow(hwnd); }
            0
        }
        WM_GETMINMAXINFO => {
            // SAFETY: this message supplies a writable MINMAXINFO pointer.
            let info=unsafe { &mut *(lp as *mut MinMaxInfo) };
            info.min_track=Point{x:720,y:500};
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            with_state(|s| {
                if wp==1 {
                    s.stop_timer(hwnd);
                    s.sampler.reset();
                } else {
                    if !s.timer_running { s.refresh(); s.start_timer(hwnd); }
                    s.invalidate(hwnd);
                }
            });
            0
        }
        WM_TIMER if wp==TIMER => { with_state(|s| { if s.timer_running { s.refresh(); s.invalidate(hwnd); } }); 0 }
        WM_PAINT => {
            // SAFETY: zero valid for PAINTSTRUCT; pair BeginPaint/EndPaint unconditionally.
            let mut paint:Paint=unsafe { std::mem::zeroed() };
            // SAFETY: live window and valid output PAINTSTRUCT, used solely for WM_PAINT.
            let dc=unsafe { BeginPaint(hwnd,&mut paint) };
            let mut rect=Rect::default();
            // SAFETY: valid writable RECT and current window.
            unsafe { GetClientRect(hwnd,&mut rect); }
            if !dc.is_null() { with_state(|s| s.paint(dc,rect.right,rect.bottom)); }
            // SAFETY: matching BeginPaint and initialized PAINTSTRUCT.
            unsafe { EndPaint(hwnd,&paint); }
            0
        }
        WM_MOUSEWHEEL => {
            let delta=((wp>>16)&0xffff) as i16 as i32;
            with_state(|s| {
                s.wheel_remainder+=delta;
                let steps=s.wheel_remainder/120;
                s.wheel_remainder%=120;
                s.scroll(-(steps as isize)*3);
                s.invalidate(hwnd);
            });
            0
        }
        WM_KEYDOWN => {
            let handled=with_state(|s| {
                let page=s.visible().max(1) as isize;
                match wp {
                    0x71=>s.toggle_theme(), 0x72=>s.toggle_material(), 0x73=>s.toggle_eco(hwnd),
                    0x26=>s.scroll(-1),0x28=>s.scroll(1),0x21=>s.scroll(-page),0x22=>s.scroll(page),
                    0x24=>s.view.offset=0,0x23=>s.scroll(isize::MAX),
                    _=>return false,
                }
                s.invalidate(hwnd); true
            }).unwrap_or(false);
            if handled {0} else {
                // SAFETY: forwarding unhandled message to Win32.
                unsafe { DefWindowProcW(hwnd,msg,wp,lp) }
            }
        }
        WM_CHAR => { with_state(|s| { s.stream_char(wp as u16); s.invalidate(hwnd); }); 0 }
        WM_LBUTTONDOWN => {
            let x=(lp&0xffff) as i16 as i32; let y=((lp>>16)&0xffff) as i16 as i32;
            with_state(|s| { s.click(hwnd,x,y); s.invalidate(hwnd); });
            0
        }
        _ => {
            // SAFETY: forwarding standard unhandled messages.
            unsafe { DefWindowProcW(hwnd,msg,wp,lp) }
        }
    }
}

pub fn self_test()->bool {
    let mut sampler=Sampler::default();
    let Ok(a)=sampler.sample() else { return false; };
    if a.memory.is_none() || !a.processes.iter().any(|r|r.pid==std::process::id()) {return false;}
    std::thread::sleep(std::time::Duration::from_millis(150));
    let Ok(b)=sampler.sample() else {return false;};
    b.cpu.is_some() && b.processes.iter().any(|r|r.pid==std::process::id() && r.working_set.is_some())
}
pub fn run(smoke: bool)->Result<(),()> {
    let class=wide("RWinProcessMonitor");
    let title=wide("RWin — Диспетчер процессов");
    // SAFETY: NULL requests current executable module; cursor resource is standard IDC_ARROW.
    let instance=unsafe {GetModuleHandleW(null())};
    let wc=WindowClass {style:0,proc:Some(window_proc),class_extra:0,window_extra:0,instance,
        icon:null_mut(),
        // SAFETY: standard integer resource IDC_ARROW (32512) with no module.
        cursor:unsafe {LoadCursorW(null_mut(),32512_usize as *const u16)},
        background:null_mut(),menu_name:null(),class_name:class.as_ptr()};
    // SAFETY: class data and NUL-terminated name are valid during RegisterClassW.
    if unsafe {RegisterClassW(&wc)}==0{return Err(());}
    STATE.with(|slot| *slot.borrow_mut()=Some(State::new()));
    // SAFETY: registered class, live UTF-16 window name, top-level standard overlapped window.
    let hwnd=unsafe {CreateWindowExW(0,class.as_ptr(),title.as_ptr(),0x00cf0000,
        i32::MIN,i32::MIN,980,720,null_mut(),null_mut(),instance,null_mut())};
    if hwnd.is_null(){drop(STATE.with(|s|s.borrow_mut().take()));return Err(());}
    // SAFETY: valid HWND on owning thread.
    unsafe {ShowWindow(hwnd,5);UpdateWindow(hwnd);}
    if smoke {
        let painted = with_state(|s| s.frame.is_some() && s.timer_running && !s.snapshot.processes.is_empty()).unwrap_or(false);
        // SAFETY: live test window, no active state borrow.
        unsafe { DestroyWindow(hwnd); }
        drop(STATE.with(|s|s.borrow_mut().take()));
        return if painted { Ok(()) } else { Err(()) };
    }
    // SAFETY: MSG is all integral fields and nullable pointer, zero valid.
    let mut msg:Message=unsafe{std::mem::zeroed()};
    let result=loop {
        // SAFETY: valid writable MSG; thread's queue, no filter.
        let result=unsafe{GetMessageW(&mut msg,null_mut(),0,0)};
        if result<=0{break result;}
        // SAFETY: valid retrieved message, dispatch synchronously.
        unsafe{TranslateMessage(&msg);DispatchMessageW(&msg);}
    };
    drop(STATE.with(|s|s.borrow_mut().take()));
    if result<0 || msg.wparam!=0 {Err(())} else {Ok(())}
}
