---
id: TASK-385
title: >-
  Plugin: NiceEguiApp::editor_closed is never called, so its cleanup does not
  run when the window closes
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-22T16:47:00Z'
updated_date: '2026-12-22T17:55:00Z'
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
- [x] #1 A closed window restores the document's patterns (OrbParams::restore_unsaved) and runs the drag cleanup exactly once, shown by a test that drops the EditorApp without calling editor_closed; it deletes no clips
- [x] #2 docs/plugin.md and docs/ui_spec.md describe the path that really runs
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. EditorApp: doc-hidden pub with new/set_panel/set_clips (test hooks); one close() run by editor_closed or Drop, once (closed flag, reset by build), every step under guard. 2. Test in tests/editor.rs at the real close: VST3 IPlugView::removed on a stand-in window that holds the real EditorApp; first run it without Drop to see it fail. 3. Check reopen, thread and gesture cases; FxApp. 4. docs/plugin.md, docs/ui_spec.md.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a17422eece7be91d5 (base 6325b6e).

Cause confirmed in the sources: nice-plug-egui 0.6.0 declares NiceEguiApp::editor_closed and calls it nowhere; nice-plug VST3 removed() drops the window, and with it the app.
Fix: EditorApp::close (once, a closed flag that build resets), run by Drop and by editor_closed; every step under guard; the app is taken with take().
Test tests/editor.rs close::closing_the_window_ends_the_editor_once: IPlugView::removed on nice-plug's VST3 wrapper, a stand-in plugin and window holding the real EditorApp, an overlay playing and a knob held. Without the Drop (run before adding it) it failed with "the engine plays the base again"; with it, passes. Second case: editor_closed first, then a new unsaved pattern and a new old clip folder; the drop restores and sweeps nothing again. The clips folder is a tempdir (EditorApp::set_clips); the user's is not swept by the new test.
Reopen: one window per instance (attached ignores a second one). baseview defers the drop only if the window is closed from inside its own callback; a late closing could take back a new window's overlay only if the user rolled it while the old callback still ran (needs a modal loop inside our callback; we run none). drag::editor_closed is per UI thread (Windows JOBS), so it cancels posted drags of any window there; a drag waits one 0 ms timer with the button held. No code for either (read, not tested).
Threads: on X11 the drop is on the window thread while the main thread waits; the closing takes only OrbParams::main (not held across removed; the command push does not block), drag::editor_closed is a no-op there. Read, not run on X11.
Gesture: Gestures ends by the panel's drop, once (the test requires one begin/end).
FxApp::editor_closed only drops fields, which the app's drop does anyway: nothing is skipped, left as it is.

Review round 1 (2026-12-22). The supervisor changed criterion 1 and decided to remove the clip sweep from the closing: it never ran at a close in a release, so running it would be new behavior (deleting every dragged-out clip older than 10 minutes at each close, while a host may keep a reference to the file; docs/plugin.md section 12, REAPER unchecked). The sweep at the next drag-out (write_temp) is unchanged. This replaces what the notes above say about the sweep, EditorApp::set_clips and the old-folder check.
The test runs itself in a child process with a temporary folder of its own (TMPDIR/TMP/TEMP), puts a clip folder backdated by 2*KEEP there and requires it to survive the close; with a sweep put back into close() it failed with "no clip is deleted". The drag cleanup is counted by drag::closes() (doc-hidden, per thread), since drag::editor_closed does nothing off Windows.
instance.rs comment on collect_garbage corrected. Sound: the garbage consumer is in Player, inside OrbParams' Mutex<Main>, so one thread consumes at a time; the boxes are Send; only the process side must not free. On X11 the panel's own edits already call send from the window's thread.
docs/plugin.md: the threads bullet names the gesture's endEdit from the window's thread; the closing also runs for a window whose opening failed.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
A closed plugin window now runs the editor's closing: Drop of EditorApp restores the randomizer's overlay to the document's patterns and cancels posted drags, once; it deletes no clips. docs/plugin.md ("Closing the editor") and docs/ui_spec.md describe it. Branch worktree-agent-a17422eece7be91d5, one commit. The new test fails without the Drop, and with a clip sweep in the closing. Checks: cargo test -p orb-plugin, clippy all targets and wasm32 (orb-web, orb-worklet), nightly fmt check. The whole workspace passed (1481, 9 ignored, ORB_CD_ISO unset) on the first round's code. Not tried in a DAW, on Windows or on Linux.
<!-- SECTION:FINAL_SUMMARY:END -->
