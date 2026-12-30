# ADR-0001: Portable, read-only RWin foundation

**Status:** accepted for the initial development slice; subject to the spec gates.
**Date:** 2026-12-30.

## Context

RWin targets Windows 11 Home and Pro. Development is currently on Fedora;
a real Windows target is not immediately available. User-facing replacements
must not be treated as verified without Home/Pro evidence and independent
rollback, as defined in the technical specification.

## Decision

- Rust edition 2024; use a Cargo workspace with four independently testable
  libraries and a diagnostics binary.
- Shared target/edition data and dependency graph are independent of Win32,
  UI and filesystem operations.
- A minimal read-only Windows probe uses narrowly scoped native calls
  (RegGetValueW and IsWow64Process2). At this stage no third-party Cargo
  package is needed. When the platform surface grows, prefer maintained
  windows-rs bindings rather than expanding manual FFI.
- Candidate eligibility is not verified support. Linux, non-native x64,
  non-client installations, incomplete metadata, pre-Windows-11 builds and
  noncanonical Home/Pro editions cannot pass the candidate gate.
- The integration library only evaluates edition/build-specific evidence. Even
  complete synthetic evidence produces a manual-review result, never a write.
- Renderer-neutral Liquid Glass tokens define a provisional original palette,
  geometry and motion/material profiles. This is not a rendered design or a
  decision to adopt GPUI for shell integration.
- CI compiles and tests the dependency-free code on Linux and Windows; the
  Windows artifact is only the read-only diagnostics executable.
- Keep the Stage 0 baseline, recovery and direct-launch proof as prerequisites
  to implementing any active integration on Windows.

## Consequences

The workspace can be developed and compiled offline on Fedora. Native ABI,
registry availability, GPU rendering, accessibility and direct entrypoint
replacement are not verified by Linux unit tests. The Windows CI runtime
can exercise the probe, but cannot prove behavior of the Home/Pro shell.
Every integration point and internal access policy remains subject to
target-specific acceptance and a separate, approved implementation.

API references:
- [RegGetValueW](https://learn.microsoft.com/windows/win32/api/winreg/nf-winreg-reggetvaluew)
- [IsWow64Process2](https://learn.microsoft.com/windows/win32/api/wow64apiset/nf-wow64apiset-iswow64process2)
