# RustExplorer — Nautilus 51.2 Windows port (restart checkpoint 0.8)

This is the actual GNOME Files codebase, not another file-manager UI.
This repository is the source/patch checkpoint. CI builds the original C/GTK application for Windows x64; it is not a signed release.

## Directory structure

- `upstream/` — untouched Nautilus 51.2. All 565 Git blobs match the upstream commit.
- `upstream-manifest.json` — original file names, modes, lengths and blob SHA-1 hashes.
- `patches/` — thirty-two ordered port patches (including the original three).
- `tools/port.py` — offline verification, non-overwriting preparation and host test.
- `tests/` — portable Windows filename and logical-drive model tests.
- `LICENSE` — GNU GPL version 3 text copied from upstream.

Original source tag [51.2](https://github.com/GNOME/nautilus/tree/51.2);
commit `e77b8eed669fa68aad6dc50d86e2f971fe591b67`;
tree `1e3295f38644947223c54c4df55aed07494c8cc3`.
Original project metadata declares GPL-3.0-or-later; individual inherited
copyright and SPDX notices remain intact. Newly written port code is
GPL-3.0-or-later. Independent RWin code is outside this archive.

## Reproduce the checkpoint (Python 3 and Git already installed)

The Git branch stores the complete ordered port patch set, tests and upstream
manifest. The standalone checkpoint archive also includes all original source
files offline. A fresh Git checkout can retrieve the exact upstream release
using `python3 tools/port.py fetch`; this verifies the pinned commit, tree and
all 565 blobs before accepting the source directory. No floating dependencies
are used for source retrieval.


From `ports/nautilus` on Linux or on a machine with Python and Git:

```sh
python3 tools/port.py verify
python3 tools/port.py test
python3 tools/port.py prepare --out ../rustexplorer-patched-source
```

On Windows use `py -3` or `python` if `python3` is unavailable.
The test requires an existing GCC-compatible C11 compiler, such as GCC in
an MSYS2 UCRT64 terminal. The tests only build small command-line helpers,
not Nautilus. Preparation does not overwrite existing output; the
upstream files are never changed.

## Состояние

Исходный интерфейс GTK4/Libadwaita, ресурсы, русская локализация и исходные
лицензии сохранены. Патчи исправляют начальные несоответствия Win32, получают Windows Known Folders,
расширяют список дисков и отделяют Linux-specific GIO/portals от Windows.
Четыре пакета больше не требуются в Windows-ветке конфигурации Meson.
Meson configure для Windows UCRT64 прошёл (CI 53126479375), компиляция
C/GTK завершена: 314/314 целей, RustExplorer.exe скомпонован.
Командный запуск --version и 17/17 штатных наборов подтверждены (CI 53136495376).
Проверка настоящего GUI пройдена: Windows CI 53168219178, русская локализация, окно каталога, корректное закрытие (код 0).
Подробности: `../../docs/explorer/nautilus-port-audit.md`.

Checkpoint 0.3 adds native Windows Properties through the system Shell; POSIX UID/GID and chmod editing is not mapped to Windows ACLs. The system Security page handles actual Windows permissions. Runtime Windows verification is pending.

Checkpoint 0.4 replaces the Windows starred-file storage with a local, versioned
GLib key file (single running instance, persistent across relaunch, move/rename
and folder descendants as notified by Nautilus). No GNOME LocalSearch daemon
or TinySPARQL is used on Windows. The original simple folder search remains;
content index and media metadata facets are not implemented yet.
Run `python3 tools/port.py test-glib` with GLib/GIO development files.
Both GLib scenarios passed in Linux and Windows CI.

Checkpoint 0.5 uses native IShellItemImageFactory thumbnails on Windows with
the original Nautilus asynchronous request queue, a two-request concurrency
cap, and 128-entry image cache. No fake thumbnail on extraction failure.
Windows uses the Shell cache rather than GNOME's disk cache. Initial provider
is 256px RGB for images/video/PDF; alpha and higher-DPI tuning need testing.

Checkpoint 0.6 separates the Unix mount-trash traversal from Windows.
Windows Recycle Bin state is queried in a low-priority worker and emptying
uses the system Shell API with confirmation. Native list/restore of recycled
items remains unfinished. No deletion test against a real Recycle Bin was run.
Original gnome-autoar 0.4.5 is pinned and compiled with dependency patches in CI.

Checkpoint 0.7 makes Windows preferences application-local (GLib keyfile
backend), drops required GNOME/Tracker session schemas, uses the native clock
format and locale, and names the Windows build RustExplorer.exe. Original
GSettings Nautilus keys and Linux behavior retained. The GNOME Sushi D-Bus
preview and unsupported external extensions remain disabled on Windows.
Strict GSettings schema validation passed; GUI startup remains unverified.

Autoar dependency patches: compile fix and initial Windows archive path
hardening. The 46 portable path cases pass locally; CI validates the native
library. Symlink/hardlink/special-entry extraction intentionally unsupported
until audited; no claim that the current extraction is a race-proof sandbox.

Windows CI 53126479375 confirmed Autoar compilation and Nautilus Meson
configuration. Blueprint 0.22.2 failed decoding UTF-8 with Windows cp1252;
patch 0013 sets Python UTF-8 mode for the unchanged upstream UI resources.
Subsequent native compilation and the 17 displayless suites succeeded.

Checkpoint 0.8 addresses Windows C and test-fixture compatibility (0014–0016).
CI will retain linked development executables only when native PE x64 output,
Autoar source digest, schema and Russian translation are present. The snapshot
includes the complete corresponding sources and checksum inventory, not the
MSYS2 runtime DLL collection; it is not a standalone distribution.

Runtime audit: `tools/audit-runtime.py` recursively inspects PE imports of the
linked EXE and accompanying DLLs on Windows, records the installed UCRT64
package owners and versions plus DLL hashes, and reports unresolved imports.
It never copies system/runtime DLLs. Runtime-loaded plug-ins and resource data
still require separate testing. Four independent audit logic tests cover cycles,
missing dependencies, reserved system DLL shadowing and import parsing.

CI 53166764012 reproduced an intermittent Windows sharing violation during a
bookmark test's read of an asynchronously replaced file. Patch 0022 adds a
bounded retry in Windows worker I/O and the test polling helper; persistent
errors remain failures and an unreadable initial bookmark file is not treated
as empty. Native repeat verification is pending.

When the native PE dependency inventory is complete, the preview can be sealed
with an explicitly listed runtime and `Start-RustExplorer.cmd`. The launcher
uses an existing MSYS2 UCRT64 prefix, with process-only PATH; it never installs
packages or changes the global Windows configuration. The package inventory
and exact package-install command will be included in `runtime-packages.txt`.
No external runtime libraries are redistributed. Four additional sealing tests
verify the final checksum manifest and rejection of missing/tampered inputs.

CI 53167193228 captured a responsive native 940x600 GTK window containing
both actual Windows drives and the Unicode fixture file. Its final shutdown
check failed because the PowerShell process exit code was unavailable, so the
full smoke is not yet a pass. The runtime import audit succeeded: 73 native
images, 47 package owners, zero unresolved static imports. Patch 0023 bypasses
a GVFS-only network mount for Windows internal-place readiness; native network
discovery remains incomplete. The next smoke uses an owned process handle,
restricted PATH and Russian LANGUAGE to verify actual localization.

**Verified native GUI checkpoint:** [CI 53168219178](https://github.com/vld7wn/rwin/actions/runs/53168219178)
passed both jobs, including 17/17 original displayless suites, 10/10 repeated
bookmark tests, responsive Russian GTK window in 1.207 seconds and exit code 0,
complete static import inventory, and version/missing-runtime launcher checks.
[Verified development artifact](https://github.com/vld7wn/rwin/actions/runs/53168219178/artifacts/18414110856).
This verified GUI preview is not a standalone distribution or fully qualified
port; known limitations and remaining acceptance gates are documented in
`../../docs/explorer/windows-port-acceptance.md`. The exact observed UCRT64
package command is in the preview's `runtime-packages.txt`.

Patch 0024 adds the native Windows Shell Recycle Bin enumeration/restore
adapter. It copies typed metadata and hashes the Shell parsing identity,
re-enumerates actual native items before restoring the selected token, refuses
occupied destinations, invokes the native `undelete` verb without suppressing
Shell confirmations, and checks disappearance plus restored original path.
It does not read or move physical $Recycle.Bin storage. Patch 0024 compiled on Windows but its native fixture test could not find the
exact original path (CI 53190374541). All 17 other displayless suites passed.
Patch 0025 adds the process-local read-only trash URI view, native selection
restore, and diagnostics for the actual Shell original-path metadata.
CI 53191719265: Windows native build and 18/18 displayless suites pass,
10/10 repeated bookmarks, responsive normal directory window and normal exit.
Patch 0026 refuses to infer hidden extensions from display/edit names, adds
monitor event tests for the exact fixtures, and adds a separate GUI trash smoke.
CI 53192363803 passed native tests, monitor changes, both GUI windows and
launcher checks. The captured Russian trash window showed the actual empty bin.
File opening inside the bin, selected
permanent deletion, and exact undo are intentionally not yet enabled.

Patch 0027 adds an experimental native IFileOperation progress sink to capture
Windows' actual returned recycled item at the operation boundary and verify
its opaque token in the actual Recycle Bin. Test: two generations from the
same original path, restored by distinct identities with intact bytes.
Not yet connected to the application or Undo/Redo. CI 53193021858 compiled
but its capture test failed: Shell returned the actual item without verifiable
original metadata in that representation.

Patch 0028 adds a CI-only helper that seeds one real Unicode file and one
folder in the Windows Recycle Bin, opens the original view, requires an actual
window capture, then restores exactly those two objects and checks their bytes
before cleaning the isolated fixtures. No system or user configuration changes.
Pending Windows verification.

Patch 0029 matches the exact Shell-returned identity against the actual
virtual Recycle Bin before reading typed original metadata. It refuses zero
or multiple matches and does not guess by original path/time. The original
view now displays the full original basename, not a Shell path with hidden
file extension. Pending Windows verification.

CI 53194262386 verified patch 0029 (18/18 displayless suites) and the
actual populated Russian trash window. Patch 0030 connects native exact
identity capture to ordinary Windows trash jobs and the original Nautilus
Undo/Redo manager. Redo checks the original file identity before any
selection is touched. A failure stops rather than guessing or permanently
deleting. Native opt-in CI now exercises the ordinary operation and Undo/Redo
manager with unique disposable fixtures; Windows verification pending.

Stage 31 addresses the real-PC missing UCRT64 message. The development ZIP
will offer a first-run download of the exact official MSYS2 runtime packages
with size/SHA-256 and linked DLL SHA-256 checks; no machine-wide installation.
User-local runtime provisioning and a native GUI smoke in a separate path
with spaces are mandatory CI gates. First run requires Internet; subsequent
launches use the local runtime. Pending native verification.

## Stage 32 — verified clean local runtime

[CI 53212607221](https://github.com/vld7wn/rwin/actions/runs/53212607221)
passed both jobs at commit `e66756b5e9ea7bdd0c73f4baf965189b59f02622`.
The actual GTK window, populated Recycle Bin and isolated user-local runtime
window all closed normally (exit 0). Clean local runtime opened a responsive
window in 570 ms on the disposable runner. The [linked development ZIP](https://github.com/vld7wn/rwin/actions/runs/53212607221/artifacts/18429904113)
matches SHA-256 `55daa6cb52c525f69a26d9eceb9999b4b29ec851dcc629b310f85ac9c8415f47`
and all 838 internal hashes. First launch without MSYS2 downloads 74 exact
official packages (~166 MiB); this is not yet a signed standalone release.

## Stage 33 — Windows association type icons (verified CI)

Patch 0032 requests Shell association icons for a bounded set of Windows-specific
file types and Office formats, using only synthetic extension names and
`SHGFI_USEFILEATTRIBUTES`, never the selected path. Keeps custom icons,
thumbnails, folders, mounts, trash and ordinary GNOME themed documents intact.
A main-context cache of 64 entries uses at most two worker requests and a bounded
pending queue; weak file references and themed fallback remain on error.
The provider uses system image list sizes and reconstructs transparent BGRA.
The portable test exercises extension selection and pixel compositing; Windows
also verifies actual Shell icons at 16/32/64 px. The GUI smoke explicitly
requires EXE and DOCX association icons in the GTK cache, both with installed
runtime and clean user-local runtime. No file is launched or modified.
Embedded per-executable icons, shortcut target resolution, association-change
refresh, high-DPI visual acceptance and real-PC performance remain open.
Both jobs of CI 53267382802 succeeded at commit 9dded619562dce5c23fe51e7486c577fc241250c.
Real-PC acceptance remains open.


## Stage 34 — first-run runtime compatibility fix (CI pending)

Real-PC launch of stage 32 failed extracting 465 iso-codes locale aliases
with Windows tar `Invalid argument`; all 465 names match legacy translation
aliases in the exact verified ZIP and each canonical translation is present.
The planner excludes these archive links from tar lists and records their
canonical source paths; the launcher creates ordinary byte copies after all
verified package downloads, before DLL/hash and cache checks. No privilege
change or execution-policy change. Native CI now verifies actual copy bytes
and non-reparse attributes and provisions in a Unicode path with spaces.
The new end-to-end Windows check and real-PC launch are pending.


## Stage 35 — Unicode first-run path compatibility (CI pending)

Stage 34 fixed the 465 translation aliases on the physical PC; the next
failure was a C++ filesystem path-conversion error. CI 53270411520 also
reproduced a Unicode absolute `tar -T` path failure. The bootstrap now uses
an ASCII-relative command-line path from the native current directory for
legacy tools and emits cache-generation progress. Hash verification and the
no-elevation policy remain unchanged. The full Unicode path CI gate stays
mandatory; do not infer a real-PC launch from compilation alone.


## Stage 36 — offline runtime edition (CI pending)

User confirmed the stage 35 preview opened on a real Windows VM after placing
it on C:. The corporate test machine restricts Internet access. The offline
edition retains the exact 74 verified UCRT64 package archives alongside the
preview, not a global MSYS2 installation or development toolchain. A marker
selects bundled-only extraction and SHA-256 checks: no HTTPS fallback on missing
or damaged archives, no elevation, same Unicode-safe helper paths. A dedicated
clean Windows CI replays the verified stage 35 binary, tests a missing archive,
then provisions with invalid process-local HTTP(S) proxies and checks all 74
local package reads and a responsive GTK window. Original package metadata and
license files remain in the archives, and source identities/links are recorded.
This is a user-private test package, not an assertion of cleared public distribution.
