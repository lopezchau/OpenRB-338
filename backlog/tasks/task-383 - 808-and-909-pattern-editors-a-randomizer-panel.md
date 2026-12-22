---
id: TASK-383
title: '808 and 909 pattern editors: a randomizer panel'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-22T12:05:00Z'
updated_date: '2026-12-22T12:49:00Z'
labels:
  - ui
dependencies: []
references:
  - crates/orb-ui/src/drum_editor.rs
  - crates/orb-ui/src/randomizer.rs
  - docs/ui_spec.md
priority: medium
type: feature
ordinal: 344700
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Why: the 303 pattern editors have a randomizer panel (task-379, docs/ui_spec.md section 23.1). The user wants the same for the 808 and 909 pattern editors (agreed 2026-12-22). The original had only the menu commands Randomize/Alter Pattern and Drum (docs/ui_spec.md section 28.3); the user decided this panel replaces them for the drums (task-382 items 17 and 19: not added).

Same as the 303's panel (share its code where sensible; section 23.1 is the contract): the dice button after Shuffle, the panel uncovered at the window's right with the "Randomizer" header, highlightable row labels with drag, Random/Alter, Reroll, Apply, the live overlay (plays only while the editor and the panel are open; Save, Export, the plugin's state and the clip export keep the base; Apply is one Undo and rests; closing reverts, the plugin's GUI close included; a new song closes the panel), stable randomness (a slider only adds or removes, only Reroll reshuffles), only within the pattern's length, settings per window in the settings file (new tables for the 808 and the 909). Standalone app, plugin editor and web app.

