---
id: TASK-385
title: >-
  Plugin: NiceEguiApp::editor_closed is never called, so its cleanup does not
  run when the window closes
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-22T16:47:00Z'
updated_date: '2026-12-22T17:12:00Z'
labels:
  - player
  - ui
milestone: m-7
dependencies: []
references:
  - crates/orb-plugin/src/editor.rs
  - crates/orb-plugin/src/fx_editor.rs
  - docs/plugin.md
priority: medium
type: bug
ordinal: 345800
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Found during task-384, from the sources only (not reproduced in a host): nice-plug-egui 0.6.0 declares NiceEguiApp::editor_closed (src/lib.rs) and calls it nowhere, and neither egui-baseview 0.9.0 nor nice-plug 0.4.2 does. A closed window drops the app (IPlugView::removed drops the window, which drops UserAppWrapper and the EditorApp in it), so only field drops run. This is easy to misread, since nice-plug keeps the plugin's editor object alive: that object is our OrbEditor (or FxEditor), whose open makes a new EguiEditor per window (create_egui_editor) and drops it on return, so the window's UserAppWrapper holds the last Arc of the app. On X11 the drop runs on baseview's window thread while the main thread waits in removed() (docs/plugin.md, "Host gestures", known limits): the cleanup must not wait for the main thread.

What EditorApp::editor_closed (crates/orb-plugin/src/editor.rs) does and a real close therefore skips: OrbParams::restore_unsaved (the randomizer's overlay ends with the editor, task-379: until the next opening the engine keeps playing the overlay), drag::editor_closed and the sweep of old clips. The panel, the clock and the probe are dropped anyway; an open host gesture ends by Gestures' Drop (task-384).

Likely fix: a Drop of EditorApp that runs the same cleanup, once, under guard. docs/plugin.md section 10 ("No panic reaches the host") and docs/ui_spec.md (the randomizer) name editor_closed and need the correction. crates/orb-plugin/tests/edit_value.rs shows how to run IPlugView::removed on a stand-in window.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A closed window restores the document's patterns (OrbParams::restore_unsaved) and runs the drag and clip cleanup exactly once, shown by a test that drops the EditorApp without calling editor_closed
- [ ] #2 docs/plugin.md and docs/ui_spec.md describe the path that really runs
<!-- AC:END -->
