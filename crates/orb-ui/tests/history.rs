//! Edit > Undo and Redo over the app's one history (task-386, docs/ui_spec.md section 18): the
//! app on a real `orb_player::Player` whose audio callback the test drives. The songs are
//! compared as Save writes them, byte for byte.

use std::path::Path;
use std::sync::Arc;

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use orb_engine::seq::Event as TrackEvent;
use orb_engine::tables::Tables;
use orb_player::{Audio, CALL_FRAMES, Command};
use orb_ui::app::App;
use orb_ui::drum_editor::{DrumAct, Machine};
use orb_ui::history::RECORDING;
use orb_ui::layout::{self, PANEL_H, PANEL_W};
use orb_ui::link::Link;
use orb_ui::menu::Cmd;
use orb_ui::model::{BAR, Panel};
use orb_ui::pattern_editor::Act;

struct Harness {
    ctx: egui::Context,
    app: App,
    audio: Audio,
    t: f64,
}

type Tracks = [Vec<TrackEvent>; 9];

impl Harness {
    /// The app with `tests/songs/edit_init/init_loop.rbs` open: a song with events on every
    /// track, in song mode, its loop on.
    fn new() -> Self {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let samples = rbm::standard::builtin_samples();
        let (link, audio) = Link::new(Arc::new(Tables::new()), Some(samples.clone()));
        let mut app = App::with_link(Panel::new(), link, None);
        app.samples = Some(samples);
        let song = "../../tests/songs/edit_init/init_loop.rbs";
        app.open_song(&Path::new(env!("CARGO_MANIFEST_DIR")).join(song));
        assert!(app.errors.is_empty(), "{:?}", app.errors);
        let mut h = Self {
            ctx,
            app,
            audio,
            t: 0.0,
        };
        h.calls(3);
        assert!(h.app.panel.transport.song_mode);
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.t += 0.016;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(PANEL_W, PANEL_H))),
            time: Some(self.t),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
        out.textures_delta.clear();
    }

    /// `n` engine calls, each followed by a UI frame.
    fn calls(&mut self, n: usize) {
        let mut buf = vec![0i16; 2 * CALL_FRAMES];
        for _ in 0..n {
            self.audio.render_i16(&mut buf);
            self.frame(vec![]);
        }
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }

    /// A press on the first point, the moves over the others, the release on the last.
    fn drag(&mut self, points: &[Pos2]) {
        self.frame(vec![Event::PointerMoved(points[0])]);
        self.button(points[0], true);
        for &p in &points[1..] {
            self.frame(vec![Event::PointerMoved(p)]);
        }
        self.button(points[points.len() - 1], false);
    }

    fn click(&mut self, id: &str) {
        self.drag(&[center(id)]);
    }

    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
    }

    fn command(&mut self, c: Cmd) {
        self.app.command(c);
        self.calls(2);
    }

    fn saved(&mut self) -> Vec<u8> {
        self.app.song_bytes().unwrap()
    }

    fn tracks(&self) -> Tracks {
        self.app.link.as_ref().unwrap().loaded_tracks().clone()
    }

    fn pattern(&self, r: usize, p: u8) -> Vec<u8> {
        self.app.link.as_ref().unwrap().pattern(r, p).to_vec()
    }

    /// The numbers of steps to undo and to redo.
    fn steps(&self) -> (usize, usize) {
        self.app.link.as_ref().unwrap().history.len()
    }

    fn names(&self) -> (Option<&'static str>, Option<&'static str>) {
        (self.app.undo_name(), self.app.redo_name())
    }

    fn tick(&self) -> i32 {
        self.audio.current().frame.seq.tick_pos()
    }

    /// Record on (the panel's button), the loop on bars `a` to `b`, playing from its start.
    fn record(&mut self, a: i32, b: i32) {
        self.app.link.as_mut().unwrap().send([
            Command::LoopStart((a * BAR) as u32),
            Command::LoopEnd((b * BAR) as u32),
            Command::LoopOn(true),
            Command::Locate((a * BAR) as u32),
        ]);
        self.calls(2);
        self.click("transport.record");
        self.click("transport.play");
        self.calls(2);
        assert!(self.app.panel.transport.recording);
        assert_eq!(self.names(), (None, None), "recording");
    }

    /// Plays on until the loop has gone round `n` times, turning the 303-1's cutoff knob in
    /// each round.
    fn rounds(&mut self, n: usize) {
        let mut seen = 0;
        for i in 0..5000 {
            let t = self.tick();
            self.calls(1);
            if i % 20 == 10 {
                let c = center("tb303_1.cutoff");
                let dy = if i % 40 == 10 { -30.0 } else { 25.0 };
                self.drag(&[c, c + Vec2::new(0.0, dy)]);
            }
            seen += usize::from(self.tick() < t);
            if seen == n {
                return;
            }
        }
        panic!("the loop went round {seen} times");
    }
}

