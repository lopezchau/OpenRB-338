---
id: TASK-384
title: >-
  Plugin: a knob drag is many host gestures, so recorded automation spikes in
  Cubase
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-22T16:32:00Z'
updated_date: '2026-12-22T17:14:00Z'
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
- [x] #1 A test drives a knob drag and a fader drag of several values through the instrument's editor and records the host calls: exactly one begin, the values in order, one end after the release
- [x] #2 The same holds for the effect plugins' editor
- [x] #3 Holding a control still for many frames sends no end, and a press with no movement gives a balanced begin and end
- [x] #4 Tests show the open gesture ends exactly once when the editor closes in mid-drag, the pointer is released outside the window or focus is lost, the control goes away (skin or mod change), and the preview starts
- [x] #5 Switches, buttons and a double click's reset give balanced gestures, never nested for the same parameter
- [x] #6 A test shows that host values arriving during a drag neither swallow the user's value nor move the drag's origin
- [x] #7 docs/plugin.md describes the gesture rule and says that Cubase itself was not tested
- [x] #8 cargo test --workspace, clippy (native and wasm32) and the fmt check pass
- [x] #9 During a user edit the parameter (what getParamNormalized returns) holds the new value by the time performEdit is called and at endEdit, also while the host processes and plays old automation back; the engine still gets every value
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. orb-ui: Panel::grabbed (the knob or fader the user has hold of, kept over the frames of a drag), set by knob/fader at the press and at each change, let go after the changes are sent when nothing is held or the window lost the focus. Link tells the port before the changes and after them (Port::grab, a default that does nothing: standalone and web unchanged).
2. orb-plugin: a new gesture.rs (Gestures) shared by the instrument's port and embed and by the effect editors: one open gesture at most; a set of the open parameter is performEdit only and always sent; any other set is a complete begin/set/end, nothing when the parameter holds the value; Drop ends the open one, under guard.
3. The preview: no gesture; Play ends an open one before the preview starts.
4. Tests with a host that logs begin/set/end, also one that applies values late; docs/plugin.md.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-aa6215e454b30f6cc

New evidence (the user, 2026-12-22): in Cubase's Auto-Latch mode the knob records nothing at all, the automation stays at the default knob position. Split gestures alone do not explain it (a latch should hold the last value).
Second suspected cause: [C] nice-plug 0.4.2 while the host processes: raw_set_parameter_normalized (src/wrapper/vst3/context.rs) calls performEdit without changing the parameter's value; getParamNormalized (wrapper.rs:762) returns that old value until the host sends the change back through process; setParamNormalized (wrapper.rs:769) answers kResultOk and ignores the value. [G] Cubase reads the controller's value back when it latches and gets the old one; not verified.

Evidence from the user (2026-12-22): a form of the bug reproduces in REAPER, track in Touch mode: the knob returns to its default value once it stops moving. Read as 'the mouse still held but not moving' (the user did not say so explicitly); it fits the split gestures, where no edit is open while the knob is held still.

User, 2026-12-22: in REAPER's Latch mode the unfixed plugin already works: the knob's value stays, whether or not the mouse button is held. So REAPER latches the value passed to performEdit and cannot confirm the stale getParamNormalized cause; that stays [G] for Cubase and rests on the test of the host calls. REAPER: Touch is the before/after check, Latch only a regression check.

