# ADR 0002 — Native process monitor and bounded glass composition

Status: accepted for v0.2.0 preview. Does not authorize replacement of a
Windows component.

## Constraints

- Target: Windows 11 Home/Pro x64, development host Fedora with 8 GiB RAM.
- Do not use a WebView, external UI framework, background agent, kernel driver,
  shell overlay, desktop screenshot or continuously running animation loop.
- Prefer predictable CPU and memory use over complex visual effects.
- A modified Windows guest is useful for smoke tests only.

## Implementation

- `rwin-taskmgr.exe`: Win32 window and event loop; GDI text and visible rows only.
  Query-only process handles, Toolhelp process snapshots, GetSystemTimes,
  GetProcessTimes, GlobalMemoryStatusEx and K32GetProcessMemoryInfo. Working set
  is not private memory. PID reuse is handled using process creation time.
  CPU share is normalized against total system processor time and reported
  unavailable until a second sample; multiple processor-group systems are
  out of scope for CPU data in this preview.
- Shared `rwin-ui::glass`: original rounded, tinted, blurred local-scene
  surfaces; optional approximate local edge refraction in High. Balanced is
  the default; Solid avoids blur. Cache max 480×270×4 bytes (506.25 KiB);
  temporary composition buffers are bounded, discarded after composition.
  No live desktop blur, compositor hook, or claim of GPU acceleration.
- One active poll each 1,000 ms; optional Eco 3,000 ms; minimized window stops
  the timer and resets the sampling baseline. No dedicated polling thread.
  Data snapshots and only the visible rows are rendered; the fixed-resolution
  backdrop is rebuilt on geometry/theme/material changes.
- Static MSVC CRT linkage, checked by inspecting EXE imports in CI. No UPX
  or obfuscation. SHA-256 manifest included with binaries. Unsigned preview;
  signing requires a trusted publishing identity. No promise of eliminating
  browser / SmartScreen warnings.

## Budget and validation

Goal (not a measured result): working set <=20 MiB, CPU share <1% average in
Eco mode when the window is open on the local reference VM. Measure monitor
working set and CPU on an idle VM for >=60 s, then compare collapsed and
active intervals with ordinary process sampling; record CPU and RAM under
scroll, resize and material switching separately. Footer exposes current
self-sampled values while open. GitHub Windows Server smoke tests are not
consumer Windows integration evidence.

## Limitations

This is a read-only monitoring preview, not a feature-complete Task Manager.
The first native window uses basic GDI drawing; no screen-reader accessibility
tree, process termination, launch redirection, shell integration, saved
preferences, per-GPU/disk/network counters or secure desktop support yet.
All unavailable values remain unknown; no processes are opened with
termination or write access. Large process populations need separate
performance testing.