Different for drums:
- Rows: the 11 drum rows and the AC row can be highlighted. In place of Scale a dropdown "Drums": None, All (AC included), then groups by row (for example Kick & Snare, Hats, Toms, Cymbals, Percussion; choose groups that fit each machine's rows, the 808's switched slots counting as one row whatever their switch). It shows blank for a manual highlight that equals no entry.
- Hits amount: each roll gives every drum lane its own density as the original does: d uniform in 1..15, p = 1/(d+1), and on the 909 LT, MT, HT, CC and RC p = 1/(4d+1). A step is a hit when its fixed number is below min(1, amount x 2 x p): 50% is the original's distribution, 100% doubles it, 0% is none.
- Accent amount (the AC row): a step is on when its number is below the amount, as the 303's Accent. The 909's stored "on" is 2, the 808's 1.
- 909 only, High and Flam amounts: the share of the hits that are flams (3), and the share of the other hits that are high (2) rather than low (1). They act in Random only; show them disabled in Alter.
- Groove, a switch, on at first, Random only: favors musical positions (kick on the beats, snare and clap on steps 5 and 13, hats on the offbeats, sensible weights for the rest and for AC) by weighting each lane's thresholds per step, still monotone in the amount. Off is the even randomness above. The weights are the agent's proposal, written in the spec for the user to tune by ear.
- Alter: every highlighted lane shuffles on its own (its own numbers and order; the user's choice, unlike the 303 where equal amounts move together, because whole steps would only change places). Drum lanes use Hits, AC uses Accent. A 909 hit moves with its value.
- 909 hi-hats: the randomizer never puts CH and OH on one step, and never changes a row that is not highlighted. Random: with both highlighted, resolve deterministically without breaking the slider's stability; with one highlighted, it gets no hit where the other has one. Alter: with both highlighted they move together as one lane; with one, the steps that hold the other do not take part. No hit is lost.
- First-open defaults: Random, All, Groove on, Hits 50%, Accent 25%, High 50%, Flam 0%.
- No per-drum sliders: highlight one drum, Apply, then the next.

Size: the widened windows must fit the panel's native 624-point width as the 303's does.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The 808 and 909 editors open the panel with the dice button, with the controls, defaults and row highlighting described, in the app, the plugin editor and the web build
- [x] #2 Random and Alter follow the described rules, with unit tests: densities, monotone sliders, Groove, lanes shuffled separately, values kept in Alter, only highlighted rows changed, nothing beyond the length
- [x] #3 The 909 randomizer never creates a step with both hi-hats and loses no hit in Alter (tested)
- [x] #4 The overlay never reaches the song, exports or the plugin state before Apply; Apply is one Undo; closing the panel, the window or the plugin GUI restores the base (tested for both machines)
- [x] #5 Settings persist per window; the 303 randomizer behaves as before; the widened windows fit 624 points (tested)
- [x] #6 docs/ui_spec.md sections 24 and 25 describe it, with the Groove weights
- [x] #7 The user has checked it in the app
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Move the 303 randomizer's window parts (state, the engine sync, dice, row toggles, panel pieces) from pattern_editor.rs into a shared randomizer_panel.rs, behavior unchanged; the 303 keeps its tests as they are.
2. drum_randomizer.rs: the pure part (settings, Drums groups, roll with lane densities, Random with Groove, Alter per lane, the 909 hi-hat rules) with unit tests.
3. drum_editor.rs: the dice, the panel, row highlights, the live overlay, Apply; settings tables randomizer_808 and randomizer_909.
4. Tests in orb-ui (drum_editor.rs) and orb-plugin (editor.rs): overlay, Apply, closing, four overlays at once, widths, settings.
5. docs/ui_spec.md sections 24 and 25 with the Groove weights; checks, app, screenshots.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a2260c1b4fccee694 (base e363241)

Shared window code moved from pattern_editor.rs to randomizer_panel.rs (Rand, the engine sync, dice, row toggles, panel pieces); the 303's rules and its tests are unchanged. The drums' rules are in drum_randomizer.rs, the panel in drum_editor.rs, the settings tables randomizer_808 and randomizer_909 in settings.rs. No engine change, no plugin state or parameter change.
Hi-hats in Random with both rows highlighted: a fixed coin per step would not be stable (raising Hits could turn a CH into an OH), so the hat with the lower turn-on amount (its number / its threshold per unit of Hits) has the step at every amount; tested at every percent, 40 rolls, Groove on and off.
Defaults chosen for open points: (1) the 808's groups: Kick & Snare, Hats, Toms (LT/LC MT/MC HT/HC), Cymbal, Percussion (RS/CL CP/MA CB); (2) Groove is disabled in Alter, as High and Flam; (3) a 909 step that holds both hi-hats in the song stays as it is in Alter, and Random leaves at most one; (4) the Groove weights do not average 1, so Groove changes the number of hits, and Accent 100% with Groove leaves some steps off; (5) a drag over the labels stays on the drum rows or on AC, as the 303's stays on its block; (6) a 909 hit whose value alone changed has no outline of the base; (7) the 909's window grows about 22 points down with the panel and still fits the panel's native size.
Screenshots: ORB_UI_CONFIG=<scratch>/ui.toml editor_preview --click 38,11 --click 107,241 --click 547,133 --screenshot 808.png (909: 107,264 and 547,120).
Checks: cargo test --workspace 1464 pass, 0 fail, 9 ignored; clippy native and wasm32 (orb-web, orb-worklet) clean; nightly fmt clean. The web build was checked by the wasm32 clippy only, not run in a browser. Criterion 7 (the user's check) is open.

2026-12-22, the user checked the app and asked for one change: the dice right-aligned in the top row. Done in all four editors: its right edge is the grid's (808, 909) or the Transpose arrows' column's (303-1, 303-2), at the same place with the panel open or closed; the windows' widths are unchanged (dice_button's least_w; the 303's row already ended there). Tests check the edge and the place. Rerun: cargo test --workspace 1464 pass, 0 fail, 9 ignored; clippy native and wasm32 clean; nightly fmt clean.
Criterion 7: the user checked the app on 2026-12-22 and asked for review and merge with this change.

Review round 1 (send back), fixed:
1. An Apply's rest leaked into the next song when the panel was closed: Rand::song_seen now ends it whenever the song's serial differs, and the dice checks the song first. Shared code, so the 303 (task-379) is fixed too. New test an_apply_does_not_rest_in_the_next_song in both editors' test files; both failed before the fix.
2. The web build, run (Brave, macOS, 2026-12-22): scripts/build-web.sh, served at http://localhost:8351/OpenRB-338/web/, the new song playing in pattern mode. 808 and 909: the dice opens the panel, Random shows over the playing pattern, Reroll makes another, Alter moves the hits (Groove disabled, and the 909's High and Flam), Apply gives Edit > Undo Alter Pattern (808) and Undo Randomize Pattern (909), Undo gives the base back, the dice closes the panel and the base pattern shows; the 909's Flam slider at 55% makes flams and no step had both hi-hats. The meters ran throughout; the sound was not listened to. No console errors; one warning, index-v2.json HTTP 404, expected without --index.
3. The windows' no-song path closes the panel too (Rand::close), drum_editor.rs and pattern_editor.rs.
4. The panel's separator runs to the taller of the editor and the panel. Kept: the 303's panel is shorter than its editor, so its line still ends at the editor's bottom, as on main; only the 909's differs.
5. The wraps in settings.rs and docs/ui_spec.md 24.1 and 25.
Rerun: cargo test --workspace 1466 pass, 0 fail, 9 ignored; clippy native and wasm32 clean; nightly fmt clean.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The 808 and 909 pattern editors have the 303's randomizer panel with the drums' rules: Drums groups, Hits with the original's lane densities, Accent, Groove, the 909's High and Flam, Alter per lane, the 909 hi-hat rule. The dice button is right-aligned in all four editors (the user's change). An Apply's rest no longer outlives its song (the 303 too). Branch worktree-agent-a2260c1b4fccee694, one commit. New tests: 10 unit tests (drum_randomizer.rs), 7 drum editor tests, 1 303 editor test, 1 plugin test. cargo test --workspace 1466 pass; clippy native and wasm32 and fmt clean; the web page checked in Brave. docs/ui_spec.md 23.1, 24.1 and 25.1, with the Groove weights. The user checked the app on 2026-12-22.
<!-- SECTION:FINAL_SUMMARY:END -->