Second cause, evidence. [C] Steinberg's reference binding sets the controller first: VSTGUI vstgui/plugin-bindings/vst3editor.cpp, ParameterChangeListener::performEdit calls setParamNormalized, then performEdit(id, getParamNormalized(id)). The SDK's EditController::performEdit itself only forwards to the handler. The developer portal (Parameters and Automation) gives the begin/perform/end order and says nothing on what the controller must hold. No report of a nih-plug/nice-plug plugin with this fault in Cubase was found (two web searches). That Cubase reads the value back when it latches stays [G].
Soundness of writing the parameter from the editor while the host processes, no fork: the parameters are nice-plug's atomics, with no smoother and no value callback; the process side only reads them (OrbParams::values, FxParams::values) and compares with the last applied value (Core::apply), so an equal value sent back does nothing and a host that sends nothing back is heard too. One hazard: nice-plug stores the plain and the normalized value separately, so two writers at once can leave them of two writes, and an equal write then stores nothing; HostParam::write checks both and repeats.
The drag wins over playback: gesture::Held (one atomic word) is put over the parameters' values for the process side while the gesture is open; the parameter is written again each frame and before endEdit. Limit: between two frames the host can still read its own played value.
Focus: a lost focus ends the gesture but not the drag, because a host may take the focus back at the press; the next change opens one more gesture. Decided against stopping the drag, which would leave a dead knob in such a host.
Closing: endEdit is sent from Gestures' Drop. nice-plug drops the window inside IPlugView::removed (plugin alive, main thread, window cell mutably borrowed). A host answering that endEdit with a different setParamNormalized while not processing would abort in nice-plug (read from the code, not seen; docs/plugin.md). A plugin destroyed first makes nice-plug's context panic: caught by guard.
Found: NiceEguiApp::editor_closed is called by nobody, so EditorApp's cleanup there does not run at a real close: task-385.
REAPER 7.86 before/after (macOS arm64; a scratch -cfgfile folder, open -g -j and the test's hider, dummy audio). A throwaway VST3, not committed: DelayPlugin's parameters and FxApp, with synthetic egui pointer events from a timer (press 3 s, up 80 px in 1 s, still 2 s, release 6 s), over a Feedback envelope flat at 0.2; built once from e926ef0 and once from this branch. Touch, before: 0.59 at 3.6 s, then 0.2000 from 4.1 s on with the button still down (reproduces the user's report). Touch, after: 0.6142 from 4.1 to 5.6 s, 0.2000 after the release. Latch, before and after: 0.6142 to the end. The spikes of the Cubase picture did not appear in REAPER's points before the fix either (a clean ramp). First runs were void: a script started on REAPER's command line that plays at once stops at 0.35 s; the dummy audio device, the empty project and audiocloseinactive were suspected and ruled out, and waiting 4 s before playing fixed it. Not made a committed test: it needs its own plugin class.
Mutation checks: without the early write 14 tests of the three plugin test files fail, without Held 2, without the grab 7.
AC 4, skin change: the plugin's editor has one skin, so a layout without the control is tested in orb-ui (controller::tests::a_grabbed_control_is_let_go_of_when_it_goes_away); song, mod and state loads in mid-drag in tests/editor.rs.
Checks: cargo test --workspace 1478 pass, 0 fail, 9 ignored (ORB_CD_ISO, the third-party folders and ORB_REAPER were not set, so the tests that need them skipped); clippy native and wasm32 clean; nightly fmt check clean. After the last code edit (one test line, for clippy) orb-plugin's tests ran again: 217 pass.

Review round 1. Rejected by the supervisor and withdrawn by the reviewer: 'a window close never drops the app'; the ownership chain is now written in docs/plugin.md and task-385. Changed:
- Gestures::set for another parameter in mid-drag: a complete gesture inside the open one stays allowed (VST3 edits are per parameter) and is stated in the rules. It used to replace the drag's Held value for the moment of its calls; now it never touches it. Tests: gesture::tests::another_parameters_gesture_leaves_the_drags_value_held (Held at every host call) and another_parameter_in_mid_drag_is_a_gesture_inside_the_drags in tests/editor.rs.
- Link::grab used set_messages, which writes the mirror for pattern{n}.shuffle and .steps; it now uses set_message, a lookup on &self, so the compiler rules out a side effect (no test of its own).
- docs: where VSTGUI's source is read; the REAPER numbers cannot be rerun from this repository; X11: baseview 0.4.2 runs the window on its own thread and joins it in the drop, so the closing endEdit comes from that thread while the main thread waits in removed() (from the code, not seen, not tested; no cheap safe code change found).
New evidence (the user, 2026-12-22): build 2026.1222.1700 of this branch works in Cubase in both modes, Touch and Auto-Latch; the old build did not. This replaces 'Cubase is not tested' above, as the user's report, not a test of ours. The two fixes shipped together, so which one cured Auto-Latch was not isolated: the stale read as its cause stays [G], with supporting evidence. That build is from before this round's changes.
Checks of the round: cargo test -p orb-plugin -p orb-ui 829 pass, 0 fail, 5 ignored; clippy native and wasm32 and the fmt check clean. The whole workspace was not rerun.

Review round 2 (text only; no code or test changed).
- Criterion 5: the supervisor, who wrote it, changed it on 2026-12-22 from 'balanced, never nested gestures' to 'balanced gestures, never nested for the same parameter', because VST3 edits are per parameter: another parameter set in mid-drag may have its complete gesture inside the drag's.
- We have not run Cubase ourselves; the user's report of 2026-12-22 is the only evidence. The build it is about, 2026.1222.1700, predates the change of review round 1 (another parameter set in mid-drag no longer touches the held value). Docs and commit message say so.
- VSTGUI citation, read in the raw source on 2026-12-22: github.com/steinbergmedia/vstgui, branch develop (head 1dceb3469841136bb5e470bec56cd9399bb74586), vstgui/plugin-bindings/vst3editor.cpp lines 226-238, ParameterChangeListener::performEdit(value). With a parameter: it takes the id, calls editController->setParamNormalized(id, value), and only if that returns kResultTrue calls editController->performEdit(id, editController->getParamNormalized(id)). Without one it only updates the control. VST3Editor::valueChanged calls it (line 686).
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Two faults of the plugin editors' host edits are fixed, in the instrument and the effect plugins. A knob or fader drag is one begin/set.../end, ended once however the drag ends; a change of another parameter in mid-drag is a complete gesture of its own inside it. The parameter holds the user's value before performEdit and at endEdit, also while the host processes and plays old automation back, and the engine plays the user's value during the drag. The code is crates/orb-plugin/src/gesture.rs, Panel::grabbed and Port::grab in orb-ui; docs/plugin.md section 10 "Host gestures" has the rules and limits.

The user confirmed (2026-12-22) that build 2026.1222.1700 works in Cubase in Touch and Auto-Latch, where the old build did not; which of the two fixes cured Auto-Latch was not isolated [G]. REAPER 7.86, a scripted drag with an uncommitted bundle: in Touch the old code fell back to the old automation while the knob was held still, the new code holds the value to the release; Latch is unchanged. The host calls are checked in nice-plug's real VST3 wrapper with a stand-in window (tests/edit_value.rs). Not tested: closing in mid-drag in a real host, Linux hosts.

Branch worktree-agent-aa6215e454b30f6cc, one commit. Tests: the whole workspace 1478 pass before review round 1; after it orb-plugin and orb-ui 829 pass. Follow-up: task-385.
<!-- SECTION:FINAL_SUMMARY:END -->
