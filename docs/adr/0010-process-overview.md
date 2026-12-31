# 0010 — Native Processes overview (v0.9.0)

The overview is the default fourth Processes presentation. Existing list, tree,
exact-image grouping, Details, performance charts, glass modes and explicit
single-process termination remain intact. F8 cycles the four modes; --list
restores the lightweight original presentation.

- EnumWindows on the current desktop observes visible, unowned, titled non-tool
  windows. Cloaked windows are skipped when the attribute is available. Query
  process creation identity before associating an observation with a snapshot.
  This is not a full app/package identity classifier or a complete window tree.
- Group identical verified executable paths, with applications first, then
  background, Windows-directory paths, and unknown. A group with a window is
  classified as an application. Section counts are visible group/single roots.
  Section and group headers cannot be acted on or inherit a signature badge.
  Category and file descriptions are not evidence of trust.
- GetProcessIoCounters provides read+write transfer bytes. Rate uses elapsed
  GetTickCount64 time and creation identity. New, inaccessible or regressed
  counters stay unknown; group totals require complete data. This includes
  read/write I/O across devices, not separate disk/network or energy statistics.
- FileDescription and 16px icon resources are extracted on at most one worker,
  up to four visible paths per batch, 128 cached paths, five-minute TTL.
  No executable is launched by this operation. Paths must be drive-qualified
  and on reported fixed drives; no direct UNC paths. Cache is presentation only,
  not a current-file integrity check. Handles are released before results cross
  threads. Icons are premultiplied and respect Clear glass.
- Thin utilization bars for actual CPU and working-set share of physical RAM;
  working sets may double-count shared pages. No synthetic measurements.
- No new third-party dependencies. No changes to the system or glass settings.

Validation: cross-platform rate, grouping and selection unit tests; Windows
native I/O and resource fixture tests; UI smoke for all four modes. Resource
benchmark compares the default overview against --list --no-signatures. A
real Windows 11 Lite desktop is required to assess visual quality and cost.
