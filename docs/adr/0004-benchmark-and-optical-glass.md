# ADR 0004 — Native self benchmark and original optical glass

Status: implemented in v0.4.0 preview; Windows client VM validation pending.

## Decisions

- A visible benchmark is part of the task monitor itself (F5 / Test). The
  current poll tick collects cumulative CPU ticks (100 ns), working set and
  private committed bytes using GetProcessTimes, K32GetProcessMemoryInfo
  with PROCESS_MEMORY_COUNTERS_EX and GetActiveProcessorCount.
  No extra process, PowerShell, service, privilege or background timer.
- The accumulator uses fixed space and monotonic wall time. CPU is averaged
  across all active logical CPUs; arithmetic memory means and sampled maxima
  include the initial observation. Normal and eco runs use their existing
  one- and three-second intervals. A test lasts at least 60 seconds (the next
  poll may arrive later). F5 cancels/restarts. A settings, size, move,
  minimize, polling-error or process-control interruption cancels; no
  partial result is represented as a complete test.
- Default Glass material: alpha tint 0.42, scene-local edge lens. Crystal:
  tint 0.23, stronger two-axis curved refraction and glossy directional rim.
  Solid: opaque fallback, no blur, no refraction. Text is still drawn
  independently and opaque. This is not transparency into other windows.
- The scene cache is bounded at 640 × 420 pixels (maximum 1,075,200 bytes,
  approximately 1.03 MiB). Temporary blur buffers are discarded after
  composition. The sliding-window blur is linear in pixel count, and
  panel compositing is limited to the panel bounds. No animation, desktop
  capture or additional rendering service. Cached image reused on polls,
  recalculated after theme/material/geometry changes. During interactive
  resizing the previous frame is stretched; polling pauses.
- New Windows CI native smoke exercises the ten-second version of the
  actual GUI benchmark and checks successful completion. The previous
  external measurement remains a separate cross-check.

## Weak-hardware acceptance

User's v0.3.0 reference on Windows 11 Pro LITE 26300.9807 in GNOME Boxes:
0.285% average CPU; 16.79 MiB mean working set; 16.84 MiB sampled maximum.
The polling/material settings and exact duration are unrecorded.
This is not proof of v0.4.0 consumption.

On the same low-resource laptop and VM, run individual F5 tests in:
1. Glass, normal interval.
2. Glass, eco interval.
3. Crystal, eco interval.
4. Solid, eco interval (comparison baseline).

Leave RWin visible, keep the same geometry, wait for the app to settle after
each mode change, then start the test. Capture each complete report. Compare
with v0.3.0 under matching settings when available. Goal: <=20 MiB working
set and <1% average CPU in eco mode. If over budget, reduce cache size or
painting cost before adding features. Working set includes shared pages;
private bytes measure committed private memory, not physical RAM.

The modified guest is suitable for performance experimentation, not a
trusted Windows Home/Pro system-integration baseline. No replacement is
activated or approved by these tests.

## Relevant implementation reference

- https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-getprocessmemoryinfo
- https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex
