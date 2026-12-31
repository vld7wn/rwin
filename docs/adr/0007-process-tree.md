# 0007 — Process tree (v0.6.0)

The first functional expansion of Processes restores the independent Rust patch from the companion development session. Existing Clear/Acrylic/Solid material, themes, performance and details tabs stay unchanged. F8 or the mode control toggles flat list and a parent/child forest. A child only joins a parent whose verified process identity predates the child. Collapse state uses PID and creation time, not PID alone. Filtering retains ancestors, temporarily expands matching paths, and restores collapse state when cleared. Sort order applies to siblings. Rendering remains limited to visible rows. Selection and process termination still refer to one verified process, never an entire branch. No service, dependency, driver, privileged query, or additional graphics loop is added.

The next steps are application groups with aggregate metrics (distinct from the parent/child tree), icons, contextual process actions, detailed process properties, and additional resource counters. Do not copy upstream implementation or artwork; preserve MIT and original RWin design.

Regression checks cover sorting, filter context, PID reuse, unknown parent identity, collapse toggling and native UI smoke in Windows CI. Actual visual behavior and tree-mode resource consumption remain to be verified on the user's Windows test VM.
