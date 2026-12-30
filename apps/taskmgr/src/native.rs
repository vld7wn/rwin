//! Single-window GDI host. No embedded browser, GPU dependency or render thread.
//! Unsafe calls are confined to this ABI boundary.
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use rwin_platform::monitor::benchmark::{Benchmark, Report, self_counters};
use rwin_platform::monitor::{Sampler, Snapshot, process_action_allowed, terminate_selected};
use rwin_ui::{Color, Motion, Quality, Theme, ThemeMode};
use rwin_ui::glass::{GlassFrame, Panel};
use rwin_ui::history::{HISTORY_LEN, History};
use crate::view::{Caption, CAPTION_HEIGHT, CAPTION_BUTTON_WIDTH, Sort, View, caption_button, frame_hit};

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
struct MonitorInfo { size: u32, monitor: Rect, work: Rect, flags: u32 }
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
    fn ScreenToClient(hwnd: Handle, point: *mut Point) -> i32;
    fn IsZoomed(hwnd: Handle) -> i32;
    fn MonitorFromWindow(hwnd: Handle, flags: u32) -> Handle;
    fn GetMonitorInfoW(monitor: Handle, info: *mut MonitorInfo) -> i32;
    fn SetWindowPos(hwnd: Handle, after: Handle, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn SetCapture(hwnd: Handle) -> Handle;
    fn ReleaseCapture() -> i32;
    fn MessageBoxW(hwnd: Handle, text: *const u16, title: *const u16, flags: u32) -> i32;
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
    fn SetBrushOrgEx(dc: Handle, x: i32, y: i32, previous: *mut Point) -> i32;
    fn SetDCPenColor(dc: Handle, color: u32) -> u32;
    fn Polyline(dc: Handle, points: *const Point, count: i32) -> i32;
    fn StretchDIBits(dc: Handle, x: i32, y: i32, dw: i32, dh: i32,
        sx: i32, sy: i32, sw: i32, sh: i32, bits: *const c_void,
        info: *const BitmapInfo, usage: u32, rop: u32) -> i32;
}

const TIMER: usize = 1;
const ROW_HEIGHT: i32 = 29;
const TABLE_Y: i32 = 214;
const HEADER_Y: i32 = 258;
const ROWS_Y: i32 = 288;
const FOOTER: i32 = 55;
const BENCHMARK_DURATION: Duration = Duration::from_secs(60);
const MARGIN: i32 = 16;
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000f;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCHITTEST: u32 = 0x0084;
const WM_ENTERSIZEMOVE: u32 = 0x0231;
const WM_EXITSIZEMOVE: u32 = 0x0232;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_LBUTTONUP: u32 = 0x0202;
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action { Caption(Caption), Terminate, Benchmark }

