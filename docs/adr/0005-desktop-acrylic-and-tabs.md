# ADR 0005 — Desktop Acrylic and two working task monitor sections

Status: v0.5.0 preview. Real client appearance and weak-laptop performance must be confirmed on the Windows VM.

## Compositor and design

- Glass and Crystal request **DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW** (Desktop Acrylic) and extend the frame over the entire client area through the documented DWM APIs. RWin paints its own translucent material, edge highlights, controls and glyphs; it never samples other windows or takes a desktop screenshot. Crystal uses a lower tint than Glass. Solid explicitly disables both the system backdrop and extended frame.
- The system controls the actual blur radius, color and fallback behavior; a successful DWM request is not proof of actual desktop blur. High contrast, DWM failure, graphics drivers, Windows transparency preferences and virtual/remote environments may prevent true Acrylic. Do not bypass these settings or use undocumented composition flags. On API or paint-buffer failure, the opaque scene renderer remains available. The caption/footer exposes the selected/requested material rather than claiming that blur is present.
- The alpha cache is bounded by the existing 640 × 420 pixels. The foreground is composed using a reusable 32-bit premultiplied BGRA DIB stripe (128 rows) and glyph coverage mask (64 rows), max width 4096. Normal 980-pixel window: those buffers occupy about 0.72 MiB; cache and the x mapping are additional. Closed/minimized or Solid windows do not keep the stripe. GDI draws grayscale glyph masks; RWin explicitly composes glyph alpha and graphs before BitBlt to the extended-frame DC. The Windows DIB unit test verifies pixel alpha survives a bitmap transfer; actual DWM appearance remains a VM test.
- No added timer, GPU framework, continuously running effects, screen capture, external dependencies or system setting change. DWM's own resource use is not included in the F5 process-only benchmark. Compare the entire system and dwm.exe separately. No promise of a specific CPU/working-set result until measurement.
- Native visual glass is not true optical displacement of the desktop; actual backdrop refraction would require a separately designed composition effect. This release intentionally does not implement that.

## Sections and native data

- Original Processes view remains, including filter, sorting and identity-based guarded termination. F6 and clickable navigation switch among the three available sections.
- Performance shows large CPU and physical RAM graph histories using existing 60 fixed-size samples, memory totals, logical processor count, process/thread counts, available RAM and uptime. Thread count is a sum of the process snapshot. Existing normal/eco intervals remain unchanged.
- Details shows PID, observed parent PID, CPU share, accumulated CPU seconds, working set, private committed bytes and thread count. Parent PID can refer to an exited/reused process and is not used for control. CPU time and private bytes come from the same query already used for per-process measurements. Inaccessible values are not invented. Sortable columns, filter, selection and guarded process termination remain.
- Changing section cancels an active benchmark to preserve comparability. UI smoke traverses all three pages and all three material modes. The data model and alpha math have portable tests.
- No dummy tabs. App history, Startup apps, Users, Services and wider Performance metrics (disk, network, GPU) are planned for later iterations.

## Client acceptance

1. On the existing low-resource Windows 11 VM, open RWin and place it across visually different foreground windows and desktop.
2. Select Glass / Crystal via F3. Verify background content is genuinely visible and softly blurred, with crisp text. If not, check whether Windows transparency effects are enabled and whether its video driver / compositor supports Acrylic; do not modify security or install untrusted drivers. Compare Solid.
3. Test light/dark (F2), move, resize, maximize, minimize, tab changes (F6/click), filter/sort and the read-only performance graphs.
4. Leave the app visible and stable, then run F5 in each material and section in normal/eco intervals. Record RWin metrics and check total CPU/GPU and dwm.exe separately. Compare the same host, geometry and workload with earlier versions.
5. Existing process control and integration safeguards remain unchanged.

References:
- https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_systembackdrop_type
- https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/nf-dwmapi-dwmextendframeintoclientarea
- https://learn.microsoft.com/en-us/windows/win32/gdi/alpha-blending