fn center(id: &str) -> Pos2 {
    let c = layout::controls().into_iter().find(|c| c.id == id).unwrap();
    Pos2::new(c.x + c.w / 2.0, c.y + c.h / 2.0)
}

/// Step button `i` of the 808's strip.
fn step808(i: usize) -> Pos2 {
    let o = layout::TR808_ORIGIN;
    let a = Pos2::new(o.0 + 16.0 + 8.0, o.1 + 99.0);
    let id = format!("tr808.step{}", i + 1);
    let c = layout::controls().into_iter().find(|c| c.id == id);
    c.map_or(a, |c| Pos2::new(c.x + c.w / 2.0, c.y + c.h / 2.0))
}

type Act1 = Box<dyn Fn(&mut Harness)>;

/// Every kind of change, each one step: the song before and after each, as Save writes it, comes
/// back at every point of a long walk of undos and redos.
#[test]
fn a_mixed_sequence_goes_back_and_forth_byte_for_byte() {
    let cmd = |c: Cmd| -> Act1 { Box::new(move |h| h.command(c.clone())) };
    let act = |a: fn() -> Act| -> Act1 {
        Box::new(move |h| {
            h.app.editor_act(0, a());
            h.calls(1);
        })
    };
    let drum = |m: Machine, a: fn() -> DrumAct| -> Act1 {
        Box::new(move |h| {
            h.app.drum_editor_act(m, a());
            h.calls(1);
        })
    };
    let click = |id: &'static str| -> Act1 { Box::new(move |h| h.click(id)) };
    let edits: Vec<(&str, Act1)> = vec![
        ("Edit Pattern", Box::new(|h| h.drag(&[step808(0)]))),
        ("Duplicate Pattern", cmd(Cmd::DuplicatePattern)),
        ("Edit Pattern", click("tb303_1.key5")),
        ("Edit Pattern", click("tb303_1.slide")),
        ("Pattern Length", click("pattern1.steps_down")),
        ("Pattern Shuffle", click("pattern2.shuffle")),
        ("Initialize Loop", cmd(Cmd::InitLoop)),
        ("Shift Pattern", act(|| Act::Shift { right: true })),
        ("Transpose Pattern", act(|| Act::Transpose { up: true })),
        (
            RECORDING,
            Box::new(|h| {
                h.record(1, 2);
                h.rounds(3);
                h.click("transport.record");
                h.click("transport.stop");
                h.calls(2);
            }),
        ),
        ("Clear Pattern", click("tb303_1.clear")),
        (
            "Edit Pattern",
            drum(Machine::Tr909, || DrumAct::CellDown { column: 1, step: 3 }),
        ),
        (
            "Shift Pattern",
            drum(Machine::Tr909, || DrumAct::Shift { right: false }),
        ),
        (
            "Initialize Song",
            Box::new(|h| {
                h.app.command(Cmd::InitSong);
                h.key(Key::Enter);
                h.calls(2);
            }),
        ),
        (
            RECORDING,
            Box::new(|h| {
                h.record(1, 2);
                h.rounds(2);
                h.click("transport.stop");
                h.calls(2);
            }),
        ),
        // from here on an editor window covers the panel
        (
            "Randomize Pattern",
            Box::new(|h| {
                h.app.open_pattern_editor(1);
                h.app.set_randomizer_seed(1, 3);
                h.app.editor_act(1, Act::Dice);
                h.calls(2);
                h.app.editor_act(1, Act::Apply);
                h.app.editor_act(1, Act::Dice);
                h.calls(2);
            }),
        ),
        (
            "Paste Pattern",
            Box::new(|h| {
                h.app.command(Cmd::CopyPattern);
                h.calls(1);
                h.app.editor_act(1, Act::Select(20));
                h.calls(1);
                h.app.editor_act(1, Act::Paste);
                assert_eq!(h.app.status.as_deref(), Some("303-2: pasted into C5"));
                h.calls(1);
            }),
        ),
        ("Cut Pattern", cmd(Cmd::CutPattern)),
    ];
    let mut h = Harness::new();
    h.app.panel.focus = 2;
    // the loop points are in the file and in no step: they stay the recordings' from here on
    h.record(1, 2);
    h.click("transport.stop");
    h.calls(3);
    let mut points = vec![h.saved()];
    for (i, (name, edit)) in edits.iter().enumerate() {
        if *name == "Paste Pattern" || *name == "Cut Pattern" {
            h.app.panel.focus = 1;
        }
        edit(&mut h);
        assert_eq!(h.names(), (Some(*name), None), "edit {i}");
        assert_eq!(h.steps(), (i + 1, 0), "edit {i}, {name}: one step");
        points.push(h.saved());
        assert!(points[i] != points[i + 1], "edit {i}, {name}");
    }
    let n = edits.len();
    // all the way back, all the way on, and a walk between
    let mut at = n;
    let mut walk: Vec<i32> = vec![-1; n];
    walk.extend(vec![1; n]);
    let mut x = 12345u32;
    walk.extend((0..200).map(|_| {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
        if x >> 16 & 1 == 0 { 1 } else { -1 }
    }));
    for (k, d) in walk.into_iter().enumerate() {
        let to = at as i32 + d;
        if to < 0 || to > n as i32 {
            continue;
        }
        let name = edits[at.min(to as usize)].0;
        assert_eq!(if d < 0 { h.names().0 } else { h.names().1 }, Some(name));
        h.command(if d < 0 { Cmd::Undo } else { Cmd::Redo });
        at = to as usize;
        let got = h.saved();
        if got != points[at] {
            let i = got.iter().zip(&points[at]).position(|(a, b)| a != b);
            panic!("walk {k}, {name}: point {at} differs at byte {i:?}");
        }
        assert_eq!(h.steps(), (at, n - at));
    }
}

