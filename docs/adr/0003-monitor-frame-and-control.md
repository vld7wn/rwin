# ADR 0003 — Custom frame, live bounded histories, guarded process control

Status: preview v0.3.0. No system integration approval.

## Resource budget

No new Cargo dependencies, services, threads, or continuous animation.
The backdrop remains capped at 480 x 270 pixels (506.25 KiB). We use finer
sampling where the cap permits and GDI HALFTONE on Balanced/High in normal
mode. Eco/Solid and live resizing use the cheaper stretching mode.
Reuse the existing cached backdrop during live resizing; pause polling while
moving/resizing and while minimized. The graph history uses fixed-size rings
(60 samples per metric) allocated inline, clears when cadence changes or
the window is minimized, and preserves gaps for unavailable metrics.

A v0.2.0 VM screenshot showed 16.2 MiB working set and 0.0% rounded current
CPU with 95 processes at one-second cadence. It was not a long-run test.
Use measure-rwin.ps1 against a single running instance for 60 seconds in
normal, eco, and minimized conditions; benchmark output reports CPU
normalized to all logical processors, sampled working set and private bytes.
The targets remain <=20 MiB working set and <1% average CPU in Eco on the
reference guest, not a CI hard limit or a demonstrated v0.3.0 result.

## Window and interaction

One original custom caption with native window move/resize, minimize,
maximize/restore and close; maximize limited to monitor work area. No
standard title bar. Client buttons have explicit press/release matching.
Windows Snap Layout hover and a full accessibility tree are still not
implemented. Theme and material switches remain event-driven.

## Process control boundary

Sampling still uses query-only handles. The only mutating feature is explicit
termination of one selected process after a modal Yes/No confirmation
(default No). Selected rows use PID plus process creation time. The native
action acquires a single query+terminate handle and checks creation time,
same interactive session, same token user SID, critical status, actual image
name and path, denylisted system/shell names, and Windows directory exclusion.
Unknown or inaccessible data fail closed. No process-tree kill, privilege
escalation, debug privilege, kernel driver or auto-replacement is provided.
Termination requests are asynchronous and can lose unsaved data.
The Windows CI test only targets a child created by that test; on session 0,
the test asserts refusal and cleans up its own child. The real GUI confirmation
and consumer Windows behavior require interactive VM testing.

## Distribution

Keep static MSVC CRT linkage and dependency checks; add benchmark script
and SHA-256 manifest to the CI artifact. Unsigned preview; no protection bypass.
