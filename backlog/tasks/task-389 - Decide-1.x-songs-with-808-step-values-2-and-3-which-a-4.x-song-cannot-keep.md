---
id: TASK-389
title: 'Decide: 1.x songs with 808 step values 2 and 3, which a 4.x song cannot keep'
status: To Do
assignee:
  - '@pingw33n'
created_date: '2026-12-23T15:18:00Z'
labels:
  - decision
  - engine
dependencies: []
references:
  - docs/song_load.md
  - docs/song_json.md
  - tests/songs/rb1x/build.py
  - crates/orb-cli/tests/songjson.rs
priority: low
type: spike
ordinal: 349800
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Context (found by task-388 with the generated song tests/songs/rb1x/songs/808_values.rbs). The 1.x import unpacks an 808 pattern into two-bit values and sends 0..3 as they are (sub_43285C, docs/song_load.md 12.4); the panel writes only 0 and 1, and the 1.x songs of the user collection had only those, so only a hand-made file holds 2 or 3. orb renders such a song exactly as the DLL does. The 4.x load reads an 808 step as != 0 (sub_432F8D), so the values are lost in every conversion, without any message:
- orb Save writes the bytes 2 and 3 into the 808 chunk (checked: the saved 808_values holds them), but reopening it reads them as 1, so the saved song can sound different;
- orb to-json writes "x" (exit 0), against the promise of docs/song_json.md "What a document keeps" that the converted song plays the same;
- the pattern clipboard text has no form for them either.

What the original does when it saves such a song: not known. The disassembly notes say the save writes the 808 chunk from the DLL reply to query 48 (sub_439996, 0x10028321, the packed pattern-mode copy; docs/song_load.md 4.11), but not whether that packer or the chunk writer keeps a 2 or a 3. Its 4.x load reads != 0 either way.

Options:
A. Clamp at the 1.x import (nonzero = 1). Saves and documents are faithful to what orb plays, but the render of such a 1.x song stops matching the original.
B. Keep the render, and warn (or refuse) in Save and to-json when a song holds an 808 value above 1.
C. Keep the behavior and record it (docs/song_load.md 12.4, docs/song_json.md).

Recommendation: C. Only hand-made files are affected, the render matches the original, and the loss follows from the original RBS load. If a message is wanted, B with a warning (not a refusal) in to-json only.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The user picked an option, recorded with the date in the final summary
- [ ] #2 The implementation of the choice, if any, is a task
<!-- AC:END -->
