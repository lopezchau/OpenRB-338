---
id: TASK-386
title: Multi-level Undo and Redo for pattern and song edits
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-23T08:15:00Z'
updated_date: '2026-12-23T09:49:00Z'
labels:
  - ui
  - player
dependencies: []
references:
  - crates/orb-ui/src/menu.rs
  - crates/orb-ui/src/link.rs
  - crates/orb-engine/src/seq.rs
  - docs/ui_spec.md
priority: high
type: feature
ordinal: 346800
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Why:** Edit > Undo has one level (docs/ui_spec.md section 18; `Undo` in crates/orb-ui/src/menu.rs), and a step, length, shuffle or 303 Clear edit on the panel forgets it. The user asked for multi-level undo everywhere (2026-12-23). The Song Editor window (the task that depends on this one) needs it for painting and moving patterns.

**What the user agreed (2026-12-23):**
- One history for the whole app, with Undo (Ctrl/Cmd+Z) and Redo (Ctrl/Cmd+Shift+Z), both in the Edit menu, named after the change as now ("Undo Paste Pattern", "Redo Paste Pattern"), greyed when there is nothing to take back. The menu names no shortcut in the plugin, whose editor takes no keys (section 20).
- **Covered:** every pattern edit: Cut, Paste, Duplicate, Clear, the 303, 808 and 909 pattern editors, the randomizers' Apply, and the panel's own edits (step buttons, 303 note and flag buttons, length, shuffle flag, the 303's Clear), which today forget the Undo; Initialize Loop and Initialize Song from Pattern Mode; recording passes (below); later the Song Editor's edits.
- **Not covered:** knobs, faders, switches, tempo, loop points, the pattern selection by itself. They neither make a step nor clear the history. A Duplicate's undo still selects its source again unless a pattern was selected since.
- **One gesture is one step:** a drag across steps, or a drag of the Length value, is one step, as the editors do today. A change that leaves the data as it was makes no step and keeps the Redo steps. Any new step drops the Redo steps.
- **A recording pass is one step.** A pass is everything recorded in song mode from Record on to Record off, however it goes off (the button, Stop, Rewind, Bar down, the song end, the mode switch), all rounds of a loop included. Its undo puts back only the recorded track events: the panel's knobs not recorded stay. A pass that recorded nothing makes no step.
- Undo and Redo are greyed, and their keys do nothing, while Record is on.
- Opening a song, File > New and a radio mode switch clear the history. A Save does not.
- The plugin: one history per instance, without the song parts (it has no song mode). The history is not in the saved state, and the saved state and the parameter ids do not change.

**Design constraints:**
- The track lists live in the engine on the audio thread (`crates/orb-engine/src/seq.rs`: `Pool`, `keep_undo`, `undo_init`, `swap_pool`; `orb_player::Command::InitLoop`, `InitSong`, `UndoInit`; `Garbage::Pool`). The callback must not allocate or free: pools are made and dropped on the UI thread, as task-306 does.
- Undoing a track step must keep the other steps exact: after undo, redo and undo in any order the tracks and patterns equal, byte for byte in a Save, those of that point in the history. Today an Undo of Initialize also loses events recorded after it; with passes as steps that no longer happens.
- Design the track step so that the Song Editor can use it for its own writes to the tracks (a set of events replaced over a range of bars on some tracks).
- Bound the memory: a song's pool holds up to 100000 events. Choose a limit on the steps (and on bytes if snapshots are used), drop the oldest first, and write the numbers in the docs.
- The rules for an undone pattern that a playing row does not select (`Link::set_pattern_unplayed`) still hold.
- The "modified" mark: keep today's rule (the song stays modified after an Undo) unless returning exactly to the saved state is simple to detect. Say in the notes what you chose.
- The web worklet has its own message path to the engine: it must work there too.
- The engine's render of a song with no undo used does not change (the corpus tests).

If something is not settled here and matters to the user, take the simplest reading, say so in the notes and the report, and do not file a Decide task for a small point.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Every covered pattern edit, the panel's own ones included, is one undo step per gesture; a test undoes and redoes a mixed sequence and compares the saved song byte for byte at each point
- [x] #2 Initialize Loop, Initialize Song and a recording pass (several loop rounds included) are one step each, and undoing them keeps the other steps exact
- [x] #3 Undo and Redo are in the Edit menu with names and, outside the plugin, shortcuts; greyed with nothing to do and while Record is on; the history is cleared by opening a song, File > New and a radio switch
- [x] #4 The audio callback allocates and frees nothing for undo or redo, the memory is bounded, and the limits are documented
- [x] #5 It works in the standalone app, the web app and the plugin (patterns only there); plugin state and parameter ids are unchanged; the corpus tests pass
- [x] #6 docs/ui_spec.md (section 18 and every place that says one level) and the keyboard help describe the new behavior
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Engine (orb-engine/src/seq/steps.rs): the sequencer keeps track steps by id. A step is a pool made on the UI thread; it takes the track lists before the change, and undo and redo are the same O(1) swap of that pool with the song's. A recording pass opens a step at Record on and closes it in set_record(0), the one place every record off goes through (the song end too). A track write during a pass closes the pass first, so the steps nest never. The engine reports each step as kept or empty. Released pools wait in the sequencer and go to the garbage queue when it has room.
2. orb-player: Command::InitSong/InitLoop take a TrackStep; TracksSwap(id), TracksForget(id), RecordPass(TrackStep) replace UndoInit; Snapshot has steps_done and steps_kept; wire.rs carries them to the web worklet.
3. orb-ui/src/history.rs: the history (undo, redo, limits, gestures, pending track steps), owned by Link, which sees every pattern edit and every record command in the order it sends them. Panel edits become steps in Link::forward; one pointer press is one gesture.
4. App: undo, redo, can_undo, menu items, Shift+Cmd/Ctrl+Z, the editors' drags extend the step. Several patterns can wait as unplayed (Link::set_pattern_unplayed). The worklet's restart drops the track steps only. The plugin keeps the history over a closed editor window.
5. Tests: engine unit tests, no_alloc, wire and web loopback, history unit tests, a mixed sequence byte for byte, recording passes by each way out, the plugin; docs (ui_spec 18 and the one-level places, web.md, song_load.md, README), key help.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-abdea6c6454f8d559

Built as planned. Engine: crates/orb-engine/src/seq/steps.rs (steps by id, one pool each; Engine::track_step, Engine::swap_step, Sequencer::begin_pass; set_record ends a pass, so every way out of recording does). Player: Command::InitSong/InitLoop/RecordPass carry a TrackStep, TracksSwap(id), TracksForget(id); Snapshot.steps_done and steps_kept. UI: crates/orb-ui/src/history.rs, owned by Link; the panel's edits become steps in Link::forward.

Order of a recording against the edits made meanwhile: the UI places the pass where it sends Record off, or where the snapshot reports it when the engine ended it (song end). Pattern steps in between do not touch the tracks, so either order gives the same song. A write to the tracks ends the pass on both sides first and starts another one after it.

For task-387: a write to the tracks goes through Link::track_step(name, command), with a command whose engine side is Engine::track_step(step, write).

Choices where the spec left room:
- Limits: 200 steps, 64 of them with track lists (800 kB reserved each, 51.2 MB at most), undone steps included; the oldest go first.
- Modified mark: today's rule, the song stays modified after Undo and Redo, also when it is back to the saved state.
- An Initialize command while recording parts the recording into a step before it and one after it.
- A recording that only repeated the values the tracks held makes no step.
- An undo of a recording applies only the controllers whose value at the position changes, so a knob moved by hand and not recorded stays.
- Names of the panel's edits: Edit Pattern, Pattern Length, Pattern Shuffle, Clear Pattern. The status line adds the pattern (in A2) when the row shows another one.
- Plugin: the history goes on when the editor window is closed and opened again; a restored state, New and Open clear it.
- Web: an audio restart (iOS) drops the steps with track lists and those reachable only through them; the later pattern edits can still be undone.

Behavior that changed: Undo during a recording did select a Duplicate's source and record it; now Undo is disabled while Record is on (the spec), and its test is replaced by undo_does_nothing_while_record_is_on.

Found while testing: a gesture whose first write changed nothing would have joined the step before it (fixed, unit test a_gesture_is_one_step). Shift+Ctrl/Cmd+Z is taken before Ctrl/Cmd+Z, because a key with Shift also matches Undo's.

Cost on a song of 99000 events (release, seq::tests::init_cost): copy 0.07 ms, comparison under 0.01 ms, undo 0.09 ms.

Tests: cargo test --workspace 1506 pass, 0 fail, 9 ignored; after two clippy fixes in test files, tests/history.rs (10) and tests/wired.rs (45) again. ORB_CD_ISO, ORB_THIRDPARTY_* and ORB_REAPER were not set, so those tests skipped. Not run: the app in a window, the page in a browser, the plugin in a host.

AC evidence. 1: orb-ui tests/history.rs a_mixed_sequence_goes_back_and_forth_byte_for_byte (18 steps, 36 steps back and on, then a walk of up to 200), a_press_on_the_panel_is_one_step, a_hihat_and_the_one_it_clears_are_one_step; wired.rs the_panels_pattern_edits_are_steps_and_a_new_song_and_an_open_clear_them. 2: history.rs a_recording_is_one_step_however_it_ends (button, Stop, Rewind, Bar down, mode switch, MIDI, song end; three loop rounds), edits_made_while_recording_keep_their_order; engine seq::tests. 3: menu.rs the_undo_item_names_its_command_and_ctrl_z_runs_it, wired.rs undo_does_nothing_while_record_is_on, history.rs a_radio_switch_clears_the_history. 4: orb-player no_alloc.rs, history.rs unit test the_limits_drop_the_oldest_steps, docs/ui_spec.md section 18. 5: orb-player web_loopback.rs (the web player and the worklet's host equal the native player), clippy for wasm32, orb-plugin editor.rs the_history_outlives_the_window_and_not_the_song; the state's fields and the parameters are untouched; corpus_golden 4 pass. 6: docs/ui_spec.md, song_load.md, web.md, README.md, key_help.rs.

Review round 1.
1. Real, fixed: Link::reset_view clears the history always. It runs only when the plugin's revision changed (load, New, state restore); a change of the mod does not change the revision, so it keeps the history. App::embed_new_song is gone. Test: orb-plugin editor.rs a_restored_state_clears_the_history_and_a_mod_keeps_it.
2. The long string in seq/tests.rs is split.
3. docs/ui_spec.md section 18 and wire.rs say that the web worklet makes the step's pool as it decodes the command, on the rendering thread between quanta.
4. Real, fixed. With no report from the engine, Undo stayed grey for all steps, and 15 unreported steps cleared the history. Now a pending step can be undone: the engine takes the commands in order, and the swap of a step it did not keep does nothing. Only a recording that goes on greys Undo. The snapshot reports the last 128 steps as bits (Snapshot.steps, replacing steps_done and steps_kept); a step too old for the report stays in the history, where at worst its undo does nothing. new_id clears nothing.
Natively without an output device Controller::poll now applies the queued commands and publishes the result without sound (Audio::idle). Before, Initialize without a device never reached the engine, nor the saved file.
Remaining limit: on the web before the first gesture or with a dead context, and natively with a stream that stalled but was not lost, a track edit reaches the shown and saved tracks only once the engine runs again. For task-387: the Song Editor would not show its edits in those cases. The first press on the page starts its audio.
Tests: orb-ui history.rs undo_works_while_no_audio_runs (61 steps with no engine call, then the save compared with that of a running engine), without_a_device_the_tracks_are_edited_and_saved; control.rs without_a_stream_the_commands_are_applied; history.rs unit test unreported_steps_can_be_undone; the_report_tells_the_last_128_steps.
cargo test --workspace: 1512 pass, 0 fail, 9 ignored; clippy native and wasm32, nightly fmt clean.

Review round 2.
1. Real, fixed. An undo before the report of an empty step forgot the steps that step had dropped. The one stash is gone: each step keeps what it dropped until the engine or the end of its gesture tells that it is real. An empty one is taken out from wherever it is, and what it dropped goes to the next later step, or back to Redo when there is none (History::remove). The engine is told to forget a track step only then. Steps not reported do not count for the limits of 200 and 64, but there are never more than 96 track steps in all (the engine has 128 pools).
Tests in history.rs: the review's case; late_reports_give_the_history_of_immediate_ones, 4000 random sequences of 80 operations on a model of the engine, reports late, partial or hardly ever, against immediate ones: the undo and redo lists, the song and the steps the engine holds are equal (0.1 s). tests/history.rs has the same with the real engine, 24 sequences of 60: steps, names, tracks and the saved bytes are equal (about 6 s for the file).
2. Solved as preferred. processor.js calls the new export orb_idle after each message when no quantum ran for 200 ms; Host::idle applies the commands, posts the snapshot and the changed tracks and frees the pools let go of. It renders nothing and does not start or move the song. A message handler and a quantum share the worklet's thread, so it never runs inside one. A burst of messages is applied after 16 with a step at the latest. The idle snapshot has its own wire tag (5), so the recovery does not take it for a rendering worklet. This closes on the web the limit reported for task-387 in round 1. What stays: a native stream that stalled but was not lost; and an audio restart (a context that ran and does not resume) still loses the track steps, as docs/web.md section 4.1 says.
Tests: web_loopback.rs commands_are_applied_while_the_context_is_suspended (then the same samples as natively), a_burst_of_undo_steps_is_applied_as_it_arrives.
Seen in Brave (extension, Chrome 159, a local release build): the context held suspended from its creation by a patch in the page, the gesture listeners blocked. No quantum ran (worklet statistics null), the frames went 4096 to 7168 over a pattern choice, Song mode and Initialize Song, nothing stayed unapplied, tick 0. The Edit menu offered Undo Initialize Song. After Undo, Redo, an empty second Initialize Song and Undo, then a gesture that let the audio run, the menu had Undo grey and Redo Initialize Song, and the song played. Not seen: the memory of the worklet, Safari, Firefox, an iPhone.
3. settle() treats a report too new to tell the same way for a recording and for any other step: the step stays as a real one and is no longer pending.
4. Nothing uses Snapshot.frames as a clock: link.rs and web.rs compare it with a mark (newer than), the worklet sends a snapshot when it changed, and state() and the test page print it. The count in Audio::idle stays, because these comparisons need it; the field's comment says so.
cargo test --workspace: 1518 pass, 0 fail, 9 ignored; clippy native and wasm32, nightly fmt clean. The variables of the CD image, the third-party folders and REAPER were not set.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Edit > Undo and the new Edit > Redo (Shift+Ctrl/Cmd+Z) go through one history of the open song: every pattern edit (the panel's own included), Initialize Loop and Song, and each recording, one step per gesture or recording. At every point of a mixed walk of undos and redos the save is byte for byte the one of that point, and a step that changed nothing leaves no trace however late the engine reports it. 200 steps, 64 with track lists (51.2 MB; at most 96, 76.8 MB, with unreported ones). It works also while no audio runs, on the web before the first gesture too (seen in Brave). In the plugin: pattern steps only, not in the state, kept over a closed editor window, cleared by a restored state. Workspace tests 1518 pass, corpus unchanged. Branch worktree-agent-abdea6c6454f8d559, one commit. Not run: the app in a window, the plugin in a host; the tests that need the CD image skipped in the agent's runs.
<!-- SECTION:FINAL_SUMMARY:END -->
