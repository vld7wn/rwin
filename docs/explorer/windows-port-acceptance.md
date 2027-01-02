# RustExplorer — Windows acceptance gates

Scope: original Nautilus 51.2 C/GTK4/Libadwaita port, not the historical Rust UI. Upstream resources and copyrights remain intact. RWin integration and main are out of scope for this preview.

| Gate | Evidence / next required verification |
| --- | --- |
| Source identity | Frozen 565 upstream Git blobs, exact tag/commit/tree; ordered patches apply. |
| Build | Windows UCRT64 native x64 PE, 314/314 targets; original displayless suite 17/17; bookmark suite 10/10 repeated checks. |
| Launch | PASS — CI 53168219178: responsive Windows GTK window, C:/D: drives and Unicode fixture visible, startup 1207 ms, normal exit code 0. |
| Localization | PASS — 124 compiled locales; Russian GUI screenshot shows original translated sidebar/title in CI 53168219178. |
| Runtime | 70 imported UCRT64 DLL names, 47 package owners, zero unresolved static imports. Runtime-loaded plug-ins/resources need feature testing. Clean-PATH GUI launch and launcher version/missing-runtime checks PASS; CI 53212607221 additionally confirms a first-run downloaded user-local runtime and actual GUI exit 0 without installed MSYS2 on PATH. No global installation or PATH changes. |
| File operations | Original displayless copy/move/rename/link/archive and undo tests run; verify interactive GUI, permission failures, paths exceeding MAX_PATH, removable drives and long Unicode names. Guard against reparse traversal; adversarial concurrent modification audit still open. |
| Favorites/bookmarks | Persistent store and native bookmark repeat tests pass; verify actual application relaunch, move/rename and external changes. External moves outside the application's notifications lack verified persistent identity. |
| Search | Original simple folder search; Windows indexing, facets/media metadata, content search not completed. |
| Recycle Bin | Native list/restore adapter and process-local original GIO trash view compiled; 18/18 suites pass in CI 53191719265. Exact-name, collision protection, monitor events and actual empty trash-window checks PASS in CI 53192363803. PASS CI 53194262386 — populated real Russian trash window and exact fixture cleanup; two native generations at the same path captured and restored correctly. PASS CI 53198347887 — ordinary Nautilus trash job and Undo/Redo/Undo with exact per-generation native identities, file/nested bytes and refusal of externally replaced path. GUI key interaction and large selections await real-PC acceptance; permanent selected deletion and deleted-folder contents still open. Check on a disposable account/fixture only. |
| Icons & thumbnails | Original GTK theme and native shell thumbnail provider; Stage 33 candidate: bounded async Windows association icons for selected Windows-specific and Office types, native and GUI CI gates pending. Embedded per-file icons, full visual/DPI/preview coverage still need verification. |
| Network | Windows path/mapped drive adaptation; native network discovery remains open, no GVFS daemon requirement. |
| Visual & resource acceptance | Compare original GTK layout in both themes and at 100/125/150/200% DPI on real Windows; measure startup, idle/copy/search CPU, memory separately on real PC and VM. |
| Distribution | GPL/LGPL corresponding source and notices for all included components; runtime libraries not included in current package. Trusted Authenticode certificate, timestamping and signature verification required before release. SmartScreen behavior cannot be guaranteed. |
| RWin safety | No shell registration, explorer.exe replacement, system registry changes or elevated launch. Separate opt-in reversible integration after standalone acceptance. |

## User-side verification only after preview gates pass

- Extract the exact verified ZIP to a normal non-system folder; no overwrite of stock Explorer or default application registrations.
- Use the included process-local launcher. If compatible UCRT64 is absent, it offers first-run verified packages in the application folder only (Internet required once); do not change global PATH or Defender.
- Open a temporary folder, inspect the original layout and Russian localization, use non-sensitive sample files for normal file operations, test both light/dark modes and record any problems.
- Do not use valuable files for unfinished Recycle Bin restoration, race/ACL tests, or other known limitations. Leave Windows Defender and SmartScreen enabled.