/// A recording of several loop rounds is one step, by whatever way it ends, and takes nothing
/// else back.
#[test]
fn a_recording_is_one_step_however_it_ends() {
    type End = (&'static str, fn(&mut Harness));
    let ends: [End; 7] = [
        ("the button", |h| h.click("transport.record")),
        ("Stop", |h| h.click("transport.stop")),
        ("Rewind", |h| h.click("transport.rewind")),
        ("Bar down", |h| h.click("transport.bar_down")),
        ("the mode switch", |h| h.click("transport.mode")),
        ("MIDI", |h| {
            h.app.link.as_mut().unwrap().send([Command::Record(false)])
        }),
        ("the song end", |h| {
            h.app.link.as_mut().unwrap().send([
                Command::LoopOn(false),
                Command::Locate(998 * BAR as u32 + 600),
            ]);
            h.calls(200);
            assert!(!h.app.panel.transport.playing, "the song ended");
        }),
    ];
    for (way, end) in ends {
        let mut h = Harness::new();
        h.command(Cmd::InitLoop);
        let before = h.tracks();
        h.record(1, 2);
        h.rounds(3);
        assert_eq!(h.steps(), (1, 0), "{way}");
        assert_eq!(h.names(), (None, None), "{way}: greyed");
        end(&mut h);
        h.calls(3);
        assert!(!h.app.panel.transport.recording, "{way}");
        h.click("transport.stop");
        h.calls(3);
        assert_eq!(h.names(), (Some(RECORDING), None), "{way}");
        assert_eq!(h.steps(), (2, 0), "{way}");
        let after = h.tracks();
        assert_ne!(after, before, "{way}");
        h.command(Cmd::Undo);
        assert_eq!(h.app.status.as_deref(), Some("Recording undone"));
        assert!(h.tracks() == before, "{way}: undone");
        assert_eq!(h.names(), (Some("Initialize Loop"), Some(RECORDING)));
        h.command(Cmd::Redo);
        assert!(h.tracks() == after, "{way}: redone");
        h.command(Cmd::Undo);
        h.command(Cmd::Undo);
        h.command(Cmd::Redo);
        assert!(h.tracks() == before, "{way}: the step before is exact");
    }
}

/// Record on and off with nothing recorded makes no step and keeps Redo; a knob not recorded
/// keeps its place over an undo.
#[test]
fn an_empty_recording_makes_no_step_and_undo_leaves_other_knobs() {
    let mut h = Harness::new();
    h.record(1, 2);
    h.rounds(2);
    h.click("transport.stop");
    h.calls(3);
    assert_eq!(h.steps(), (1, 0));
    // a move of a knob while record is off
    let c = center("tb303_2.reso");
    h.drag(&[c, c + Vec2::new(0.0, -20.0)]);
    h.calls(2);
    let reso = |h: &Harness| h.app.panel.knob("tb303_2.reso");
    let at = reso(&h);
    h.command(Cmd::Undo);
    h.calls(2);
    assert_eq!(reso(&h), at, "the undo leaves it");
    assert_eq!(h.steps(), (0, 1));
    let before = h.tracks();
    for _ in 0..3 {
        h.record(1, 2);
        h.calls(120);
        h.click("transport.stop");
        h.calls(3);
        assert_eq!(h.names(), (None, Some(RECORDING)), "nothing recorded");
    }
    assert!(h.tracks() == before);
    h.click("transport.record");
    h.click("transport.record");
    h.calls(2);
    assert_eq!(h.names(), (None, Some(RECORDING)));
}

/// The edits made while recording: a pattern edit is a step before the recording's, and a
/// write to the tracks parts the recording in two.
#[test]
fn edits_made_while_recording_keep_their_order() {
    let mut h = Harness::new();
    h.app.panel.focus = 2;
    let start = h.saved();
    h.record(1, 2);
    h.rounds(1);
    h.app.command(Cmd::ClearPattern);
    h.app.command(Cmd::Undo);
    h.calls(3);
    h.app.command(Cmd::InitSong);
    h.key(Key::Enter);
    h.rounds(2);
    h.click("transport.stop");
    h.calls(3);
    assert_eq!(h.steps(), (4, 0));
    let end = h.saved();
    let mut names = vec![];
    while let Some(n) = h.app.undo_name() {
        names.push(n);
        h.command(Cmd::Undo);
    }
    assert_eq!(
        names,
        [RECORDING, "Initialize Song", RECORDING, "Clear Pattern"]
    );
    assert_eq!(rbs::Song::parse(&h.saved()).unwrap().tracks, {
        rbs::Song::parse(&start).unwrap().tracks
    });
    for _ in 0..4 {
        h.command(Cmd::Redo);
    }
    assert!(h.saved() == end);
}

/// One press is one step: a drag over the steps, the length arrow held; a press that puts all
/// back is none.
#[test]
fn a_press_on_the_panel_is_one_step() {
    let mut h = Harness::new();
    let base = h.pattern(2, h.app.panel.rows[2].pattern);
    let p = h.app.panel.rows[2].pattern;
    let sweep: Vec<Pos2> = (0..8).map(step808).collect();
    h.drag(&sweep);
    assert_ne!(h.pattern(2, p), base);
    assert_eq!(h.steps(), (1, 0), "a sweep");
    let down = center("pattern3.steps_down");
    h.frame(vec![Event::PointerMoved(down)]);
    h.button(down, true);
    for _ in 0..90 {
        h.frame(vec![]);
    }
    h.button(down, false);
    let len = h.pattern(2, p)[1];
    assert!(len + 2 < base[1], "the arrow repeats: {len}");
    assert_eq!(h.steps(), (2, 0), "a held arrow");
    // another press is another step
    h.click("pattern3.steps_down");
    assert_eq!(h.steps(), (3, 0));
    for _ in 0..3 {
        h.command(Cmd::Undo);
    }
    assert_eq!(h.pattern(2, p), base);
}

/// The 909's closed hi-hat clears the open one on its step: one step takes both back.
#[test]
fn a_hihat_and_the_one_it_clears_are_one_step() {
    let mut h = Harness::new();
    let p = h.app.panel.rows[3].pattern;
    h.app.panel.inst909 = 8;
    h.app.panel.set_step909(2, 1);
    h.frame(vec![]);
    let ch = h.pattern(3, p);
    let n = h.steps().0;
    h.app.panel.inst909 = 9;
    h.app.panel.set_step909(2, 1);
    h.frame(vec![]);
    assert_ne!(h.pattern(3, p), ch);
    assert_eq!(h.steps().0, n + 1);
    h.command(Cmd::Undo);
    assert_eq!(h.pattern(3, p), ch);
}

/// Several Duplicates undone within a bar: each emptied copy reaches the engine once no row
/// plays it.
#[test]
fn two_duplicates_undone_in_a_bar_both_reach_the_engine() {
    let mut h = Harness::new();
    h.app.panel.focus = 2;
    h.click("transport.play");
    h.calls(5);
    let patterns = |h: &mut Harness| {
        h.audio.current_mut().frame.devices.channels[2]
            .patterns_mut()
            .unwrap()
            .to_vec()
    };
    let before = patterns(&mut h);
    h.command(Cmd::DuplicatePattern);
    h.command(Cmd::DuplicatePattern);
    h.calls(200);
    assert_ne!(patterns(&mut h), before);
    h.app.command(Cmd::Undo);
    h.app.command(Cmd::Undo);
    h.calls(400);
    assert!(patterns(&mut h) == before);
    assert!(!h.app.link.as_ref().unwrap().has_deferred_pattern());
}

/// Knobs, the tempo, the loop points and selections make no step and clear nothing; Save keeps
/// the history.
#[test]
fn what_is_not_an_edit_leaves_the_history() {
    let mut h = Harness::new();
    h.app.panel.focus = 2;
    h.command(Cmd::ClearPattern);
    h.command(Cmd::InitLoop);
    h.command(Cmd::Undo);
    let want = (Some("Clear Pattern"), Some("Initialize Loop"));
    assert_eq!(h.names(), want);
    let c = center("tb303_1.cutoff");
    h.drag(&[c, c + Vec2::new(0.0, -20.0)]);
    for id in [
        "tb303_1.wave",
        "transport.loop_start_up",
        "pattern2.pattern4",
    ] {
        h.click(id);
        h.calls(1);
        assert_eq!(h.names(), want, "{id}");
    }
    h.saved();
    assert_eq!(h.names(), want);
}

/// The web page's audio restart makes a new engine without the track steps: what lies this side
/// of them stays, and the restarted song goes on.
#[test]
fn a_restart_of_the_audio_keeps_the_steps_it_can() {
    let mut h = Harness::new();
    h.app.panel.focus = 2;
    h.command(Cmd::InitLoop);
    h.command(Cmd::ClearPattern);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("song.rbs");
    std::fs::write(&path, h.saved()).unwrap();
    let song = orb_ui::session::load_song(&path).unwrap();
    let link = h.app.link.as_mut().unwrap();
    let engine = link
        .player()
        .build(&song, Some(rbm::standard::builtin_samples()))
        .unwrap();
    link.reload(engine, &mut h.app.panel);
    h.calls(3);
    assert_eq!(h.names(), (Some("Clear Pattern"), None));
    assert_eq!(h.steps(), (1, 0));
    h.command(Cmd::Undo);
    assert_eq!(h.steps(), (0, 1));
    h.command(Cmd::InitLoop);
    h.command(Cmd::InitSong);
    h.key(Key::Enter);
    h.calls(2);
    assert_eq!(h.app.undo_name(), Some("Initialize Song"));
    h.command(Cmd::Undo);
}

/// A radio switch: the next song the player started has no history.
#[test]
fn a_radio_switch_clears_the_history() {
    let mut h = Harness::new();
    h.app.panel.focus = 2;
    h.command(Cmd::ClearPattern);
    h.command(Cmd::InitLoop);
    h.command(Cmd::Undo);
    let next = orb_ui::session::load_song(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/songs/shipped/Calm.rbs"),
    )
    .unwrap();
    let link = h.app.link.as_mut().unwrap();
    link.queue_next(7, &next, Some(rbm::standard::builtin_samples()))
        .unwrap();
    link.send([Command::StopAtLoopEnd(true), Command::Play]);
    for _ in 0..5000 {
        h.calls(1);
        let link = h.app.link.as_mut().unwrap();
        if link.player().snapshot().next_started == 7 {
            assert!(link.next_started(&next, &mut h.app.panel));
            assert_eq!(h.steps(), (0, 0));
            return;
        }
    }
    panic!("the waiting song did not start");
}

/// While no audio runs (a web page before its first gesture, a stalled stream) the engine takes
/// no command and reports no step: Undo and Redo work all the same, over many more steps than
/// a report tells, and the song is right once the audio runs.
#[test]
fn undo_works_while_no_audio_runs() {
    // `n` engine calls after each command
    let edit = |n: usize| {
        let mut h = Harness::new();
        h.app.panel.focus = 2;
        let start = h.saved();
        h.app.command(Cmd::ClearPattern);
        h.calls(n);
        for _ in 0..20 {
            // the second Initialize Loop changes nothing
            for c in [Cmd::InitLoop, Cmd::InitLoop, Cmd::InitSong] {
                h.app.command(c);
                h.calls(n);
            }
            h.key(Key::Enter);
            h.calls(n);
            assert_eq!(h.app.undo_name(), Some("Initialize Song"));
        }
        (h, start)
    };
    let (mut running, _) = edit(2);
    assert_eq!(running.steps(), (41, 0));
    let end = running.saved();
    let (mut h, start) = edit(0);
    assert_eq!(h.steps(), (61, 0), "the empty ones are not known yet");
    while h.app.undo_name().is_some() {
        h.app.command(Cmd::Undo);
        h.frame(vec![]);
    }
    assert_eq!(h.steps(), (0, 61));
    // Clear Pattern, Initialize Loop and the empty one
    for _ in 0..3 {
        h.app.command(Cmd::Redo);
        h.frame(vec![]);
    }
    // the audio runs
    h.calls(5);
    assert_eq!(h.steps(), (2, 39));
    h.command(Cmd::Undo);
    h.command(Cmd::Undo);
    assert!(h.saved() == start);
    while h.app.redo_name().is_some() {
        h.command(Cmd::Redo);
    }
    assert!(h.saved() == end);
}

/// Without an output device the controller runs the engine's commands (`Audio::idle`): the
/// edits of the tracks are in the song that Save writes.
#[test]
fn without_a_device_the_tracks_are_edited_and_saved() {
    let mut h = Harness::new();
    let start = h.saved();
    let idle = |h: &mut Harness| {
        for _ in 0..3 {
            h.audio.idle();
            h.frame(vec![]);
        }
    };
    h.app.command(Cmd::InitLoop);
    idle(&mut h);
    let changed = h.saved();
    assert!(changed != start);
    h.app.command(Cmd::InitLoop);
    idle(&mut h);
    assert_eq!(h.steps(), (1, 0), "the second changes nothing");
    h.app.command(Cmd::Undo);
    idle(&mut h);
    assert!(h.saved() == start);
    h.app.command(Cmd::Redo);
    idle(&mut h);
    assert!(h.saved() == changed);
}

/// Random edits, undos and redos with the engine's reports late, against the same with every
/// report at once: when all is reported, the steps, the names and the saved song are the same.
/// An undo or redo that meets a step that changed nothing is none in the second run.
#[test]
fn late_reports_give_the_history_and_the_song_of_immediate_ones() {
    use orb_engine::song::Device;
    let tops = |h: &Harness| h.app.link.as_ref().unwrap().history.tops();
    let edit = |h: &mut Harness, op: u32, v: u32| match op {
        0 => h.app.command(Cmd::InitLoop),
        1 => {
            h.app.command(Cmd::InitSong);
            h.key(Key::Enter);
        }
        2 | 3 => {
            h.app.editor_act(0, Act::Select(v as u8));
            h.app.editor_act(0, Act::Shift { right: true });
        }
        // a recording: with a knob turned, or empty
        _ => {
            let link = h.app.link.as_mut().unwrap();
            link.send([Command::Record(true)]);
            if op == 4 {
                link.send([Command::DeviceParam {
                    device: Device::Tb303_1,
                    ctrl: 3,
                    value: 20 * v as u8,
                }]);
            }
            link.send([Command::Record(false)]);
        }
    };
    let mut empty = 0;
    for seed in 1..=24u32 {
        let mut x = seed.wrapping_mul(0x9E37_79B9) | 1;
        let mut rnd = |n: u32| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x % n
        };
        let (mut late, mut now) = (Harness::new(), Harness::new());
        for h in [&mut late, &mut now] {
            h.app.open_pattern_editor(0);
            h.calls(2);
        }
        for i in 0..60 {
            match rnd(14) {
                op @ 0..=5 => {
                    let v = rnd(4);
                    edit(&mut late, op, v);
                    edit(&mut now, op, v);
                }
                6..=9 if late.app.undo_name().is_some() => {
                    let top = tops(&late).0;
                    late.app.command(Cmd::Undo);
                    if tops(&now).0 == top {
                        now.app.command(Cmd::Undo);
                    } else {
                        empty += 1;
                    }
                }
                10..=13 if late.app.redo_name().is_some() => {
                    let top = tops(&late).1;
                    late.app.command(Cmd::Redo);
                    if tops(&now).1 == top {
                        now.app.command(Cmd::Redo);
                    }
                }
                _ => {}
            }
            now.calls(2);
            late.frame(vec![]);
            if rnd(12) == 0 {
                late.calls(1);
            }
            if i % 20 == 19 {
                late.calls(3);
                now.calls(3);
                assert_eq!(late.steps(), now.steps(), "seed {seed}, op {i}");
                assert_eq!(tops(&late), tops(&now), "seed {seed}, op {i}");
                assert_eq!(late.names(), now.names(), "seed {seed}, op {i}");
                assert_eq!(late.tracks(), now.tracks(), "seed {seed}, op {i}");
                assert!(late.saved() == now.saved(), "seed {seed}, op {i}");
            }
        }
    }
    assert!(empty > 20, "{empty}");
}
