---
id: TASK-383
title: '808 and 909 pattern editors: a randomizer panel'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-22T12:05:00Z'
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
- [ ] #1 The 808 and 909 editors open the panel with the dice button, with the controls, defaults and row highlighting described, in the app, the plugin editor and the web build
- [ ] #2 Random and Alter follow the described rules, with unit tests: densities, monotone sliders, Groove, lanes shuffled separately, values kept in Alter, only highlighted rows changed, nothing beyond the length
- [ ] #3 The 909 randomizer never creates a step with both hi-hats and loses no hit in Alter (tested)
- [ ] #4 The overlay never reaches the song, exports or the plugin state before Apply; Apply is one Undo; closing the panel, the window or the plugin GUI restores the base (tested for both machines)
- [ ] #5 Settings persist per window; the 303 randomizer behaves as before; the widened windows fit 624 points (tested)
- [ ] #6 docs/ui_spec.md sections 24 and 25 describe it, with the Groove weights
- [ ] #7 The user has checked it in the app
<!-- AC:END -->
