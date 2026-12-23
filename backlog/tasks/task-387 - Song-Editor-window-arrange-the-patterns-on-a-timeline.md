---
id: TASK-387
title: 'Song Editor window: arrange the patterns on a timeline'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-23T08:15:00Z'
updated_date: '2026-12-23T11:50:00Z'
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
- [x] #1 The window has the layout, toolbar, ruler, tracks and scroll row described, opens in song mode only, and hides and returns with the mode
- [x] #2 Select and move, paint, pick, eraser, copy, cut, paste and clear work as described, up to bar 999, with tests on the track events they write and on the state after the edited range
- [x] #3 Each edit is one undo step and undo gives the former saved song byte for byte
- [x] #4 The ruler sets the song position and the loop range; the arrows, the bar number, the wheel and the trackpad move the view only
- [x] #5 M is the mixer's mute; S is a listening-only solo that is not saved, recorded or exported
- [x] #6 Knob automation and events outside the edited range are untouched; the corpus tests pass
- [x] #7 It works in the standalone and web apps; docs/ui_spec.md has a section on it and the keyboard help lists its keys
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. orb-engine: a range write of the pattern tracks (seq/bars.rs): runs {row, start bar, end bar, cell}, former state restored after each range, only controllers 0 and 1, room checked before anything is changed; applied through Engine::track_step, live values follow only for on/pattern that changed at the position. A listening-only solo mask on Frame, read only by the mixer update. Unit tests, among them a random comparison with a per-bar model.
2. orb-player: Command::Bars(step, runs) and Command::Solo(mask), room for the garbage, wire codes, worklet step count, loopback and no-alloc tests.
3. orb-ui: song_editor.rs (window, view, modes, selection, playhead, scroll row, M and S), Link (solo, pending edits), menu entry, focus and key routing, clipboard JSON song-bars-v1 (rbs::json + schema), settings (place, width), key help.
4. Tests: crates/orb-ui/tests/song_editor.rs on a real player (events written, state after the range, undo byte for byte, ruler, view, M/S, clipboard), JSON tests, settings tests.
5. docs: ui_spec section 29 and 16/17/18, song_json.md, web.md where touched. Screenshots, checks, corpus.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-ad980563258257cd9 (based on f486c63).

**Code.** The window is crates/orb-ui/src/song_editor.rs; the writes are Sequencer::write_bars (crates/orb-engine/src/seq/bars.rs), sent as Command::Bars with the track step of task-386, so each edit is one step of the history. Solo is Frame::solo, read by the mixer update only (Command::Solo). The clipboard document is crates/rbs/src/json/bars.rs and schema/bars-v1.json.

**Choices where the description left room** (all in docs/ui_spec.md section 29):
- A click on an empty bar selects nothing; a click inside the selection selects that bar.
- Paint strokes and moves show their result while dragging and are written at the release, as one step. A stroke paints every bar it passes.
- Pasted and moved bars are the selection after it. Moved bars past bar 999 are left out, as pasted ones.
- A ruler click back turns Record off, as the Bar arrow down does. A loop range change is no undo step.
- While Record is on the modes, Cut, Paste and Clear are grey; Copy, the ruler, the scroll row, M and S work.
- Solo stays on when the window is closed or hidden; the status line says so. Unheard tracks are dim.
- Edit > Paste Pattern is always the pattern's, also with the Song Editor focused; Ctrl/Cmd+V is then the window's.
- An edit the event pool may have no room for is refused whole, with a status message.

**Failed on the way.** An erase from bar 1 left redundant events: the range start is now chased at tick 1 at least (found by the random model test). The scroll arrows stopped repeating after 0.8 s with Sense::click: they sense drags too.

**Tests.** crates/orb-ui/tests/song_editor.rs, 17 tests; seq/bars.rs unit tests with a 300-round random model; frame solo test; player no_alloc, wire and web_loopback entries; min_window; the plugin's Edit menu has no Song Editor item; songjson schema test. cargo test: 1545 passed, 0 failed, 9 ignored (ORB_CD_ISO and the third-party folders not set, so their tests skipped). clippy native and wasm clean, nightly fmt clean. orb compare: 176 of 176 equal.

**Web check.** scripts/build-web.sh, the page driven in a headless Chrome with a scratch profile: song mode, the menu item, erase drag, selection, the browser's copy event (bars JSON written), ruler click, paste event, Backspace, loop drag, S, play, wheel, Undo's name. The clipboard events were synthetic, so the system clipboard was not touched. Not checked: Safari, Firefox, touch, a real trackpad, listening by ear.

