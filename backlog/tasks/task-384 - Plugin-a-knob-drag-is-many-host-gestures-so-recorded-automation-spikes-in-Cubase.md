---
id: TASK-384
title: >-
  Plugin: a knob drag is many host gestures, so recorded automation spikes in
  Cubase
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-22T16:32:00Z'
labels:
  - player
  - ui
milestone: m-7
dependencies: []
references:
  - crates/orb-plugin/src/editor.rs
  - crates/orb-plugin/src/fx_editor.rs
  - crates/orb-ui/src/controller.rs
  - docs/plugin.md
priority: high
type: bug
ordinal: 344800
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Report (2026-12-22):** a user on Cubase (Windows, VST3) records automation by turning a knob in the plugin's window while the transport runs (R and W on). The lane gets a row of narrow spikes: the value jumps to the knob and snaps straight back to the old curve, again and again. Automation drawn into the lane by hand plays correctly.

**Cause [C from the code; not reproduced in Cubase]:** `set_param` (crates/orb-plugin/src/editor.rs) sends beginEdit, performEdit and endEdit for every value change of a drag, so the host sees one drag as many tiny touches. In a Touch automation mode the host returns to the existing curve at each endEdit (that the user's Cubase was in Touch is assumed). `set_param` in crates/orb-plugin/src/fx_editor.rs (the effect plugins) does the same.

**Fix:** one host gesture per drag of a knob or fader, in the instrument and in the effect plugins:
- beginEdit at mouse down on the control, performEdit for each changed value, endEdit at mouse up. Holding the control still keeps the gesture open.
- Changes with no drag (switches, buttons, computer keys, a menu command) stay one complete begin/set/end each. A double click's reset must not nest a begin inside an open gesture.
- The gesture always ends, exactly once: the window closed or destroyed in mid-drag, the pointer released outside the window, focus lost, the skin or mod changed in mid-drag, the control gone from the panel, the preview started in mid-drag.
- In the preview (docs/plugin.md section 4.2) a control goes to the preview set: no host gesture, as now.
- While a gesture is open, whether to send a value is decided so that host automation played back in between cannot swallow the user's value or make the drag jump. Check the "nothing when it holds v" test in `set_param` and the panel's follow of the host's values for a held control (`Panel::held`).
- The standalone app and the web app do not change. Parameter ids, ranges and the saved state do not change.

The drag code is `knob` and `fader` in crates/orb-ui/src/controller.rs, shared by the main panel and the effect plugins' sections (`control_input`). It needs a way to tell the port that a control is grabbed and released; the design is the agent's.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A test drives a knob drag and a fader drag of several values through the instrument's editor and records the host calls: exactly one begin, the values in order, one end after the release
- [ ] #2 The same holds for the effect plugins' editor
- [ ] #3 Holding a control still for many frames sends no end, and a press with no movement gives a balanced begin and end
- [ ] #4 Tests show the open gesture ends exactly once when the editor closes in mid-drag, the pointer is released outside the window or focus is lost, the control goes away (skin or mod change), and the preview starts
- [ ] #5 Switches, buttons and a double click's reset give balanced, never nested gestures
- [ ] #6 A test shows that host values arriving during a drag neither swallow the user's value nor move the drag's origin
- [ ] #7 docs/plugin.md describes the gesture rule and says that Cubase itself was not tested
- [ ] #8 cargo test --workspace, clippy (native and wasm32) and the fmt check pass
<!-- AC:END -->