struct Measurement { started: Instant, duration: Duration, counters: Benchmark }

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
    cpu_history: History,
    memory_history: History,
    resizing: bool,
    maximized: bool,
    pressed: Option<Action>,
    action_status: Option<String>,
    confirming: bool,
    measurement: Option<Measurement>,
    benchmark_report: Option<Report>,
    benchmark_note: Option<String>,
}
impl State {
    fn new() -> Self {
        Self { sampler: Sampler::default(), snapshot: Snapshot::default(), view: View::default(),
            theme: Theme::new(ThemeMode::Dark, Quality::Balanced, Motion::Reduced), frame: None,
            fonts: Fonts::new(), timer_running: false, eco: false, width: 900, height: 640,
            error: None, pending_surrogate: None, wheel_remainder: 0,
            cpu_history: History::default(), memory_history: History::default(),
            resizing: false, maximized: false, pressed: None, action_status: None, confirming: false,
            measurement: None, benchmark_report: None, benchmark_note: None }
    }
    fn visible(&self) -> usize { ((self.height - FOOTER - ROWS_Y).max(0) / ROW_HEIGHT) as usize }
    fn refresh_view(&mut self) {
        let visible = self.visible();
        self.view.rebuild(&self.snapshot.processes, visible);
    }
    fn refresh(&mut self) {
        match self.sampler.sample() {
            Ok(data) => {
                self.cpu_history.push(data.cpu);
                self.memory_history.push(data.memory.and_then(|m| m.percent()));
                self.snapshot = data;
                self.error = None;
            }
            Err(err) => {
                self.sampler.reset();
                self.cpu_history.push(None);
                self.memory_history.push(None);
                self.error = Some(err);
            }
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
    fn benchmark_button(&self) -> Rect {
        Rect::new(self.width-135, self.height-27, self.width-20, self.height-4)
    }
    fn start_benchmark(&mut self, duration: Duration) {
        self.benchmark_report = None;
        self.benchmark_note = None;
        self.action_status = None;
        if !self.timer_running || self.resizing || self.confirming || self.error.is_some() {
            self.benchmark_note = Some("Тест недоступен: опрос приостановлен или завершился ошибкой".into());
            return;
        }
        let started = Instant::now();
        match self_counters().ok().and_then(Benchmark::new) {
            Some(counters) => self.measurement = Some(Measurement { started, duration, counters }),
            None => self.benchmark_note = Some("Не удалось прочитать счётчики RWin".into()),
        }
    }
    fn cancel_benchmark(&mut self, reason: &str) {
        if self.measurement.take().is_some() {
            self.benchmark_note = Some(format!("Тест отменён: {reason}"));
        }
    }
    fn toggle_benchmark(&mut self) {
        if self.measurement.is_some() { self.cancel_benchmark("пользователем"); }
        else { self.start_benchmark(BENCHMARK_DURATION); }
    }
    fn benchmark_tick(&mut self) {
        if self.error.is_some() { self.cancel_benchmark("ошибка опроса"); return; }
        let Some(test) = &mut self.measurement else { return; };
        let elapsed = test.started.elapsed();
        match self_counters().ok().and_then(|sample| test.counters.observe(elapsed, sample)) {
            Some(report) if elapsed >= test.duration => {
                self.benchmark_note = Some(format!("Тест {:.1} с · {} замеров · {} · {}",
                    report.elapsed.as_secs_f64(), report.samples,
                    if self.eco {"Эко"} else {"1 с"}, self.material_name()));
                self.benchmark_report = Some(report);
                self.measurement = None;
            }
            Some(_) => {}
            None => self.cancel_benchmark("счётчики недоступны или изменились"),
        }
    }
    fn material_name(&self) -> &'static str {
        match self.theme.quality { Quality::Solid => "Solid", Quality::Balanced => "Glass", Quality::High => "Crystal" }
    }
    fn toggle_eco(&mut self, hwnd: Handle) {
        self.cancel_benchmark("изменён интервал опроса");
        let was_running = self.timer_running;
        self.stop_timer(hwnd);
        self.eco = !self.eco;
        self.cpu_history.clear();
        self.memory_history.clear();
        if was_running { self.start_timer(hwnd); }
    }
    fn toggle_theme(&mut self) {
        self.cancel_benchmark("изменена тема");
        let mode = if self.theme.mode == ThemeMode::Dark { ThemeMode::Light } else { ThemeMode::Dark };
        self.theme = Theme::new(mode, self.theme.quality, Motion::Reduced);
        self.frame = None;
    }
    fn toggle_material(&mut self) {
        self.cancel_benchmark("изменён материал");
        let quality = match self.theme.quality {
            Quality::Balanced => Quality::High, Quality::High => Quality::Solid, Quality::Solid => Quality::Balanced
        };
        self.theme = Theme::new(self.theme.mode, quality, Motion::Reduced);
        self.frame = None;
    }
    fn panels(&self) -> [Panel; 4] {
        let card_w = (self.width - MARGIN * 4) / 3;
        let card = |i| Panel { x: MARGIN + (card_w + MARGIN) * i, y: 78, width: card_w, height: 124, radius: 22 };
        [card(0), card(1), card(2), Panel { x: MARGIN, y: TABLE_Y, width: self.width - MARGIN * 2,
            height: (self.height - TABLE_Y - FOOTER).max(0), radius: 22 }]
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
    fn can_terminate(&self) -> bool {
        self.error.is_none() && !self.confirming && self.view.selected_row(&self.snapshot.processes)
            .and_then(|row| row.key.map(|key| process_action_allowed(key, &row.name, std::process::id())))
            .unwrap_or(false)
    }
    fn hit_action(&self, x: i32, y: i32) -> Option<Action> {
        if let Some(button) = caption_button(self.width,x,y) { return Some(Action::Caption(button)); }
        let r = self.benchmark_button();
        if self.timer_running && (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y) {
            return Some(Action::Benchmark);
        }
        if (self.width-168..self.width-28).contains(&x) && (TABLE_Y+7..HEADER_Y-4).contains(&y)
            && self.can_terminate() { return Some(Action::Terminate); }
        None
    }
    fn click(&mut self, hwnd: Handle, x: i32, y: i32) {
        if (CAPTION_HEIGHT..74).contains(&y) {
            let right = self.width - MARGIN;
            if x >= right - 90 { self.toggle_eco(hwnd); }
            else if x >= right - 184 { self.toggle_material(); }
            else if x >= right - 270 { self.toggle_theme(); }
        } else if (HEADER_Y..ROWS_Y).contains(&y) {
            let columns = self.columns();
            for (i, sort) in [Sort::Name, Sort::Pid, Sort::Cpu, Sort::Memory, Sort::Threads].into_iter().enumerate() {
                if (columns[i]..columns[i+1]).contains(&x) { self.view.choose_sort(sort); self.refresh_view(); break; }
            }
        } else if (ROWS_Y..self.height-FOOTER).contains(&y) && (MARGIN..self.width-MARGIN).contains(&x) {
            self.view.select_line(((y-ROWS_Y)/ROW_HEIGHT) as usize,&self.snapshot.processes);
            self.action_status = None;
        }
    }
    fn paint(&mut self, dc: Handle, w: i32, h: i32) {
        if w <= 0 || h <= 0 { return; }
        if self.width != w || self.height != h { self.cancel_benchmark("изменён размер окна"); self.width = w; self.height = h; self.refresh_view(); }
        let panels = self.panels();
        if self.frame.is_none() || (!self.resizing && self.frame.as_ref().is_some_and(|(a,b,_)| *a != w || *b != h)) {
            self.frame = Some((w,h,GlassFrame::render(w as u32,h as u32,&panels,self.theme)));
        }
        let palette = self.theme.palette;
        if let Some((_,_,frame)) = &self.frame {
            let info = BitmapInfo { header: BitmapHeader { size: size_of::<BitmapHeader>() as u32,
                width: frame.width as i32, height: -(frame.height as i32), planes: 1, bit_count: 32, compression: 0,
                size_image: 0, xppm: 0, yppm: 0, colors_used: 0, colors_important: 0 }, colors: [0] };
            // SAFETY: DC is valid inside BeginPaint; top-down 32-bit DIB has exactly width*height pixels.
            // HALFTONE smooths edges without allocating a permanent full-size image.
            // Solid and an active resize use the cheaper stretch mode.
            unsafe {
                let smooth = !self.resizing && self.theme.quality != Quality::Solid;
                SetStretchBltMode(dc, if smooth {4} else {3});
                if smooth { SetBrushOrgEx(dc,0,0,null_mut()); }
                StretchDIBits(dc, 0, 0, w, h, 0, 0, frame.width as i32, frame.height as i32,
                    frame.pixels.as_ptr().cast(), &info, 0, 0x00cc0020);
            }
        }
        let large = &self.fonts.large;
        let normal = &self.fonts.normal;
        let bold = &self.fonts.bold;
        text(dc,Rect::new(22,5,w-140,CAPTION_HEIGHT),"RWin  /  Диспетчер задач",bold,palette.text,false);
        for (i, (button, glyph)) in [(Caption::Close,"×"),(Caption::Maximize,if self.maximized {"❐"} else {"□"}),(Caption::Minimize,"−")].into_iter().enumerate() {
            let x = w - (i as i32+1)*CAPTION_BUTTON_WIDTH;
            if self.pressed == Some(Action::Caption(button)) {
                fill(dc, Rect::new(x+3,4,x+CAPTION_BUTTON_WIDTH-3,CAPTION_HEIGHT-3),palette.border);
            }
            text_center(dc,Rect::new(x,3,x+CAPTION_BUTTON_WIDTH,CAPTION_HEIGHT),glyph,large,palette.text);
        }
        let right = w-MARGIN;
        text(dc, Rect::new(22,CAPTION_HEIGHT,w-290,74), "Процессы", large, palette.text, false);
        text(dc,Rect::new(right-270,CAPTION_HEIGHT,right-184,74),"Тема F2",normal,palette.secondary_text,true);
        let material = format!("{} F3", self.material_name());
        text(dc,Rect::new(right-184,CAPTION_HEIGHT,right-90,74),&material,normal,palette.secondary_text,true);
        text(dc,Rect::new(right-90,CAPTION_HEIGHT,right,74),if self.eco {"Эко 3с F4"} else {"1с F4"},normal,palette.accent,true);
        let cpu = self.snapshot.cpu.map_or("—".into(), |v| format!("{v:.1}%"));
        let mem = self.snapshot.memory.map_or("—".into(), |m| format!("{:.1} / {:.1} ГиБ", m.used() as f64/1073741824.0, m.total as f64/1073741824.0));
        let count = self.snapshot.processes.len().to_string();
        for (i,(label,value)) in [("ЦП",cpu),("Память",mem),("Процессы",count)].into_iter().enumerate() {
            let p = panels[i];
            text(dc, Rect::new(p.x+14,p.y+5,p.x+p.width-12,p.y+29),label,normal,palette.secondary_text,false);
            text(dc, Rect::new(p.x+14,p.y+28,p.x+p.width-12,p.y+71),&value,large,palette.text,false);
            let graph_rect = Rect::new(p.x+14,p.y+75,p.x+p.width-14,p.y+111);
            if i==0 { graph(dc,graph_rect,&self.cpu_history,palette.accent,palette.border); }
            else if i==1 { graph(dc,graph_rect,&self.memory_history,palette.accent,palette.border); }
            else {
                let threads: u64 = self.snapshot.processes.iter().map(|p|u64::from(p.threads)).sum();
                text(dc,graph_rect,&format!("{threads} потоков"),normal,palette.secondary_text,false);
            }
        }
        let filter = if self.view.query.is_empty() { "Фильтр: начните печатать имя или PID".into() }
            else { format!("Фильтр: {}   (Esc — очистить)", self.view.query) };
        text(dc, Rect::new(28,TABLE_Y+5,w-260,HEADER_Y),&filter,normal,palette.text,false);
        text(dc, Rect::new(w-255,TABLE_Y+5,w-182,HEADER_Y),&format!("{} / {}",self.view.indices.len(),self.snapshot.processes.len()),normal,palette.secondary_text,true);
        let action_rect=Rect::new(w-168,TABLE_Y+7,w-28,HEADER_Y-4);
        let eligible=self.can_terminate();
        if eligible { fill(dc,action_rect,if self.pressed==Some(Action::Terminate) {palette.border} else {palette.accent}); }
        text_center(dc,action_rect,"Завершить",bold,if eligible {palette.on_accent} else {palette.secondary_text});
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
            let selected=row.key.is_some() && self.view.selected==row.key;
            if selected {
                fill(dc,Rect::new(MARGIN+8,y,w-MARGIN-10,y+ROW_HEIGHT),palette.border);
                fill(dc,Rect::new(MARGIN+8,y,MARGIN+11,y+ROW_HEIGHT),palette.accent);
            }
            let values = [&row.name, &row.pid.to_string(),
                &row.cpu.map_or("—".into(),|v|format!("{v:.1}")),
                &row.working_set.map_or("—".into(),|v|format!("{:.1}",v as f64/1048576.0)),
                &row.threads.to_string()];
            for (i,value) in values.into_iter().enumerate() {
                text(dc,Rect::new(columns[i]+3,y,columns[i+1]-5,y+ROW_HEIGHT),value,normal,
                    if selected || i==0 {palette.text} else {palette.secondary_text},i!=0);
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
            else if !self.timer_running {"Опрос приостановлен"}
            else if let Some(status)=&self.action_status {status}
            else if let Some(note)=&self.benchmark_note {note}
            else {"Delete — завершение с подтверждением"};
        let own = self.snapshot.processes.iter().find(|r| r.pid == std::process::id());
        let own_mem = own.and_then(|r| r.working_set).map_or("—".into(),|v|format!("{:.1} МиБ",v as f64/1048576.0));
        let own_cpu = own.and_then(|r| r.cpu).map_or("—".into(),|v|format!("{v:.1}%"));
        text(dc,Rect::new(20,h-FOOTER,w-230,h-28),footer,normal,palette.secondary_text,false);
        text(dc,Rect::new(w-230,h-FOOTER,w-20,h-28),&format!("RWin: {own_mem} · {own_cpu}"),normal,palette.accent,true);
        const MIB: f64 = 1048576.0;
        let status = if let Some(test) = &self.measurement {
            format!("Замер: {} / {} с · сохраняйте текущий режим",
                test.started.elapsed().as_secs().min(test.duration.as_secs()), test.duration.as_secs())
        } else if let Some(r) = self.benchmark_report {
            // CPU is normalized across logical processors. Memory mean/max are sampled.
            format!("ЦП {:.3}% · RAM ср/макс {:.2}/{:.2} · Private {:.2}/{:.2} МиБ",
                r.average_cpu, r.average_working_set/MIB, r.max_working_set as f64/MIB,
                r.average_private_bytes/MIB, r.max_private_bytes as f64/MIB)
        } else { "Минутный замер ЦП, RAM и private bytes".into() };
        let button = self.benchmark_button();
        text(dc,Rect::new(20,h-28,button.left-6,h),&status,normal,palette.text,false);
        fill(dc,button,if self.pressed==Some(Action::Benchmark) {palette.border} else {palette.solid_surface});
        text_center(dc,button,if self.measurement.is_some() {"Стоп F5"} else {"Тест F5"},bold,palette.accent);
    }
}
fn text(dc: Handle, bounds: Rect, value: &str, font: &Font, color: Color, right: bool) {
    draw_text(dc,bounds,value,font,color,if right {2} else {0});
}
fn text_center(dc: Handle,bounds: Rect,value:&str,font:&Font,color:Color) {
    draw_text(dc,bounds,value,font,color,1);
}
fn draw_text(dc: Handle, mut bounds: Rect, value: &str, font: &Font, color: Color, align: u32) {
    if bounds.right<=bounds.left || bounds.bottom<=bounds.top { return; }
    let text = wide(value);
    // SAFETY: live DC and font; UTF-16 buffer and RECT remain valid for synchronous calls.
    // Restore previous selected font to preserve GDI ownership.
    unsafe {
        let chosen = if font.0.is_null() { GetStockObject(17) } else { font.0 };
        let old = SelectObject(dc, chosen);
        SetTextColor(dc,rgb(color));
        SetBkMode(dc,1);
        DrawTextW(dc,text.as_ptr(),(text.len()-1) as i32,&mut bounds,0x20|0x4|0x8000|0x800|align);
        if !old.is_null() { SelectObject(dc,old); }
    }
}
fn fill(dc: Handle, bounds: Rect, color: Color) {
    // SAFETY: DC and RECT valid; DC_BRUSH is a shared stock object, not owned.
    unsafe { SetDCBrushColor(dc,rgb(color)); FillRect(dc,&bounds,GetStockObject(18)); }
}

fn graph(dc:Handle,bounds:Rect,history:&History,color:Color,grid:Color) {
    if bounds.right<=bounds.left || bounds.bottom<=bounds.top {return;}
    let mut points=[Point::default();HISTORY_LEN];
    let mut used=0;
    let width=bounds.right-bounds.left-1;
    let height=bounds.bottom-bounds.top-1;
    fill(dc,Rect::new(bounds.left,bounds.bottom-1,bounds.right,bounds.bottom),grid);
    // SAFETY: shared stock pen is not owned; all point slices are bounded and
    // valid for synchronous Polyline, and the previous pen is restored.
    unsafe {
        let previous=SelectObject(dc,GetStockObject(19));
        SetDCPenColor(dc,rgb(color));
        for (slot,value) in history.iter() {
            if let Some(v)=value {
                points[used]=Point{x:bounds.left+width*slot as i32/(HISTORY_LEN as i32-1),
                    y:bounds.bottom-1-(height as f32*v/100.0).round() as i32};
                used+=1;
            } else {
                if used>1 {Polyline(dc,points.as_ptr(),used as i32);}
                used=0;
            }
        }
        if used>1 {Polyline(dc,points.as_ptr(),used as i32);}
        if !previous.is_null(){SelectObject(dc,previous);}
    }
}

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

fn with_state<R>(f: impl FnOnce(&mut State)->R) -> Option<R> {
    STATE.with(|slot| slot.try_borrow_mut().ok().and_then(|mut slot| slot.as_mut().map(f)))
}
fn confirm_termination(hwnd: Handle) {
    let candidate = with_state(|s| {
        if !s.can_terminate() {return None;}
        let row=s.view.selected_row(&s.snapshot.processes)?;
        let result=Some((row.key?,row.name.clone()));
        s.cancel_benchmark("запрошено завершение процесса");
        s.confirming=true;
        result
    }).flatten();
    let Some((key,name))=candidate else {return;};
    let message=wide(&format!("Принудительно завершить {name} (PID {})?\n\nНесохранённые данные могут быть потеряны. Продолжить?",key.pid));
    let title=wide("RWin — Подтверждение завершения");
    // SAFETY: modal dialog belongs to the live window; buffers are NUL-terminated.
    // No RefCell borrow is held while its nested message loop runs. Default is No.
    let answer=unsafe{MessageBoxW(hwnd,message.as_ptr(),title.as_ptr(),0x4|0x30|0x100)};
    let status=if answer==6 {
        match terminate_selected(key,&name) {
            Ok(())=>Some(format!("Запрошено завершение PID {}",key.pid)),
            Err(err)=>Some(format!("Отказ: {err}")),
        }
    } else {None};
    with_state(|s|{
        s.confirming=false;
        if let Some(status)=status {s.action_status=Some(status);s.refresh();}
        s.invalidate(hwnd);
    });
}
fn perform_action(hwnd:Handle,action:Action) {
    match action {
        Action::Terminate=>confirm_termination(hwnd),
        Action::Benchmark=>{with_state(|s|{s.toggle_benchmark();s.invalidate(hwnd);});}
        Action::Caption(button)=>{
            // SAFETY: valid owning window, no active state borrow; standard
            // ShowWindow commands and DestroyWindow may dispatch messages.
            unsafe {
                match button {
                    Caption::Minimize=>{ShowWindow(hwnd,6);}
                    Caption::Maximize=>{ShowWindow(hwnd,if IsZoomed(hwnd)!=0 {9} else {3});}
                    Caption::Close=>{DestroyWindow(hwnd);}
                }
            }
        }
    }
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
            let mut monitor_info=MonitorInfo{size:size_of::<MonitorInfo>() as u32,monitor:Rect::default(),work:Rect::default(),flags:0};
            // SAFETY: live window, nearest monitor, and initialized ABI output.
            let ok=unsafe {GetMonitorInfoW(MonitorFromWindow(hwnd,2),&mut monitor_info)!=0};
            if ok {
                let m=monitor_info.monitor;let a=monitor_info.work;
                info.max_position=Point{x:a.left-m.left,y:a.top-m.top};
                info.max_size=Point{x:a.right-a.left,y:a.bottom-a.top};
            }
            0
        }
        WM_NCCALCSIZE => 0,
        WM_NCHITTEST => {
            let mut p=Point{x:(lp&0xffff) as i16 as i32,y:((lp>>16)&0xffff) as i16 as i32};
            let mut rect=Rect::default();
            // SAFETY: live window and valid output coordinates; signed screen
            // coordinates are translated to client coordinates.
            let ok=unsafe {ScreenToClient(hwnd,&mut p)!=0 && GetClientRect(hwnd,&mut rect)!=0};
            if ok {
                // SAFETY: live window.
                frame_hit(rect.right,rect.bottom,p.x,p.y,unsafe{IsZoomed(hwnd)!=0})
            } else {
                // SAFETY: forward unhandled message to standard dispatcher.
                unsafe{DefWindowProcW(hwnd,msg,wp,lp)}
            }
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            with_state(|s| {
                if wp==1 {
                    s.cancel_benchmark("окно свёрнуто");
                    s.stop_timer(hwnd);
                    s.sampler.reset();
                    s.cpu_history.clear();
                    s.memory_history.clear();
                } else {
                    if s.maximized != (wp==2) {s.cancel_benchmark("изменён размер окна");}
                    s.maximized=wp==2;
                    if !s.timer_running && !s.resizing { s.refresh(); s.start_timer(hwnd); }
                    s.invalidate(hwnd);
                }
            });
            0
        }
        WM_ENTERSIZEMOVE => {
            with_state(|s|{s.cancel_benchmark("перемещение или изменение размера окна");s.resizing=true;s.stop_timer(hwnd);});
            0
        }
        WM_EXITSIZEMOVE => {
            with_state(|s|{s.resizing=false;s.frame=None;s.sampler.reset();s.cpu_history.clear();s.memory_history.clear();
                s.refresh();s.start_timer(hwnd);s.invalidate(hwnd);});
            0
        }
        WM_TIMER if wp==TIMER => { with_state(|s| { if s.timer_running { s.refresh(); s.benchmark_tick(); s.invalidate(hwnd); } }); 0 }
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
            if wp==0x2e {
                if lp&(1<<30)==0 {confirm_termination(hwnd);}
                return 0;
            }
            let handled=with_state(|s| {
                let page=s.visible().max(1) as isize;
                match wp {
                    0x71=>s.toggle_theme(), 0x72=>s.toggle_material(), 0x73=>s.toggle_eco(hwnd),
                    0x74=>{if lp&(1<<30)==0 {s.toggle_benchmark();}},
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
            let captured=with_state(|s| {
                s.pressed=s.hit_action(x,y);
                if s.pressed.is_none(){s.click(hwnd,x,y);}
                s.invalidate(hwnd);
                s.pressed.is_some()
            }).unwrap_or(false);
            if captured {
                // SAFETY: live owning window; button release is tracked even outside it.
                unsafe{SetCapture(hwnd);}
            }
            0
        }
        WM_LBUTTONUP => {
            let x=(lp&0xffff) as i16 as i32;let y=((lp>>16)&0xffff) as i16 as i32;
            let (had,action)=with_state(|s|{
                let pressed=s.pressed.take();
                let action=pressed.filter(|a|Some(*a)==s.hit_action(x,y));
                s.invalidate(hwnd);
                (pressed.is_some(),action)
            }).unwrap_or((false,None));
            if had {
                // SAFETY: this UI thread owns the capture set during button press.
                unsafe{ReleaseCapture();}
            }
            if let Some(action)=action {perform_action(hwnd,action);}
            0
        }
        WM_CAPTURECHANGED => {with_state(|s|{s.pressed=None;s.invalidate(hwnd);});0}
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
pub fn run(smoke: bool, benchmark_smoke: bool)->Result<(),()> {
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
    unsafe {
        // Recalculate the non-client area without moving or resizing the window.
        SetWindowPos(hwnd,null_mut(),0,0,0,0,0x1|0x2|0x4|0x10|0x20);
        ShowWindow(hwnd,5);
        UpdateWindow(hwnd);
    }
    if smoke {
        let painted = with_state(|s| s.frame.is_some() && s.timer_running && !s.snapshot.processes.is_empty()).unwrap_or(false);
        // SAFETY: live test window, no active state borrow.
        unsafe { DestroyWindow(hwnd); }
        drop(STATE.with(|s|s.borrow_mut().take()));
        return if painted { Ok(()) } else { Err(()) };
    }
    if benchmark_smoke {
        with_state(|s| s.start_benchmark(Duration::from_secs(10)));
    }
    let mut benchmark_passed = false;
    // SAFETY: MSG is all integral fields and nullable pointer, zero valid.
    let mut msg:Message=unsafe{std::mem::zeroed()};
    let result=loop {
        // SAFETY: valid writable MSG; thread's queue, no filter.
        let result=unsafe{GetMessageW(&mut msg,null_mut(),0,0)};
        if result<=0{break result;}
        // SAFETY: valid retrieved message, dispatch synchronously.
        unsafe{TranslateMessage(&msg);DispatchMessageW(&msg);}
        if benchmark_smoke {
            let finished = with_state(|s| {
                if s.measurement.is_some() { None }
                else { Some(s.benchmark_report.is_some_and(|r| r.elapsed >= Duration::from_secs(10)
                    && r.samples >= 2 && r.average_working_set > 0.0 && r.average_cpu.is_finite()
                    && r.average_private_bytes > 0.0)) }
            }).flatten();
            if let Some(passed) = finished {
                benchmark_passed = passed;
                // SAFETY: live test window, state borrow released.
                unsafe { DestroyWindow(hwnd); }
                break 0;
            }
        }
    };
    drop(STATE.with(|s|s.borrow_mut().take()));
    if result<0 || (benchmark_smoke && !benchmark_passed) || (!benchmark_smoke && msg.wparam!=0) {Err(())} else {Ok(())}
}
