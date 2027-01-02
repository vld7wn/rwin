//! Single-window native host. No embedded browser, capture or render thread.
//! Unsafe calls are confined to this ABI boundary.
use std::cell::{Cell,RefCell};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use std::sync::{Arc,atomic::{AtomicUsize,AtomicBool,Ordering}};
use rwin_platform::monitor::benchmark::{Benchmark, Report, self_counters};
use rwin_platform::monitor::{Sampler, Snapshot, ProcessKey, process_action_allowed, selected_image_path, terminate_selected};
use rwin_platform::monitor::signatures::{SignatureMonitor,Notify};
use rwin_ui::{Color, Motion, Quality, Theme, ThemeMode};
use rwin_ui::glass::{GlassFrame, Panel};
use rwin_ui::history::{HISTORY_LEN, History};
mod glass_host;
mod metadata;
mod process_menu;
use glass_host::{Canvas,Surface};
use crate::view::{PollRate,ProcessMode,Tab,Caption, CAPTION_HEIGHT, CAPTION_BUTTON_WIDTH, Sort, View, display_name, caption_button, frame_hit};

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
    fn GetDC(hwnd:Handle)->Handle;
    fn ReleaseDC(hwnd:Handle,dc:Handle)->i32;
    fn BeginPaint(hwnd: Handle, paint: *mut Paint) -> Handle;
    fn EndPaint(hwnd: Handle, paint: *const Paint) -> i32;
    fn InvalidateRect(hwnd: Handle, rect: *const Rect, erase: i32) -> i32;
    fn PostMessageW(hwnd:Handle,message:u32,wp:Wparam,lp:Lparam)->i32;
    fn SetTimer(hwnd: Handle, id: usize, milliseconds: u32, proc: Handle) -> usize;
    fn KillTimer(hwnd: Handle, id: usize) -> i32;
    fn DrawTextW(dc: Handle, text: *const u16, count: i32, rect: *mut Rect, format: u32) -> i32;
    fn FillRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
    fn ScreenToClient(hwnd: Handle, point: *mut Point) -> i32;
    fn ClientToScreen(hwnd: Handle, point: *mut Point) -> i32;
    fn IsZoomed(hwnd: Handle) -> i32;
    fn IsIconic(hwnd:Handle)->i32;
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
const SIGNATURE_ROW_HEIGHT:i32=37;
const WM_DWMCOMPOSITIONCHANGED:u32=0x031e;
const WM_SETTINGCHANGE:u32=0x001a;
const WM_THEMECHANGED:u32=0x031a;
const FOOTER: i32 = 55;
const BENCHMARK_DURATION: Duration = Duration::from_secs(60);
const MARGIN: i32 = 16;
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000f;
const WM_CLEAR_PAINT:u32=0x8001;
const WM_ENRICHMENT:u32=0x8002;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCHITTEST: u32 = 0x0084;
const WM_ENTERSIZEMOVE: u32 = 0x0231;
const WM_EXITSIZEMOVE: u32 = 0x0232;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_CONTEXTMENU: u32 = 0x007b;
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
        Self(unsafe { CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr()) })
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
struct Fonts { normal: Font, bold: Font, large: Font, small:Font }
impl Fonts {
    fn new() -> Self { Self { normal: Font::new(15, 400), bold: Font::new(15, 600), large: Font::new(27, 600), small:Font::new(12,400) } }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action { Caption(Caption), Terminate, Benchmark }

/// One coalesced completion message for both asynchronous workers. No
/// heap-owned message payload, timer, or synchronous cross-thread call.
#[derive(Default)]
struct WorkerWake { hwnd:AtomicUsize, queued:AtomicBool }
impl WorkerWake {
    fn notifier(self:&Arc<Self>)->Notify {
        let wake=Arc::clone(self);
        Arc::new(move||{
            let hwnd=wake.hwnd.load(Ordering::Acquire);
            if hwnd!=0 && !wake.queued.swap(true,Ordering::AcqRel) {
                // SAFETY: HWND token belongs to this single-window instance;
                // posting carries no pointer payload and never blocks on the UI.
                if unsafe{PostMessageW(hwnd as Handle,WM_ENRICHMENT,0,0)}==0 {
                    wake.queued.store(false,Ordering::Release);
                }
            }
        })
    }
}
struct Measurement { started: Instant, duration: Duration, counters: Benchmark }

struct State {
    sampler: Sampler,
    signatures:SignatureMonitor,
    metadata:metadata::Metadata,
    wake:Arc<WorkerWake>,
    show_signatures:bool,
    snapshot: Snapshot,
    view: View,
    tab: Tab,
    process_mode: ProcessMode,
    acrylic: bool,
    clear: bool,
    prefer_blur: bool,
    presented: bool,
    clear_pending: Cell<bool>,
    surface: Option<Surface>,
    theme: Theme,
    frame: Option<(i32, i32, GlassFrame)>,
    fonts: Fonts,
    timer_running: bool,
    poll_rate: PollRate,
    last_history:Option<Instant>,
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
    menu_active: bool,
    measurement: Option<Measurement>,
    benchmark_report: Option<Report>,
    benchmark_note: Option<String>,
}
impl State {
    fn new() -> Self {
        Self { sampler: Sampler::default(), signatures:SignatureMonitor::default(),metadata:metadata::Metadata::default(),wake:Arc::new(WorkerWake::default()), show_signatures:true, snapshot: Snapshot::default(), view: View::default(),tab:Tab::Processes,process_mode:ProcessMode::Overview,acrylic:false,clear:false,prefer_blur:false,presented:false,clear_pending:Cell::new(false),surface:None,
            theme: Theme::new(ThemeMode::Dark, Quality::Balanced, Motion::Reduced), frame: None,
            fonts: Fonts::new(), timer_running: false, poll_rate:PollRate::default(),last_history:None, width: 900, height: 640,
            error: None, pending_surrogate: None, wheel_remainder: 0,
            cpu_history: History::default(), memory_history: History::default(),
            resizing: false, maximized: false, pressed: None, action_status: None, confirming: false, menu_active: false,
            measurement: None, benchmark_report: None, benchmark_note: None }
    }
    fn table_y(&self)->i32 {if self.tab==Tab::Details {80} else {214}}
    fn header_y(&self)->i32 {self.table_y()+44}
    fn rows_y(&self)->i32 {self.header_y()+30}
    fn row_height(&self)->i32 {if self.show_signatures {SIGNATURE_ROW_HEIGHT}else{ROW_HEIGHT}}
    fn visible(&self) -> usize { ((self.height - FOOTER - self.rows_y()).max(0) / self.row_height()) as usize }
    fn toggle_signatures(&mut self){
        self.cancel_benchmark("изменён режим проверки подлинности");
        self.show_signatures = !self.show_signatures;
        self.refresh_view();
        self.enrich();
    }
    fn configure_glass(&mut self,hwnd:Handle) {
        let requested=self.theme.quality!=Quality::Solid;
        self.acrylic=false;
        if !requested || self.prefer_blur {glass_host::set_layered(hwnd,false);}
        self.acrylic=glass_host::configure(hwnd,self.theme.mode,requested && self.prefer_blur);
        self.clear=requested && !self.acrylic && glass_host::set_layered(hwnd,true);
        self.frame=None;
        self.surface=None;
        self.presented=false;
    }
    fn backend_name(&self)->&'static str {
        if self.clear {"Clear"} else if self.acrylic {"DWM"} else {"Solid"}
    }
    fn toggle_blur(&mut self,hwnd:Handle) {
        self.cancel_benchmark("изменён графический режим");
        self.prefer_blur = !self.prefer_blur;
        self.configure_glass(hwnd);
    }
    fn choose_tab(&mut self,tab:Tab) {
        if self.tab==tab{return;}
        self.cancel_benchmark("изменён раздел");
        self.tab=tab;
        self.frame=None;
        self.view.offset=0;
        self.view.selected=None;
        self.action_status=None;
        if tab.is_list() && !tab.accepts_sort(self.view.sort) {self.view.sort=Sort::Memory;self.view.descending=true;}
        self.refresh();
    }
    fn application_groups(&self)->bool {self.tab==Tab::Processes && matches!(self.process_mode,ProcessMode::Overview|ProcessMode::Applications)}
    fn overview(&self)->bool {self.tab==Tab::Processes && self.process_mode==ProcessMode::Overview}
    fn refresh_view(&mut self) {
        if !self.tab.is_list(){return;}
        let visible = self.visible();
        let mode=if self.tab==Tab::Processes {self.process_mode} else {ProcessMode::List};
        match mode {
            ProcessMode::Overview=>self.view.rebuild_sections(&self.snapshot.processes,visible),
            ProcessMode::List=>self.view.rebuild(&self.snapshot.processes,visible),
            ProcessMode::Tree=>self.view.rebuild_tree(&self.snapshot.processes,visible),
            ProcessMode::Applications=>self.view.rebuild_groups(&self.snapshot.processes,visible),
        }
    }
    fn toggle_process_mode(&mut self) {
        if self.tab!=Tab::Processes {return;}
        self.cancel_benchmark("Изменено представление процессов");
        self.process_mode=self.process_mode.next();
        self.view.offset=0;
        self.view.selected=None;
        self.action_status=None;
        if !self.overview() && matches!(self.view.sort,Sort::Io|Sort::Windows){self.view.sort=Sort::Memory;self.view.descending=true;}
        self.refresh();
    }
    fn tree_control(&self)->Rect {
        Rect::new(self.width-420,self.table_y()+7,self.width-265,self.header_y()-4)
    }
    fn bind_workers(&mut self,hwnd:Handle){
        self.wake.hwnd.store(hwnd as usize,Ordering::Release);
        let notify=self.wake.notifier();
        self.signatures.set_notify(notify.clone());
        self.metadata.set_notify(notify);
    }
    fn clear_history(&mut self){
        self.cpu_history.clear();self.memory_history.clear();self.last_history=None;
    }
    fn history_tick(&mut self,cpu:Option<f64>,memory:Option<f64>){
        let now=Instant::now();
        if self.last_history.is_none_or(|last|now.duration_since(last)>=Duration::from_millis(self.poll_rate.history_ms())){
            self.cpu_history.push(cpu);self.memory_history.push(memory);self.last_history=Some(now);
        }
    }
    fn refresh(&mut self) {
        let images=self.application_groups();
        let overview=self.overview();
        self.metadata.poll();
        match self.sampler.sample_with_options(images,overview) {
            Ok(mut data) => {
                if overview {self.metadata.apply(&mut data.processes);}
                self.history_tick(data.cpu,data.memory.and_then(|m|m.percent()));
                self.snapshot = data;
                self.error = None;
            }
            Err(err) => {
                self.sampler.reset();
                self.history_tick(None,None);
                self.error = Some(err);
            }
        }
        self.refresh_view();
        self.enrich();
    }
    /// Drain ready results and schedule the next visible job immediately,
    /// without re-sampling processes or waiting for the resource timer.
    fn enrich(&mut self)->bool {
        let active=self.timer_running && !self.resizing && self.error.is_none();
        let mut changed=false;
        if self.metadata.poll() && self.overview(){
            self.metadata.apply(&mut self.snapshot.processes);
            self.refresh_view();
            changed=true;
        }
        if active && self.overview(){
            self.metadata.request(self.view.indices.iter().enumerate().skip(self.view.offset).take(self.visible())
                .filter(|(pos,_)|self.view.section_row(*pos).is_none())
                .filter_map(|(_,index)|self.snapshot.processes[*index].image.as_ref()));
        }
        let count=if active && self.show_signatures && self.tab.is_list(){self.visible()}else{0};
        let visible=self.view.indices.iter().enumerate().skip(self.view.offset).take(count)
            .filter(|(pos,_)|!self.view.synthetic(*pos))
            .filter_map(|(_,index)|self.snapshot.processes[*index].key);
        changed|=self.signatures.tick(&self.snapshot,visible);
        changed
    }
    fn invalidate(&self, hwnd: Handle) {
        // A layered window owns its presentation: do not rely on Windows
        // generating WM_PAINT for a window without a redirection bitmap.
        if self.clear {
            if !self.clear_pending.replace(true) {
                // SAFETY: a private message, no pointers or cross-thread data.
                if unsafe{PostMessageW(hwnd,WM_CLEAR_PAINT,0,0)}==0 {self.clear_pending.set(false);}
            }
        } else {
            // SAFETY: valid window on owning UI thread; no background erase.
            unsafe {InvalidateRect(hwnd,null(),0);}
        }
    }
    fn start_timer(&mut self, hwnd: Handle) {
        if !self.timer_running {
            // SAFETY: window is on its owning thread; NULL callback posts WM_TIMER.
            self.timer_running = unsafe { SetTimer(hwnd, TIMER, self.poll_rate.interval_ms(), null_mut()) != 0 };
            self.enrich();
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
                self.benchmark_note = Some(format!("Тест {:.1} с · {} · {} · {}/{} · {}",
                    report.elapsed.as_secs_f64(), report.samples,
                    self.poll_rate.label(), self.material_name(),
                    self.backend_name(),if self.tab==Tab::Processes {self.process_mode.label()} else {self.tab.label()}));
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
    fn toggle_poll_rate(&mut self, hwnd: Handle) {
        self.cancel_benchmark("изменён интервал опроса");
        let was_running = self.timer_running;
        self.stop_timer(hwnd);
        self.poll_rate=self.poll_rate.next();
        self.clear_history();
        if was_running { self.start_timer(hwnd); }
    }
    fn toggle_theme(&mut self,hwnd:Handle) {
        self.cancel_benchmark("изменена тема");
        let mode = if self.theme.mode == ThemeMode::Dark { ThemeMode::Light } else { ThemeMode::Dark };
        self.theme = Theme::new(mode, self.theme.quality, Motion::Reduced);
        self.configure_glass(hwnd);
    }
    fn toggle_material(&mut self,hwnd:Handle) {
        self.cancel_benchmark("изменён материал");
        let quality = match self.theme.quality {
            Quality::Balanced => Quality::High, Quality::High => Quality::Solid, Quality::Solid => Quality::Balanced
        };
        self.theme = Theme::new(self.theme.mode, quality, Motion::Reduced);
        self.configure_glass(hwnd);
    }
    fn panels(&self) -> [Panel; 4] {
        let p=|x,y,width,height|Panel{x,y,width,height,radius:12};
        let empty=p(0,0,0,0);
        match self.tab {
            Tab::Processes=>{
                let card_w = (self.width - MARGIN * 4) / 3;
                let card = |i| p(MARGIN+(card_w+MARGIN)*i,78,card_w,124);
                [card(0),card(1),card(2),p(MARGIN,self.table_y(),self.width-MARGIN*2,(self.height-self.table_y()-FOOTER).max(0))]
            }
            Tab::Details=>[p(MARGIN,self.table_y(),self.width-MARGIN*2,(self.height-self.table_y()-FOOTER).max(0)),empty,empty,empty],
            Tab::Performance=>{
                let half=(self.width-3*MARGIN)/2;
                let bottom=self.height-FOOTER-84;
                [p(MARGIN,78,half,(bottom-78-MARGIN).max(0)),
                    p(MARGIN*2+half,78,self.width-MARGIN*3-half,(bottom-78-MARGIN).max(0)),
                    p(MARGIN,bottom,self.width-MARGIN*2,84),empty]
            }
        }
    }
    fn column_specs(&self)->&'static [(&'static str,Sort)] {
        if self.tab==Tab::Details {
            &[("Имя",Sort::Name),("PID",Sort::Pid),("PPID",Sort::Parent),("ЦП, %",Sort::Cpu),
                ("ЦП, с",Sort::CpuTime),("RAM, МиБ",Sort::Memory),("Private, МиБ",Sort::Private),("Потоки",Sort::Threads)]
        } else if self.overview(){
            &[("Приложение / процесс",Sort::Name),("PID",Sort::Pid),("Окна",Sort::Windows),("ЦП, %",Sort::Cpu),("RAM, МиБ",Sort::Memory),("В/В, МиБ/с",Sort::Io),("Потоки",Sort::Threads)]
        } else {
            &[("Имя процесса",Sort::Name),("PID",Sort::Pid),("ЦП, %",Sort::Cpu),("Память, МиБ",Sort::Memory),("Потоки",Sort::Threads)]
        }
    }
    fn columns(&self) -> [i32; 9] {
        let left=MARGIN+12;let avail=(self.width-MARGIN-18-left).max(10);
        let perc:&[i32]=if self.tab==Tab::Details {&[0,25,32,39,48,60,74,90,100]} else if self.overview(){&[0,36,45,54,64,76,90,100]}else {&[0,43,55,69,87,100]};
        let mut edges=[left;9];
        for (i,p) in perc.iter().enumerate(){edges[i]=left+avail*p/100;}
        edges
    }
    fn scroll(&mut self, delta: isize) {
        if self.tab.is_list() {let visible = self.visible();
        self.view.scroll(delta, visible);}
    }
    fn stream_char(&mut self, code: u16) {
        if !self.tab.is_list(){return;}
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
        self.tab.is_list() && self.error.is_none() && !self.confirming && !self.menu_active && self.view.selected_row(&self.snapshot.processes)
            .and_then(|row| row.key.map(|key| process_action_allowed(key, &row.name, std::process::id())))
            .unwrap_or(false)
    }
    fn hit_action(&self, x: i32, y: i32) -> Option<Action> {
        if let Some(button) = caption_button(self.width,x,y) { return Some(Action::Caption(button)); }
        let r = self.benchmark_button();
        if self.timer_running && (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y) {
            return Some(Action::Benchmark);
        }
        if (self.width-168..self.width-28).contains(&x) && (self.table_y()+7..self.header_y()-4).contains(&y)
            && self.can_terminate() { return Some(Action::Terminate); }
        None
    }
    fn click(&mut self, hwnd: Handle, x: i32, y: i32) {
        if let Some(tab)=Tab::hit(x,y){self.choose_tab(tab);return;}
        let mode=self.tree_control();
        if self.tab==Tab::Processes && (mode.left..mode.right).contains(&x) && (mode.top..mode.bottom).contains(&y) {
            self.toggle_process_mode();return;
        }
        if (CAPTION_HEIGHT..74).contains(&y) {
            let right = self.width - MARGIN;
            if x >= right - 90 { self.toggle_poll_rate(hwnd); }
            else if x >= right - 184 { self.toggle_material(hwnd); }
            else if x >= right - 270 { self.toggle_theme(hwnd); }
        } else if self.tab.is_list() && (self.header_y()..self.rows_y()).contains(&y) {
            let columns = self.columns();
            for (i,&(_,sort)) in self.column_specs().iter().enumerate() {
                if (columns[i]..columns[i+1]).contains(&x) { self.view.choose_sort(sort); self.refresh_view(); break; }
            }
        } else if self.tab.is_list() && (self.rows_y()..self.height-FOOTER).contains(&y) && (MARGIN..self.width-MARGIN).contains(&x) {
            let line=((y-self.rows_y())/self.row_height()) as usize;
            if self.tab==Tab::Processes && self.process_mode!=ProcessMode::List {
                let tree=self.view.tree_row(self.view.offset.saturating_add(line));
                let marker=self.columns()[0]+3+(tree.depth.min(8) as i32)*14;
                let visible=self.visible();
                if tree.expandable && (marker..marker+18).contains(&x) {
                    let toggled=if self.application_groups(){self.view.toggle_group_line(line,&self.snapshot.processes,visible)}
                        else {self.view.toggle_tree_line(line,&self.snapshot.processes,visible)};
                    if toggled {self.cancel_benchmark("Изменено представление процессов");return;}
                }
            }
            self.view.select_line(line,&self.snapshot.processes);
            self.action_status = None;
        }
    }
    fn paint_now(&mut self,hwnd:Handle) {
        let mut rect=Rect::default();
        // SAFETY: temporary client DC belongs to this live HWND, released here.
        unsafe {
            if GetClientRect(hwnd,&mut rect)==0 {return;}
            let dc=GetDC(hwnd);
            if !dc.is_null(){self.paint(hwnd,dc,rect.right,rect.bottom);ReleaseDC(hwnd,dc);}
        }
    }
    fn paint(&mut self, hwnd:Handle, dc: Handle, w: i32, h: i32) {
        if w <= 0 || h <= 0 { return; }
        if self.width != w || self.height != h { self.cancel_benchmark("изменён размер окна"); self.width = w; self.height = h; self.refresh_view(); self.enrich(); }
        let panels = self.panels();
        if self.frame.is_none() || (!self.resizing && self.frame.as_ref().is_some_and(|(a,b,_)| *a != w || *b != h)) {
            let frame=if self.clear {GlassFrame::render_clear(w as u32,h as u32,&panels,self.theme,self.maximized)}
                else if self.acrylic {GlassFrame::render_overlay(w as u32,h as u32,&panels,self.theme)}
                else {GlassFrame::render(w as u32,h as u32,&panels,self.theme)};
            self.frame=Some((w,h,frame));
        }
        if self.clear {
            let mut surface=self.surface.take().filter(|s|s.width()==w && s.height()==h)
                .or_else(||Surface::with_height(w,h));
            if let (Some(s),Some((_,_,frame)))=(&mut surface,&self.frame) {
                s.prepare(frame,0,h);
                self.draw_content(&mut Canvas::Acrylic(s),w,h,panels);
                if s.present_clear(hwnd) {self.presented=true;self.surface=surface;return;}
            }
            self.cancel_benchmark("прозрачная поверхность недоступна");
            self.clear=false;
            glass_host::set_layered(hwnd,false);
            self.frame=Some((w,h,GlassFrame::render(w as u32,h as u32,&panels,self.theme)));
        }
        if self.acrylic {
            let mut surface=self.surface.take().filter(|s|s.width()==w).or_else(||Surface::new(w));
            if let (Some(s),Some((_,_,frame)))=(&mut surface,&self.frame) {
                let mut ok=true;
                for y in (0..h).step_by(Surface::step() as usize) {
                    s.prepare(frame,y,h);
                    self.draw_content(&mut Canvas::Acrylic(s),w,h,panels);
                    if !s.present(dc) {ok=false;break;}
                }
                if ok {self.presented=true;self.surface=surface;return;}
            }
            // No alpha surface or presentation error: reset the full-client
            // extension before painting the existing opaque material.
            self.cancel_benchmark("графический режим изменён");
            self.acrylic=false;
            glass_host::configure(hwnd,self.theme.mode,false);
            self.frame=Some((w,h,GlassFrame::render(w as u32,h as u32,&panels,self.theme)));
        }
        if let Some((_,_,frame)) = &self.frame {
            let info = BitmapInfo { header: BitmapHeader { size: size_of::<BitmapHeader>() as u32,
                width: frame.width as i32, height: -(frame.height as i32), planes: 1, bit_count: 32, compression: 0,
                size_image: 0, xppm: 0, yppm: 0, colors_used: 0, colors_important: 0 }, colors: [0] };
            // SAFETY: DC is valid inside BeginPaint; top-down 32-bit DIB has exactly width*height pixels.
            unsafe {
                let smooth = !self.resizing && self.theme.quality != Quality::Solid;
                SetStretchBltMode(dc, if smooth {4} else {3});
                if smooth { SetBrushOrgEx(dc,0,0,null_mut()); }
                StretchDIBits(dc, 0, 0, w, h, 0, 0, frame.width as i32, frame.height as i32,
                    frame.pixels.as_ptr().cast(), &info, 0, 0x00cc0020);
            }
        }
        self.draw_content(&mut Canvas::Opaque(dc),w,h,panels);
        self.presented=true;
    }
    fn draw_content(&self, dc:&mut Canvas<'_>, w:i32,h:i32,panels:[Panel;4]) {
        let mut palette = self.theme.palette;
        if (self.acrylic || self.clear) && self.theme.mode==ThemeMode::Dark {
            palette.secondary_text=Color(211,224,237);
            palette.accent=Color(172,228,243);
        }
        let large = &self.fonts.large;
        let normal = &self.fonts.normal;
        let bold = &self.fonts.bold;
        text(dc,Rect::new(22,5,w-140,CAPTION_HEIGHT),"RWin  /  Диспетчер задач",bold,palette.text,false);
        for (i, button) in [Caption::Close,Caption::Maximize,Caption::Minimize].into_iter().enumerate() {
            let x = w - (i as i32+1)*CAPTION_BUTTON_WIDTH;
            if self.pressed == Some(Action::Caption(button)) {
                fill(dc, Rect::new(x+3,4,x+CAPTION_BUTTON_WIDTH-3,CAPTION_HEIGHT-3),palette.border);
            }
            let cx=x+CAPTION_BUTTON_WIDTH/2;
            let cy=CAPTION_HEIGHT/2;
            let mut stroke=|coords:&[(i32,i32)]| {
                let points:Vec<_>=coords.iter().map(|&(x,y)|Point{x:cx+x,y:cy+y}).collect();
                dc.polyline(&points,palette.text);
            };
            match button {
                Caption::Close=>{stroke(&[(-5,-5),(5,5)]);stroke(&[(-5,5),(5,-5)]);}
                Caption::Maximize=>{
                    if self.maximized {stroke(&[(-2,-5),(5,-5),(5,2)]);stroke(&[(-5,-2),(2,-2),(2,5),(-5,5),(-5,-2)]);}
                    else {stroke(&[(-5,-5),(5,-5),(5,5),(-5,5),(-5,-5)]);}
                }
                Caption::Minimize=>stroke(&[(-5,2),(5,2)]),
            }
        }
        let right = w-MARGIN;
        for tab in Tab::ALL {
            let (left,right)=tab.bounds();
            text_center(dc,Rect::new(left,CAPTION_HEIGHT,right,72),tab.label(),
                if self.tab==tab {bold} else {normal},if self.tab==tab {palette.accent} else {palette.secondary_text});
            if self.tab==tab {fill(dc,Rect::new(left+9,70,right-9,72),palette.accent);}
        }
        text(dc,Rect::new(right-270,CAPTION_HEIGHT,right-184,74),"Тема F2",normal,palette.secondary_text,true);
        let material = format!("{} F3", self.material_name());
        text(dc,Rect::new(right-184,CAPTION_HEIGHT,right-90,74),&material,normal,palette.secondary_text,true);
        text(dc,Rect::new(right-90,CAPTION_HEIGHT,right,74),&format!("{} F4",self.poll_rate.label()),normal,palette.accent,true);
        if self.tab==Tab::Processes {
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
        }
        if self.tab==Tab::Performance {
            self.draw_performance(dc,panels,palette);
        } else {
            let (table_y,header_y,rows_y)=(self.table_y(),self.header_y(),self.rows_y());
        let filter = if self.view.query.is_empty() { "Фильтр: начните печатать имя или PID".into() }
            else { format!("Фильтр: {}   (Esc — очистить)", self.view.query) };
        let filter_end=if self.tab==Tab::Processes {w-430}else{w-260};
        text(dc, Rect::new(28,table_y+5,filter_end,header_y),&filter,normal,palette.text,false);
        if self.tab==Tab::Processes {
            text_center(dc,self.tree_control(),&format!("{} F8",self.process_mode.label()),bold,palette.accent);
        }
        let count=if self.application_groups(){format!("{} стр.",self.view.indices.len())}else{format!("{} / {}",self.view.indices.len(),self.snapshot.processes.len())};
        text(dc, Rect::new(w-255,table_y+5,w-182,header_y),&count,normal,palette.secondary_text,true);
        let action_rect=Rect::new(w-168,table_y+7,w-28,header_y-4);
        let eligible=self.can_terminate();
        if eligible { fill(dc,action_rect,if self.pressed==Some(Action::Terminate) {palette.border} else {palette.accent}); }
        text_center(dc,action_rect,"Завершить",bold,if eligible {palette.on_accent} else {palette.secondary_text});
        let columns = self.columns();
        for (i,&(label,sort)) in self.column_specs().iter().enumerate() {
            let title = if self.view.sort == sort { format!("{label} {}",if self.view.descending {"↓"} else {"↑"}) } else { label.into() };
            text(dc, Rect::new(columns[i]+3,header_y,columns[i+1]-5,rows_y),&title,bold,palette.accent,i!=0);
        }
        fill(dc,Rect::new(MARGIN+12,rows_y-1,w-MARGIN-12,rows_y),palette.border);
        let row_height=self.row_height();
        for (line,&index) in self.view.indices.iter().skip(self.view.offset).take(self.visible()).enumerate() {
            let row = &self.snapshot.processes[index];
            let y = rows_y + line as i32 * row_height;
            if y+row_height > h-FOOTER { break; }
            if !dc.intersects(Rect::new(0,y,w,y+row_height)){continue;}
            let position=self.view.offset+line;
            if let Some((cat,count))=self.view.section_row(position){
                text(dc,Rect::new(columns[0]+3,y,w-MARGIN-15,y+row_height),&format!("{} ({count})",cat.label()),bold,palette.accent,false);
                fill(dc,Rect::new(columns[0]+3,y+row_height-1,w-MARGIN-15,y+row_height),palette.border);
                continue;
            }
            let group=self.view.group_row(position);
            let verified=self.show_signatures && self.error.is_none() && group.is_none() && self.signatures.confirmed(row.key);
            let selected=group.is_none() && row.key.is_some() && self.view.selected==row.key;
            if selected {
                fill(dc,Rect::new(MARGIN+8,y,w-MARGIN-10,y+row_height),palette.border);
                fill(dc,Rect::new(MARGIN+8,y,MARGIN+11,y+row_height),palette.accent);
            }
            let cpu=group.map_or(row.cpu,|g|g.cpu).map_or("—".into(),|v|format!("{v:.1}"));
            let ram=group.map_or(row.working_set,|g|g.working_set).map_or("—".into(),|v|format!("{:.1}",v as f64/1048576.0));
            let pid=if group.is_some(){"—".into()}else{row.pid.to_string()};
            let threads=group.map_or(u64::from(row.threads),|g|g.threads).to_string();
            let tree=self.view.tree_row(self.view.offset+line);
            let is_tree=self.tab==Tab::Processes && self.process_mode!=ProcessMode::List;
            let mut name_x=columns[0]+3+if is_tree {(tree.depth.min(8) as i32)*14+18}else{0};
            if is_tree && tree.expandable {
                text_center(dc,Rect::new(name_x-18,y,name_x,y+row_height),if tree.collapsed {"+"} else {"−"},bold,palette.accent);
            }
            if self.overview() {
                if let Some(icon)=row.presentation.as_ref().and_then(|p|p.icon.as_deref()) {
                    dc.icon(name_x,y+(row_height-16)/2,icon);
                }
                name_x+=20;
                // Thin intensity bars preserve legibility and glass transparency.
                let ram_fraction=self.snapshot.memory.and_then(|m|group.map_or(row.working_set,|g|g.working_set).filter(|_|m.total>0).map(|v|v as f64/m.total as f64));
                for (column,fraction) in [(3,group.map_or(row.cpu,|g|g.cpu).map(|v|v/100.0)),(4,ram_fraction)]{
                    if let Some(f)=fraction.filter(|v|v.is_finite()&&*v>0.0){
                        let width=((columns[column+1]-columns[column]-8) as f64*f.clamp(0.0,1.0)).ceil() as i32;
                        fill(dc,Rect::new(columns[column]+4,y+row_height-3,columns[column]+4+width,y+row_height-1),palette.accent);
                    }
                }
            }
            let name=if self.overview(){display_name(row)}else{&row.name};
            let secondary=self.overview() && self.show_signatures && !verified && group.is_none();
            let mut draw=|values:&[&str]|{
                for (i,value) in values.iter().enumerate() {
                    let left=if i==0 {name_x}else{columns[i]+3};
                    let bottom=if i==0 && (verified||secondary) {y+21}else{y+row_height};
                    text(dc,Rect::new(left,y,columns[i+1]-5,bottom),value,if group.is_some(){bold}else{normal},
                        if selected || i==0 {palette.text} else {palette.secondary_text},i!=0);
                }
            };
            if self.tab==Tab::Details {
                let parent=row.parent_pid.to_string();
                let cpu_time=row.cpu_ticks.map_or("—".into(),|v|format!("{:.1}",v as f64/10_000_000.0));
                let private=row.private_bytes.map_or("—".into(),|v|format!("{:.1}",v as f64/1048576.0));
                draw(&[&row.name,&pid,&parent,&cpu,&cpu_time,&ram,&private,&threads]);
            } else if self.overview() {
                let name=group.map_or_else(||name.to_string(),|g|format!("{name} ({})",g.count));
                let windows=group.map_or(row.window.as_ref().map_or(0,|w|w.count),|g|g.windows);
                let windows=if windows==0 {"—".into()}else{windows.to_string()};
                let io=group.map_or(row.io_bytes_per_sec,|g|g.io).map_or("—".into(),|v|format!("{:.2}",v/1048576.0));
                draw(&[&name,&pid,&windows,&cpu,&ram,&io,&threads]);
            } else if let Some(g)=group {
                let name=format!("{} ({})",row.name,g.count);
                draw(&[&name,&pid,&cpu,&ram,&threads]);
            } else {draw(&[&row.name,&pid,&cpu,&ram,&threads]);}
            if secondary {
                let detail=row.window.as_ref().map_or(row.name.as_str(),|w|w.title.as_ref());
                text(dc,Rect::new(name_x,y+20,columns[1]-5,y+row_height),detail,&self.fonts.small,palette.secondary_text,false);
            }
            if verified && columns[1]-name_x>=15 {
                let color=if self.theme.mode==ThemeMode::Dark {Color(143,222,193)}else{Color(19,111,85)};
                shield(dc,name_x+5,y+28,color);
                text(dc,Rect::new(name_x+15,y+20,columns[1]-5,y+row_height),"Подлинность: Windows · лок.",&self.fonts.small,color,false);
            }
        }
        let total=self.view.indices.len();
        let visible=self.visible().max(1);
        if total>visible {
            let y0=rows_y;
            let track=(h-FOOTER-y0-4).max(1);
            let thumb=((track as usize*visible/total) as i32).max(12).min(track);
            let y=y0+((track-thumb) as usize*self.view.offset/(total-visible)) as i32;
            fill(dc,Rect::new(w-MARGIN-7,y,w-MARGIN-3,y+thumb),palette.accent);
        }
        }
        let footer = if self.error.is_some() {"Ошибка опроса · данные могут устареть"}
            else if !self.timer_running {"Опрос приостановлен"}
            else if let Some(status)=&self.action_status {status}
            else if let Some(note)=&self.benchmark_note {note}
            else if self.theme.quality==Quality::Solid {"Solid · непрозрачный режим"}
            else if self.clear {"Clear · стекло без размытия · F7"}
            else if self.acrylic {"Acrylic · размытие DWM · F7"}
            else {"Стекло · непрозрачный резервный режим"};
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
        } else if self.show_signatures { "Подлинность: локальная подпись Windows · F9".into() } else { "Проверка подлинности выключена · F9".into() };
        let button = self.benchmark_button();
        text(dc,Rect::new(20,h-28,button.left-6,h),&status,normal,palette.text,false);
        fill(dc,button,if self.pressed==Some(Action::Benchmark) {palette.border} else {palette.solid_surface});
        text_center(dc,button,if self.measurement.is_some() {"Стоп F5"} else {"Тест F5"},bold,palette.accent);
    }
    fn draw_performance(&self,dc:&mut Canvas<'_>,panels:[Panel;4],palette:rwin_ui::Palette) {
        let normal=&self.fonts.normal;let bold=&self.fonts.bold;let large=&self.fonts.large;
        let cpu=self.snapshot.cpu.map_or("—".into(),|v|format!("{v:.1}%"));
        let mem=self.snapshot.memory.map_or("—".into(),|m|format!("{:.2} / {:.2} ГиБ",m.used() as f64/1073741824.0,m.total as f64/1073741824.0));
        for (i,(label,value,history)) in [("Центральный процессор",cpu,&self.cpu_history),("Оперативная память",mem,&self.memory_history)].into_iter().enumerate() {
            let p=panels[i];
            text(dc,Rect::new(p.x+14,p.y+9,p.x+p.width-14,p.y+35),label,bold,palette.text,false);
            text(dc,Rect::new(p.x+14,p.y+36,p.x+p.width-14,p.y+79),&value,large,palette.text,false);
            let area=Rect::new(p.x+15,p.y+102,p.x+p.width-15,p.y+p.height-45);
            if area.bottom>area.top {
                text(dc,Rect::new(area.left,area.top-19,area.right,area.top),"100%",normal,palette.secondary_text,true);
                for step in 1..4 {
                    let y=area.top+(area.bottom-area.top)*step/4;
                    fill(dc,Rect::new(area.left,y,area.right,y+1),palette.border);
                }
                graph(dc,area,history,palette.accent,palette.border);
                text(dc,Rect::new(area.left,area.bottom+5,area.right,area.bottom+28),
                    if self.poll_rate==PollRate::Eco {"До 180 с · 3 с/отсчёт"} else {"До 60 с · 1 с/отсчёт"},normal,palette.secondary_text,false);
            }
        }
        let p=panels[2];
        let threads:u64=self.snapshot.processes.iter().map(|r|u64::from(r.threads)).sum();
        let cores=self.snapshot.system.map_or("—".into(),|v|v.logical_processors.to_string());
        let uptime=self.snapshot.system.map_or("—".into(),|v|{
            let mins=v.uptime_ms/60000;format!("{} д {:02}:{:02}",mins/1440,(mins/60)%24,mins%60)
        });
        let available=self.snapshot.memory.map_or("—".into(),|v|format!("{:.2} ГиБ",v.available as f64/1073741824.0));
        let values=[("Лог. процессоры",cores),("Процессы / потоки",format!("{} / {}",self.snapshot.processes.len(),threads)),("Доступно RAM",available),("Время работы",uptime)];
        let cell=p.width/4;
        for (i,(label,value)) in values.into_iter().enumerate() {
            let x=p.x+cell*i as i32;
            text(dc,Rect::new(x+12,p.y+8,x+cell-7,p.y+35),label,normal,palette.secondary_text,false);
            text(dc,Rect::new(x+12,p.y+37,x+cell-7,p.y+69),&value,bold,palette.text,false);
        }
    }
}
fn text(dc: &mut Canvas<'_>, bounds: Rect, value: &str, font: &Font, color: Color, right: bool) {
    dc.text(bounds,value,font,color,if right {2} else {0});
}
fn text_center(dc: &mut Canvas<'_>,bounds: Rect,value:&str,font:&Font,color:Color) {
    dc.text(bounds,value,font,color,1);
}
fn draw_text_raw(dc: Handle, mut bounds: Rect, value: &str, font: &Font, color: Color, align: u32) {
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
fn fill(dc:&mut Canvas<'_>,bounds:Rect,color:Color){dc.fill(bounds,color);}
fn fill_raw(dc: Handle, bounds: Rect, color: Color) {
    // SAFETY: DC and RECT valid; DC_BRUSH is a shared stock object, not owned.
    unsafe { SetDCBrushColor(dc,rgb(color)); FillRect(dc,&bounds,GetStockObject(18)); }
}

fn polyline_raw(dc:Handle,points:&[Point],color:Color) {
    if points.len()<2 {return;}
    // SAFETY: shared stock pen is not owned; slice remains live during Polyline.
    unsafe {let previous=SelectObject(dc,GetStockObject(19));SetDCPenColor(dc,rgb(color));
        Polyline(dc,points.as_ptr(),points.len() as i32);
        if !previous.is_null(){SelectObject(dc,previous);}
    }
}
fn shield(dc:&mut Canvas<'_>,x:i32,y:i32,color:Color){
    let p=|dx,dy|Point{x:x+dx,y:y+dy};
    dc.polyline(&[p(-5,-4),p(0,-6),p(5,-4),p(5,1),p(3,4),p(0,6),p(-3,4),p(-5,1),p(-5,-4)],color);
    dc.polyline(&[p(-3,0),p(-1,2),p(3,-2)],color);
}
fn graph(dc:&mut Canvas<'_>,bounds:Rect,history:&History,color:Color,grid:Color) {
    if bounds.right<=bounds.left || bounds.bottom<=bounds.top || !dc.intersects(bounds) {return;}
    let mut points=[Point::default();HISTORY_LEN];
    let mut used=0;
    let width=bounds.right-bounds.left-1;
    let height=bounds.bottom-bounds.top-1;
    fill(dc,Rect::new(bounds.left,bounds.bottom-1,bounds.right,bounds.bottom),grid);
    for (slot,value) in history.iter() {
        if let Some(v)=value {
            points[used]=Point{x:bounds.left+width*slot as i32/(HISTORY_LEN as i32-1),
                y:bounds.bottom-1-(height as f32*v/100.0).round() as i32};
            used+=1;
        } else {
            if used>1 {dc.polyline(&points[..used],color);}
            used=0;
        }
    }
    if used>1 {dc.polyline(&points[..used],color);}
}

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

fn with_state<R>(f: impl FnOnce(&mut State)->R) -> Option<R> {
    STATE.with(|slot| slot.try_borrow_mut().ok().and_then(|mut slot| slot.as_mut().map(f)))
}
fn confirm_termination(hwnd: Handle) {
    confirm_termination_key(hwnd, None);
}
fn confirm_termination_key(hwnd: Handle, expected: Option<ProcessKey>) {
    let candidate = with_state(|s| {
        if !s.can_terminate() {return None;}
        let row=s.view.selected_row(&s.snapshot.processes)?;
        let key = row.key?;
        // A popup can run a nested message loop while the list changes.
        // Never reinterpret its command as a request for a different row.
        if expected.is_some_and(|wanted| wanted != key) { return None; }
        let result=Some((key,row.name.clone()));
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
fn show_process_menu(hwnd: Handle, lp: Lparam) -> bool {
    use process_menu::Command;
    let keyboard = lp == -1;
    let mut point = Point { x: (lp&0xffff) as i16 as i32, y: ((lp>>16)&0xffff) as i16 as i32 };
    let mut screen = point;
    if !keyboard {
        // SAFETY: WM_CONTEXTMENU supplied signed screen coordinates; live HWND.
        if unsafe { ScreenToClient(hwnd, &mut point) } == 0 { return false; }
    }
    let candidate = with_state(|s| {
        if !s.tab.is_list() || s.error.is_some() || s.confirming || s.menu_active || s.visible() == 0 {
            return None;
        }
        let visible = s.visible();
        if keyboard {
            let key = s.view.selected?;
            if !s.view.focus_key(key, &s.snapshot.processes, visible) { return None; }
            let pos = s.view.position_of(key, &s.snapshot.processes)?.checked_sub(s.view.offset)?;
            if pos >= visible { return None; }
            screen = Point { x: MARGIN + 24, y: s.rows_y() + pos as i32 * s.row_height() + s.row_height() / 2 };
            // SAFETY: valid client point, writable output, live owner HWND.
            if unsafe { ClientToScreen(hwnd, &mut screen) } == 0 { return None; }
        } else {
            if !(MARGIN..s.width-MARGIN).contains(&point.x) || point.y < s.rows_y() { return None; }
            let line = ((point.y - s.rows_y()) / s.row_height()) as usize;
            if line >= visible { return None; }
            if s.view.synthetic(s.view.offset.saturating_add(line)) { return None; }
            s.view.select_line(line, &s.snapshot.processes);
        }
        let row = s.view.selected_row(&s.snapshot.processes)?;
        let candidate = (row.key?, row.name.clone(), s.tab != Tab::Details, s.can_terminate());
        s.menu_active = true;
        s.cancel_benchmark("открыто меню процесса");
        s.action_status = None;
        s.invalidate(hwnd);
        Some(candidate)
    }).flatten();
    let Some((key, name, details, terminate)) = candidate else { return false; };
    // Menu selection may reenter the window proc. No borrowed state across it.
    let command = process_menu::choose(hwnd, screen, details, terminate);
    with_state(|s| { s.menu_active = false; });
    let Some(command) = command else { return true; };
    let still_listed = with_state(|s| s.error.is_none() && s.snapshot.processes.iter().any(|r| r.key == Some(key)))
        .unwrap_or(false);
    if !still_listed {
        with_state(|s| { s.action_status = Some("Процесс больше недоступен".into()); s.invalidate(hwnd); });
        return true;
    }
    if command == Command::Terminate {
        confirm_termination_key(hwnd, Some(key));
        return true;
    }
    if command == Command::Details {
        with_state(|s| {
            s.choose_tab(Tab::Details);
            let visible = s.visible();
            let mut found = s.error.is_none() && s.view.focus_key(key, &s.snapshot.processes, visible);
            // Overview's friendly names can differ from raw executable names.
            // Only clear a query when it hides the very process requested.
            if !found && !s.view.query.is_empty() && s.error.is_none()
                && s.snapshot.processes.iter().any(|r| r.key == Some(key)) {
                s.view.query.clear();
                s.refresh_view();
                found = s.view.focus_key(key, &s.snapshot.processes, visible);
            }
            s.action_status = Some(if found { format!("Подробности PID {}", key.pid) } else { "Процесс больше недоступен".into() });
            s.enrich();
            s.invalidate(hwnd);
        });
        return true;
    }
    // Clipboard/shell actions can dispatch messages, so execute them without
    // borrowing State. Read file paths only at explicit user request.
    let result: Result<&str, String> = match command {
        Command::CopyPid => process_menu::copy_text(hwnd, &key.pid.to_string()).map(|()| "PID скопирован").map_err(str::to_owned),
        Command::CopyName => process_menu::copy_text(hwnd, &name).map(|()| "Имя скопировано").map_err(str::to_owned),
        Command::CopyPath => selected_image_path(key).and_then(|path| process_menu::copy_text(hwnd, &path).map(|()| "Путь скопирован").map_err(str::to_owned)),
        Command::Location | Command::Properties => selected_image_path(key).and_then(|path|
            process_menu::shell_action(hwnd, &path, command == Command::Properties)
                .map(|()| "Действие передано Windows").map_err(str::to_owned)),
        _ => unreachable!(),
    };
    with_state(|s| {
        s.action_status = Some(match result { Ok(status) => status.into(), Err(err) => format!("Не выполнено: {err}") });
        s.invalidate(hwnd);
    });
    true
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
        WM_CREATE => { with_state(|s| { s.bind_workers(hwnd);s.refresh(); s.start_timer(hwnd); }); 0 }
        WM_DESTROY => {
            with_state(|s| {s.wake.hwnd.store(0,Ordering::Release);s.stop_timer(hwnd);});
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
        WM_DWMCOMPOSITIONCHANGED|WM_SETTINGCHANGE|WM_THEMECHANGED=>{with_state(|s|{s.cancel_benchmark("изменены настройки Windows");s.configure_glass(hwnd);s.invalidate(hwnd);});0}
        WM_SIZE => {
            with_state(|s| {
                if wp==1 {
                    s.cancel_benchmark("окно свёрнуто");
                    s.stop_timer(hwnd);
                    s.surface=None;
                    s.sampler.reset();
                    s.clear_history();
                } else {
                    if s.maximized != (wp==2) {s.cancel_benchmark("изменён размер окна");s.frame=None;}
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
            with_state(|s|{s.resizing=false;s.frame=None;s.sampler.reset();s.clear_history();
                s.refresh();s.start_timer(hwnd);s.invalidate(hwnd);});
            0
        }
        WM_TIMER if wp==TIMER => { with_state(|s| { if s.timer_running { s.wake.queued.store(false,Ordering::Release);s.refresh(); s.benchmark_tick(); s.invalidate(hwnd); } }); 0 }
        WM_ENRICHMENT=>{
            with_state(|s|{
                // Clear before draining: a new result can post the next wakeup.
                s.wake.queued.store(false,Ordering::Release);
                let changed=s.enrich();
                if changed && s.timer_running && !s.resizing {s.invalidate(hwnd);}
            });
            0
        }
        WM_CLEAR_PAINT=>{
            with_state(|s| {
                s.clear_pending.set(false);
                // SAFETY: live HWND on owning UI thread.
                let visible=unsafe {IsIconic(hwnd)==0};
                if s.clear && visible {s.paint_now(hwnd);}
            });
            0
        }
        WM_PAINT => {
            // SAFETY: zero valid for PAINTSTRUCT; pair BeginPaint/EndPaint unconditionally.
            let mut paint:Paint=unsafe { std::mem::zeroed() };
            // SAFETY: live window and valid output PAINTSTRUCT, used solely for WM_PAINT.
            let dc=unsafe { BeginPaint(hwnd,&mut paint) };
            let mut rect=Rect::default();
            // SAFETY: valid writable RECT and current window.
            unsafe { GetClientRect(hwnd,&mut rect); }
            if !dc.is_null() { with_state(|s| {if !s.clear || !s.clear_pending.get() {s.paint(hwnd,dc,rect.right,rect.bottom);}}); }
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
                s.enrich();s.invalidate(hwnd);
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
                    0x71=>s.toggle_theme(hwnd), 0x72=>s.toggle_material(hwnd), 0x73=>{if lp&(1<<30)==0{s.toggle_poll_rate(hwnd);}},
                    0x75=>{if lp&(1<<30)==0{s.choose_tab(s.tab.next());}},
                    0x76=>{if lp&(1<<30)==0{s.toggle_blur(hwnd);}},
                    0x77=>{if lp&(1<<30)==0{s.toggle_process_mode();}},
                    0x78=>{if lp&(1<<30)==0{s.toggle_signatures();}},
                    0x74=>{if lp&(1<<30)==0 {s.toggle_benchmark();}},
                    0x26=>s.scroll(-1),0x28=>s.scroll(1),0x21=>s.scroll(-page),0x22=>s.scroll(page),
                    0x24=>s.view.offset=0,0x23=>s.scroll(isize::MAX),
                    _=>return false,
                }
                s.enrich();s.invalidate(hwnd); true
            }).unwrap_or(false);
            if handled {0} else {
                // SAFETY: forwarding unhandled message to Win32.
                unsafe { DefWindowProcW(hwnd,msg,wp,lp) }
            }
        }
        WM_CHAR => { with_state(|s| { s.stream_char(wp as u16); s.enrich();s.invalidate(hwnd); }); 0 }
        WM_CONTEXTMENU => {
            if show_process_menu(hwnd, lp) { 0 } else {
                // SAFETY: preserve the default system menu on non-client areas.
                unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
            }
        }
        WM_LBUTTONDOWN => {
            let x=(lp&0xffff) as i16 as i32; let y=((lp>>16)&0xffff) as i16 as i32;
            let captured=with_state(|s| {
                s.pressed=s.hit_action(x,y);
                if s.pressed.is_none(){s.click(hwnd,x,y);}
                s.enrich();s.invalidate(hwnd);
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
pub fn run(smoke: bool, benchmark_smoke: bool, initial_mode:ProcessMode, show_signatures:bool,poll_rate:PollRate)->Result<(),()> {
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
    STATE.with(|slot| {
        let mut state=State::new();
        state.process_mode=initial_mode;
        state.show_signatures=show_signatures;
        state.poll_rate=poll_rate;
        *slot.borrow_mut()=Some(state);
    });
    // SAFETY: registered class, live UTF-16 window name, top-level resizable popup with an independent caption.
    let hwnd=unsafe {CreateWindowExW(0x00040000,class.as_ptr(),title.as_ptr(),0x800f0000,
        80,80,980,720,null_mut(),null_mut(),instance,null_mut())};
    if hwnd.is_null(){drop(STATE.with(|s|s.borrow_mut().take()));return Err(());}
    with_state(|s|s.configure_glass(hwnd));
    // SAFETY: valid HWND on owning thread.
    unsafe {
        // Recalculate the non-client area without moving or resizing the window.
        SetWindowPos(hwnd,null_mut(),0,0,0,0,0x1|0x2|0x4|0x10|0x20);
        ShowWindow(hwnd,5);
        UpdateWindow(hwnd);
    }
    with_state(|s|{if !s.presented {s.paint_now(hwnd);}});
    if smoke {
        let mut painted = with_state(|s| s.presented && s.frame.is_some() && s.timer_running && !s.snapshot.processes.is_empty()).unwrap_or(false);
        for tab in [Tab::Performance,Tab::Details,Tab::Processes] {
            with_state(|s|{s.choose_tab(tab);s.paint_now(hwnd);});
            // SAFETY: forces any invalidated test window region to paint synchronously.
            unsafe {UpdateWindow(hwnd);}
            painted &= with_state(|s|s.tab==tab && s.frame.is_some() && s.presented).unwrap_or(false);
        }
        for expected in [ProcessMode::List,ProcessMode::Tree,ProcessMode::Applications,ProcessMode::Overview] {
            with_state(|s|{s.toggle_process_mode();s.paint_now(hwnd);});
            painted &= with_state(|s|s.process_mode==expected && s.presented).unwrap_or(false);
        }
        for expected in [poll_rate.next(),poll_rate.next().next(),poll_rate]{
            with_state(|s|s.toggle_poll_rate(hwnd));
            painted &= with_state(|s|s.poll_rate==expected && s.timer_running).unwrap_or(false);
        }
        for _ in 0..2 {
            with_state(|s|{s.toggle_signatures();s.paint_now(hwnd);});
            painted &= with_state(|s|s.frame.is_some() && s.presented).unwrap_or(false);
        }
        for _ in 0..3 {
            with_state(|s|{s.toggle_material(hwnd);s.paint_now(hwnd);});
            // SAFETY: live test window, synchronous paint.
            unsafe {UpdateWindow(hwnd);}
            painted &= with_state(|s|s.frame.is_some() && s.presented).unwrap_or(false);
        }
        for _ in 0..2 {
            with_state(|s|{s.toggle_blur(hwnd);s.paint_now(hwnd);});
            painted &= with_state(|s|s.frame.is_some() && s.presented).unwrap_or(false);
        }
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
                    && r.samples >= (if poll_rate==PollRate::Fast {80}else{2}) && r.average_working_set > 0.0 && r.average_cpu.is_finite()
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
