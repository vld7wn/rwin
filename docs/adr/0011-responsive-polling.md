# 0011 — Responsive native metrics and authenticity checks (v0.9.1)

The previous process monitor had a one-second sampler, and its visible-row
signature worker returned and dispatched at most one result per sampling tick.
A dozen rows could therefore take many seconds even after cryptography finished.

- F4 cycles requested Win32 timer periods: balanced 250 ms (startup default),
  fast 50 ms (opt-in), eco 3000 ms. --fast / --eco select startup rates.
  Fast polls actual CPU, memory, process and I/O counters; no simulated values.
  It may consume considerably more CPU. WM_TIMER delivery is not a real-time
  deadline; no global timer-resolution changes or high-priority busy loops.
- Window topology (titles, association, counts) is cached for 250 ms independently
  of resource polling, keyed by creation identity. History sampling remains
  approximately one second (three seconds eco); minimization pauses sampling.
- The single signature worker posts a coalesced completion message after the
  result enters its bounded channel. The UI drains it and schedules the next
  currently visible eligible row immediately; negative results do not require
  a repaint. Scrolling, filtering, mode/size changes and F9 schedule visible
  rows without waiting for the next sample. No signature policy, canonical
  path, file identity, revocation checking or cache TTL was weakened.
- Executable name/icon metadata posts the same completion message after each
  bounded batch. Pending worker jobs can finish after minimization or toggling
  F9, but new jobs are not scheduled while paused/disabled.
- Actual trust verification may take longer than 50 ms and remains offline
  and asynchronous. A pending/unverified file never receives a positive badge.
- CI measures balanced, fast, and eco resource usage separately; native fast
  benchmark smoke requires at least 80 actual counter observations in ten
  seconds (not a hard 50-ms guarantee). Native worker tests wait for two
  consecutive real results without another process snapshot, and for metadata
  completion without a sampling timer.
