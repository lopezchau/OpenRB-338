---
id: TASK-387
title: 'Song Editor window: arrange the patterns on a timeline'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-23T08:15:00Z'
labels:
  - ui
  - player
dependencies:
  - TASK-386
references:
  - crates/orb-ui/src/editor_frame.rs
  - crates/orb-ui/src/menu.rs
  - crates/orb-engine/src/seq.rs
  - docs/RBS42.txt
  - docs/ui_spec.md
priority: high
type: feature
ordinal: 347800
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Why:** arranging a song today means recording pattern changes live. The user designed a Song Editor window (sketch and notes, discussed and agreed on 2026-12-23): a timeline of the four pattern sections where patterns are painted, moved and erased.

**What a bar is in the song data.** Each device track (303-1, 303-2, 808, 909) has controller 0 (section on/off) and controller 1 (pattern 0..31), both taking effect at bar lines (768 ticks). "A pattern on a bar" is the state chased to that bar: on, and the pattern. "No pattern" is off. A state holds until the next event, up to bar 999: a song has no end, so an edit of a range must put the former state back after it. Painting writes on plus the pattern; erasing writes off. The song stays a normal .rbs file. Drop events that change nothing only inside the edited range. Songs from other tools may have such events off a bar line: show the state the engine plays in each bar, and do not change them outside an edited range.

**The window**
- Opened from the Edit menu ("Song Editor..."), in song mode only: greyed in pattern mode. A switch to pattern mode hides it, and back to song mode shows it again. Standalone and web apps, not the plugin (no song mode).
- Fixed height, resizable width; the least width shows every toolbar button. It follows the look of the pattern editors (crates/orb-ui/src/editor_frame.rs).
- From the top: the toolbar, the bar ruler with the loop range, four tracks named 303-1, 303-2, 808, 909, each with M and S at the left, then the scroll row.

**Tracks**
- Consecutive bars of the same pattern are one group, with no vertical line inside. The pattern's name (A1..D8) is at the group's first bar and then at the ruler's numbered bars (5, 9, 13...), left out where it would touch the group's first name. A bar with no pattern is empty.
- The loop range is highlighted on the ruler and over the tracks; dimmed while Loop is off.
- The playhead is a vertical line over the tracks with a marker at the ruler.
- **M** is the mixer channel's mute (the same state as the panel's mixer button; saved in the song, never automated). **S** is a new solo for listening only: not saved, not recorded, not in an export; it does not change the M states. With any S on, only the soloed sections are heard; several can be on. It is cleared by opening a song or File > New.

**Ruler**
- It shows a number every 4 bars (1, 5, 9...). A click sets the song position to that bar, also while playing, as the panel's bar arrows do. A drag sets the loop range, whole bars, at least one; a drag of a loop end resizes the range. A small movement threshold separates the two. The Loop switch is not changed.

**Scrolling**
- The scroll row is a left arrow, the number of the first visible bar (it can be typed or dragged), and a right arrow. There is no scroll bar. The arrows, the number, the trackpad and the wheel move the view only, never the song position, over all 999 bars.
- During playback the view follows the playhead until the user scrolls; it follows again at the next Play or ruler click. A drag past the edge of the tracks scrolls the view.

**Toolbar**
- The pattern selector (A1..D8, a pop-up of the four banks): the pattern that paint uses, one for all tracks.
- The edit modes, one at a time:
  - **Select and move.** A click on a bar with a pattern selects it; a double click selects its group; a drag that starts on an unselected bar (with a pattern or empty) selects a rectangle of bars and tracks, empty bars included. A drag of the selection moves it horizontally only and overwrites the target, its empty bars too, leaving the former place empty. Alt+drag copies. Never between tracks: A1 of 303-1 is not A1 of 303-2.
  - **Paint.** A click or drag writes the chosen pattern, overwriting, within the track where the drag started. With no button down, the bar under the pointer shows what would be painted. Shift+click fills from that bar to bar 999. Holding Alt picks instead.
  - **Pick.** A click on a bar with a pattern chooses its number, then the mode is Paint.
  - **Eraser.** A click or drag erases within the track; Shift+click erases from that bar to bar 999.
- Copy, Cut, Paste, Clear, for the selection (Delete or Backspace clears too). Paste goes to the start of the selection, else to the song position, on the tracks it was copied from; bars past 999 are left out. The clipboard is the system clipboard, as JSON, as for patterns (crates/orb-ui/src/pattern_json.rs), with its own type, so a pattern pasted here or bars pasted into a pattern editor are refused with a status message.
- While the window is focused, Ctrl/Cmd+C, X and V are the Song Editor's; otherwise they stay the pattern commands. On the web page use the browser's copy, cut and paste events as the pattern commands do.

**Rules**
- Patterns only: knob automation stays where it is when patterns are moved, copied or erased (the user's decision for the first version).
- Every edit is one step of the multi-level undo (the task this one depends on), one per drag. A drag is written when it ends, or in a way that still gives one step.
- Editing works while playing: a change of the bar that plays takes effect at the next bar line and does not restart or silence other sections. Editing is off while Record is on (the tools greyed), unless a simple correct rule is found; write what you chose.
- Patterns shorter than 16 steps need no special handling: in song mode they run across bars and restart only at a change of the pattern number, a start, a jump or the loop's wrap, as the original does. Do not change the engine for it. Describe it in the docs.
- The engine's render of an unedited song does not change (the corpus tests).

**Not in this task:** inserting and deleting bars, zoom, moving automation, a mark where a short pattern restarts.

**Branch:** the user reviews the window before it reaches main. It is merged into the branch `song-editor`, not into main.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The window has the layout, toolbar, ruler, tracks and scroll row described, opens in song mode only, and hides and returns with the mode
- [ ] #2 Select and move, paint, pick, eraser, copy, cut, paste and clear work as described, up to bar 999, with tests on the track events they write and on the state after the edited range
- [ ] #3 Each edit is one undo step and undo gives the former saved song byte for byte
- [ ] #4 The ruler sets the song position and the loop range; the arrows, the bar number, the wheel and the trackpad move the view only
- [ ] #5 M is the mixer's mute; S is a listening-only solo that is not saved, recorded or exported
- [ ] #6 Knob automation and events outside the edited range are untouched; the corpus tests pass
- [ ] #7 It works in the standalone and web apps; docs/ui_spec.md has a section on it and the keyboard help lists its keys
<!-- AC:END -->
