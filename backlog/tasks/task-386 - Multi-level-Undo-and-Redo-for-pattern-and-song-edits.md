---
id: TASK-386
title: Multi-level Undo and Redo for pattern and song edits
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-23T08:15:00Z'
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
- [ ] #1 Every covered pattern edit, the panel's own ones included, is one undo step per gesture; a test undoes and redoes a mixed sequence and compares the saved song byte for byte at each point
- [ ] #2 Initialize Loop, Initialize Song and a recording pass (several loop rounds included) are one step each, and undoing them keeps the other steps exact
- [ ] #3 Undo and Redo are in the Edit menu with names and, outside the plugin, shortcuts; greyed with nothing to do and while Record is on; the history is cleared by opening a song, File > New and a radio switch
- [ ] #4 The audio callback allocates and frees nothing for undo or redo, the memory is bounded, and the limits are documented
- [ ] #5 It works in the standalone app, the web app and the plugin (patterns only there); plugin state and parameter ids are unchanged; the corpus tests pass
- [ ] #6 docs/ui_spec.md (section 18 and every place that says one level) and the keyboard help describe the new behavior
<!-- AC:END -->