**Evidence per criterion** (tests in crates/orb-ui/tests/song_editor.rs unless named):
- AC 1: the_window_is_there_in_song_mode_only, a_group_has_its_name_at_its_start_and_at_the_numbered_bars, the_place_and_the_width_are_saved, min_window the_song_editor_fits_the_smallest_main_window, screenshots.
- AC 2: a_paint_writes_what_changes_and_the_state_after_it, clicks_select_and_pick, edits_end_at_bar_999, a_paste_may_leave_tracks_out, a_drag_past_the_edge_scrolls_and_stays_one_step, the_clipboard_is_the_windows_while_it_has_the_focus; unit tests of seq/bars.rs.
- AC 3: every_edit_is_one_step_and_changes_only_its_bars (saved bytes after each undo and redo).
- AC 4: the_ruler_sets_the_position_and_the_loop, the_scroll_row_and_the_wheel_move_the_view_only, the_view_follows_the_playhead_until_the_user_scrolls.
- AC 5: m_is_the_mixers_mute_and_s_is_for_listening_only, the_solo_outlives_an_audio_restart, solo_silences_the_other_channels_only_in_the_mix.
- AC 6: every_edit_is_one_step_and_changes_only_its_bars, the random model test, corpus_golden and orb compare.
- AC 7: the web check above, docs/ui_spec.md section 29, key_help.rs group "Song Editor".

**User review, round 1 (2026-12-23).** Changed as asked:
- A box has a notch in its top and bottom edge at each bar line inside it (song_editor.rs, Span): 6 points wide, 4 deep, laid out in whole pixels, so all are alike at 1x, 1.25x, 1.5x and 2x. The fill is a mesh of the outline, since egui fills convex paths only. Only the bars in view and one on each side are drawn, so a box cut by the view's edge has the right notch there. The paint preview, a move and dimmed tracks use the same shape.
- An empty pattern (link::is_empty_pattern, Duplicate Pattern's test) has no fill, a dashed outline of the same shape and a dimmer name. The empty patterns are worked out again only when Link::pattern_rev changes.
- M and S have no tooltips. The cursor over the ruler is the I beam, at a loop end the horizontal resize arrows, both also through the drag.

Chosen: the dashes start anew in every bar, so they do not run when the view scrolls; Paint's preview of an empty pattern is dashed and unfilled too; the eraser's preview stays a plain rectangle; an empty pattern's name on a dimmed track is as dim as the others there (dimmer was not legible).

New tests: the_boxes_follow_the_patterns_steps, m_and_s_have_no_hint, the_rulers_cursor, and the unit test a_box_has_a_like_notch_at_each_bar_line_inside_it. cargo test: 1549 passed, 0 failed, 9 ignored; clippy native and wasm and nightly fmt clean. The web page was not built again.

**User review, round 2 (2026-12-23).** A press on the tracks (any mode, any bar, also one that changes nothing) and a drag of the loop on the ruler (a new range or an end) stop the view's following of the playhead, as the arrows do. On the tracks it stops at the press. On the ruler the view stays while the button is down, and the drag past the threshold decides: a click sets the position and follows again, as before. The next Play follows again.

Chosen: a press on the tracks stops the following also while Record is on, though it edits nothing then. In the frame of a press the view does not turn the page first, so the press is on the bar the user saw.

Unchanged: Paste, Cut and Clear, by button or key, do not touch the following; so while the song plays a paste outside the view does not show, and the view goes on with the playhead.

New tests: a_press_on_the_tracks_stops_the_following (11 presses over the four modes, move and Alt+copy, Play, M, S, the tools, both loop drags, the ruler click) and a_drag_past_the_edge_scrolls_while_playing. cargo test: 1551 passed, 0 failed, 9 ignored; clippy native and wasm and nightly fmt clean.

**User review, round 3 (2026-12-23).**
- The follow button, left of the ruler above the first S, shows whether the view goes with the playhead and switches it (SongEditor::paused, song_editor::follow_button). Icon: the playhead's mark with an arrow, amber when on. A crosshair was drawn too and compared at 1x and 2x (r3-icon-candidates.png in the scratch folder): it is the cleaner shape at 1x, but says "center" and not what is followed.
- The paint icon is an artist's brush: a thin handle, the ferrule, and bristles that run out to a bent tip. Also tried: a flat brush upright (looked like a broom), a flat brush across (muddy at 1x), a brush with a stroke of paint under it (too small).
- The user's decision on Paste, Cut and Clear: they stop the following, and Paste brings its bars into view with the least move. Refused ones, Copy, Undo and Redo leave the view and the button.

Chosen: while the song is stopped, on means that a new song position comes into view. Before this round the view did not go with the position while stopped, so the button would have shown a state with no effect, since Play always turns it on. It is on when the window first opens.

Tests: the_follow_button_shows_and_switches_the_following, paste_cut_and_clear_stop_the_following. cargo test: 1553 passed, 0 failed, 9 ignored; clippy native and wasm and nightly fmt clean.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Edit > Song Editor... opens a timeline of the four pattern sections over 999 bars, in song mode, in the standalone app and on the web page: select and move, paint, pick, eraser, copy, cut, paste, clear, ruler for position and loop, scroll row, follow button, mixer mute and a listening-only solo. Each edit is one undo step and touches only controllers 0 and 1 in its bars. The user's review rounds 1 to 3 are in: notched boxes, dashed empty patterns, what stops the view's following, the follow button and the brush icon.

Branch worktree-agent-ad980563258257cd9, one commit, for the branch song-editor (not main). cargo test 1553 passed, 0 failed, 9 ignored; clippy native and wasm clean; corpus 176 of 176 equal. The web page was checked in headless Chrome only, before round 1. Docs: docs/ui_spec.md section 29, docs/song_json.md section 7.
<!-- SECTION:FINAL_SUMMARY:END -->
