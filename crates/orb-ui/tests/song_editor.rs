//! Edit > Song Editor... (task-387, docs/ui_spec.md section 29): the window on a real
//! `orb_player::Player` whose audio callback the test drives. The songs are compared as Save
//! writes them, byte for byte.

use std::path::Path;
use std::sync::Arc;

use eframe::egui::{
    self, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, OutputCommand, PointerButton,
    Pos2, RawInput, Rect, TouchPhase, vec2,
};
use orb_engine::seq::Event as TrackEvent;
use orb_engine::seq::bars::cells;
use orb_engine::tables::Tables;
use orb_player::{Audio, CALL_FRAMES, Command};
use orb_ui::app::App;
use orb_ui::layout::{self, PANEL_H, PANEL_W};
use orb_ui::link::Link;
use orb_ui::menu::Cmd;
use orb_ui::model::{BAR, Panel};
use orb_ui::settings::Settings;
use orb_ui::song_editor::{Act, MENU_ITEM, Mode, Selection};
use rbs::json::bars::{Bars, bars_text, read_bars};

const SONG: &str = "shipped/Trakka Rekka.rbs";
const MENU: f32 = 24.0;

type Cells = [Vec<Option<u8>>; 4];
type Tracks = [Vec<TrackEvent>; 9];

struct Harness {
    ctx: egui::Context,
    app: App,
    audio: Audio,
    t: f64,
    mods: Modifiers,
    copied: Option<String>,
    paste_asked: bool,
    cursor: egui::CursorIcon,
    /// A tooltip was in the last frame.
    tooltip: bool,
}

impl Harness {
    /// The app with a song of `tests/songs` open in song mode, stopped at bar 1.
    fn open(song: &str) -> Self {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let samples = rbm::standard::builtin_samples();
        let (link, audio) = Link::new(Arc::new(Tables::new()), Some(samples.clone()));
        let mut app = App::with_link(Panel::new(), link, None);
        app.samples = Some(samples);
        app.menu = true;
        let songs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/songs");
        app.open_song(&songs.join(song));
        assert!(app.errors.is_empty(), "{:?}", app.errors);
        let mut h = Self {
            ctx,
            app,
            audio,
            t: 0.0,
            mods: Modifiers::NONE,
            copied: None,
            paste_asked: false,
            cursor: egui::CursorIcon::Default,
            tooltip: false,
        };
        h.calls(3);
        h
    }

    /// The same with the window open.
    fn new() -> Self {
        let mut h = Self::open(SONG);
        assert!(h.app.panel.transport.song_mode);
        h.app.command(Cmd::SongEditor);
        h.calls(4);
        assert!(h.app.song_editor_window().is_some());
        assert!(h.app.song_editor_focused());
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.t += 0.016;
        let size = vec2(PANEL_W, PANEL_H + MENU);
        let mut all = vec![Event::ModifiersChanged(self.mods)];
        all.extend(events);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(self.t),
            events: all,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
        out.textures_delta.clear();
        self.cursor = out.platform_output.cursor_icon;
        self.tooltip = self.ctx.memory(|m| {
            m.areas()
                .visible_layer_ids()
                .iter()
                .any(|l| l.order == egui::Order::Tooltip)
        });
        for c in out.platform_output.commands {
            if let OutputCommand::CopyText(t) = c {
                self.copied = Some(t);
            }
        }
        self.paste_asked |= out.viewport_output.values().any(|v| {
            v.commands
                .iter()
                .any(|c| matches!(c, egui::ViewportCommand::RequestPaste))
        });
    }

    /// `n` engine calls, each followed by a UI frame; the audio.
    fn calls(&mut self, n: usize) -> Vec<i16> {
        let mut all = Vec::new();
        let mut buf = vec![0i16; 2 * CALL_FRAMES];
        for _ in 0..n {
            self.audio.render_i16(&mut buf);
            all.extend_from_slice(&buf);
            self.frame(vec![]);
        }
        all
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: self.mods,
        }]);
    }

    fn hover(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![]);
    }

    /// A press on the first point, the moves over the others, the release on the last; well
    /// after the last press, so it is no double click.
    fn drag(&mut self, points: &[Pos2]) {
        self.t += 1.0;
        self.hover(points[0]);
        self.button(points[0], true);
        for &p in &points[1..] {
            self.frame(vec![Event::PointerMoved(p)]);
        }
        self.button(points[points.len() - 1], false);
        self.calls(2);
    }

    fn click(&mut self, p: Pos2) {
        self.drag(&[p]);
    }

    /// A click on one of the window's buttons.
    fn hit(&mut self, name: &str) {
        let r = self.app.song_editor_hit(name);
        self.click(r.unwrap_or_else(|| panic!("{name}")).center());
    }

    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: self.mods,
            }]);
        }
        self.calls(2);
    }

    /// The middle of bar `bar` (from 0) of track `row`.
    fn at(&self, row: usize, bar: u16) -> Pos2 {
        self.app.song_editor_bar(row, bar).unwrap().center()
    }

    fn ruler(&self, bar: u16) -> Pos2 {
        self.app.song_editor_ruler(bar).unwrap().center()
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

    /// What the song's events play, bar by bar.
    fn cells(&self) -> Cells {
        let t = self.tracks();
        let c = std::array::from_fn(|r| cells(&t[r + 1]));
        assert_eq!(self.app.link.as_ref().unwrap().bars(), c, "nothing waits");
        c
    }

    fn steps(&self) -> (usize, usize) {
        self.app.link.as_ref().unwrap().history.len()
    }

    fn send(&mut self, c: Command) {
        self.app.link.as_mut().unwrap().send([c]);
        self.calls(2);
    }

    fn tick(&self) -> i32 {
        self.audio.current().frame.seq.tick_pos()
    }

    fn view(&self) -> u16 {
        self.app.song_editor_view().0
    }

    fn select(&mut self, top: usize, bottom: usize, start: u16, end: u16) {
        self.app.set_song_editor_selection(Some(Selection {
            top,
            bottom,
            start,
            end,
        }));
    }

    /// Edit > `text`: its place and whether it is enabled, the menu open.
    fn edit_menu(&mut self, text: &str) -> (Rect, bool) {
        // the Edit title's place in the menu bar
        self.click(Pos2::new(54.0, MENU / 2.0));
        self.app.edit_item(text).unwrap_or_else(|| panic!("{text}"))
    }
}

/// `was` with bars `start..end` of `row` set.
fn with(was: &Cells, row: usize, start: u16, end: u16, cell: Option<u8>) -> Cells {
    let mut c = was.clone();
    c[row][start as usize..end as usize].fill(cell);
    c
}

/// The events of `t` outside controllers 0 and 1 of the pattern tracks.
fn automation(t: &Tracks) -> Vec<Vec<TrackEvent>> {
    t.iter()
        .enumerate()
        .map(|(i, l)| {
            l.iter()
                .filter(|e| !(1..5).contains(&i) || e.ctrl > 1)
                .copied()
                .collect()
        })
        .collect()
}

#[test]
fn the_window_is_there_in_song_mode_only() {
    let mut h = Harness::open(SONG);
    let (r, on) = h.edit_menu(MENU_ITEM);
    assert!(on);
    h.click(r.center());
    h.calls(3);
    let w = h.app.song_editor_window().expect("open");
    assert!(h.app.song_editor_focused());
    // pattern mode hides it, song mode brings it back where it was
    h.command(Cmd::SongEditor);
    h.send(Command::SongMode(false));
    assert_eq!(h.app.song_editor_window(), None);
    assert!(!h.app.song_editor_focused());
    let (_, on) = h.edit_menu(MENU_ITEM);
    assert!(!on);
    egui::Popup::close_all(&h.ctx);
    h.command(Cmd::SongEditor);
    assert_eq!(h.app.song_editor_window(), None);
    h.send(Command::SongMode(true));
    h.calls(4);
    let back = h.app.song_editor_window().expect("back");
    assert!((back.min - w.min).length() < 1.0, "{back:?} {w:?}");
    // the close button closes it for good
    h.click(back.right_top() + vec2(-17.0, 17.0));
    assert_eq!(h.app.song_editor_window(), None);
    h.send(Command::SongMode(false));
    h.send(Command::SongMode(true));
    assert_eq!(h.app.song_editor_window(), None);
}

/// The groups' names: at the first bar, then at the ruler's numbers.
#[test]
fn a_group_has_its_name_at_its_start_and_at_the_numbered_bars() {
    let mut h = Harness::new();
    let c = h.cells();
    // from the look of the song: 303-1 off to bar 9, the 808 has a group of one bar at bar 4
    assert_eq!(c[0][..9], [vec![None; 8], vec![Some(5)]].concat());
    let of = |h: &Harness, row| -> Vec<u16> {
        let n = h.app.song_editor_names();
        n.iter()
            .filter(|n| n.0 == row && n.1 < 12)
            .map(|n| n.1)
            .collect()
    };
    assert_eq!(of(&h, 0), [8]);
    assert_eq!(of(&h, 2), [0, 3, 4, 8]);
    // a number right after the first bar would touch its name
    h.app.set_song_editor_tool(Mode::Paint, 20);
    let (a, b) = (h.at(1, 3), h.at(1, 9));
    h.drag(&[a, b]);
    h.hover(Pos2::new(5.0, 500.0));
    assert_eq!(of(&h, 1), [0, 3, 8, 10]);
}

/// Every kind of edit: the bars after it, one step each, knob automation and the other events
/// as they were; undone, the song is the former one byte for byte.
#[test]
fn every_edit_is_one_step_and_changes_only_its_bars() {
    type Edit = Box<dyn Fn(&mut Harness)>;
    type Want = Box<dyn Fn(&Cells) -> Cells>;
    let tool = |m, p, f: fn(&mut Harness)| -> Edit {
        Box::new(move |h| {
            h.app.set_song_editor_tool(m, p);
            h.app.set_song_editor_selection(None);
            f(h);
            h.mods = Modifiers::NONE;
        })
    };
    let set = |r, a, b, c| -> Want { Box::new(move |w| with(w, r, a, b, c)) };
    let edits: Vec<(&str, Edit, Want)> = vec![
        (
            "Paint Bars",
            tool(Mode::Paint, 9, |h| h.click(h.at(0, 2))),
            set(0, 2, 3, Some(9)),
        ),
        (
            "Paint Bars",
            // the drag leaves the track and comes back a little: all it passed is painted
            tool(Mode::Paint, 31, |h| {
                h.drag(&[h.at(2, 6), h.at(2, 8), h.at(0, 12), h.at(3, 10)])
            }),
            set(2, 6, 13, Some(31)),
        ),
        (
            "Paint Bars",
            // to the left
            tool(Mode::Paint, 0, |h| h.drag(&[h.at(3, 9), h.at(3, 1)])),
            set(3, 1, 10, Some(0)),
        ),
        (
            "Erase Bars",
            tool(Mode::Erase, 0, |h| h.drag(&[h.at(1, 4), h.at(1, 5)])),
            set(1, 4, 6, None),
        ),
        (
            "Paint Bars",
            tool(Mode::Paint, 17, |h| {
                h.mods = Modifiers::SHIFT;
                h.click(h.at(1, 20));
            }),
            set(1, 20, 999, Some(17)),
        ),
        (
            "Erase Bars",
            tool(Mode::Erase, 17, |h| {
                h.mods = Modifiers::SHIFT;
                h.click(h.at(3, 21));
            }),
            set(3, 21, 999, None),
        ),
        (
            "Move Bars",
            // the empty bars of the block overwrite too
            tool(Mode::Select, 0, |h| {
                h.drag(&[h.at(0, 6), h.at(1, 9)]);
                h.drag(&[h.at(1, 7), h.at(3, 12)]);
            }),
            Box::new(|w| {
                let mut c = w.clone();
                for r in 0..2 {
                    c[r][6..10].fill(None);
                    c[r][11..15].copy_from_slice(&w[r][6..10]);
                }
                c
            }),
        ),
        (
            "Copy Bars",
            // onto a part of itself
            tool(Mode::Select, 0, |h| {
                h.drag(&[h.at(3, 9), h.at(2, 6)]);
                h.mods = Modifiers::ALT;
                h.drag(&[h.at(2, 9), h.at(2, 7)]);
            }),
            Box::new(|w| {
                let mut c = w.clone();
                for r in 2..4 {
                    c[r][4..8].copy_from_slice(&w[r][6..10]);
                }
                c
            }),
        ),
        (
            "Clear Bars",
            tool(Mode::Select, 0, |h| {
                h.drag(&[h.at(0, 14), h.at(3, 15)]);
                h.key(Key::Delete);
            }),
            Box::new(|w| {
                let mut c = w.clone();
                c.iter_mut().for_each(|t| t[14..16].fill(None));
                c
            }),
        ),
        (
            "Cut Bars",
            tool(Mode::Select, 0, |h| {
                h.drag(&[h.at(1, 0), h.at(2, 2)]);
                h.frame(vec![Event::Cut]);
                h.calls(2);
            }),
            Box::new(|w| {
                let mut c = w.clone();
                c[1][0..3].fill(None);
                c[2][0..3].fill(None);
                c
            }),
        ),
        (
            "Paste Bars",
            // at the selection's start, on the tracks the bars came from
            tool(Mode::Select, 0, |h| {
                h.select(3, 3, 997, 998);
                let text = h.copied.clone().unwrap();
                h.frame(vec![Event::Paste(text)]);
                h.calls(2);
            }),
            Box::new(|w| {
                // the bars cut in the step before: those of the song at first
                let was = Harness::open(SONG).cells();
                let mut c = w.clone();
                for r in 1..3 {
                    c[r][997..999].copy_from_slice(&was[r][0..2]);
                }
                c
            }),
        ),
    ];
    let mut h = Harness::new();
    let first = h.tracks();
    let mut points = vec![h.saved()];
    assert!(!h.app.doc.modified);
    for (i, (name, edit, want)) in edits.iter().enumerate() {
        let was = h.cells();
        edit(&mut h);
        let got = h.cells();
        let want = want(&was);
        for r in 0..4 {
            let d = got[r].iter().zip(&want[r]).position(|(a, b)| a != b);
            assert_eq!(
                d, None,
                "edit {i}, {name}: track {r}, first bar that differs"
            );
        }
        assert_eq!(h.app.undo_name(), Some(*name), "edit {i}");
        assert_eq!(h.steps(), (i + 1, 0), "edit {i}");
        assert!(h.app.doc.modified);
        assert_eq!(automation(&h.tracks()), automation(&first), "edit {i}");
        points.push(h.saved());
        assert!(points[i] != points[i + 1]);
    }
    for i in (0..edits.len()).rev() {
        h.command(Cmd::Undo);
        assert!(h.saved() == points[i], "undo {i}");
    }
    for (i, point) in points.iter().enumerate().skip(1) {
        h.command(Cmd::Redo);
        assert!(h.saved() == *point, "redo {i}");
    }
}

/// The events a paint writes: where a value changes, and the former state after the range.
#[test]
fn a_paint_writes_what_changes_and_the_state_after_it() {
    let mut h = Harness::open("edit_init/init_loop.rbs");
    h.send(Command::SongMode(true));
    h.command(Cmd::InitSong);
    h.key(Key::Enter);
    h.command(Cmd::SongEditor);
    h.calls(4);
    let of = |h: &Harness| -> Vec<(i32, u8, u8)> {
        let t = h.tracks();
        let mut v: Vec<_> = t[3]
            .iter()
            .filter(|e| e.ctrl < 2)
            .map(|e| (e.tick, e.ctrl, e.value))
            .collect();
        v.sort();
        v
    };
    let start = of(&h);
    assert!(start.iter().all(|e| e.0 == 0), "{start:?}");
    let (on, p) = (start[0].2, start[1].2);
    h.app.set_song_editor_tool(Mode::Paint, 12);
    let (a, b) = (h.at(2, 4), h.at(2, 6));
    h.drag(&[a, b]);
    let mut want = start.clone();
    if on == 0 {
        want.push((4 * BAR, 0, 1));
    }
    want.push((4 * BAR, 1, 12));
    if on == 0 {
        want.push((7 * BAR, 0, 0));
    }
    want.push((7 * BAR, 1, p));
    want.sort();
    assert_eq!(of(&h), want);
    // a paint of what is there is no step
    assert_eq!(h.steps().0, 2);
    let c = h.at(2, 5);
    h.click(c);
    assert_eq!(h.steps().0, 2);
    assert_eq!(of(&h), want);
}

#[test]
fn a_drag_past_the_edge_scrolls_and_stays_one_step() {
    let mut h = Harness::new();
    let was = h.cells();
    h.app.set_song_editor_tool(Mode::Paint, 9);
    let from = h.at(0, 20);
    let grid_right = h.app.song_editor_window().unwrap().right();
    h.hover(from);
    h.button(from, true);
    h.frame(vec![Event::PointerMoved(Pos2::new(grid_right, from.y))]);
    // the bars show as painted while the drag goes on, and nothing is written yet
    while h.view() < 40 {
        h.calls(1);
    }
    assert_eq!(h.steps(), (0, 0));
    let end = h.view() + h.app.song_editor_view().1;
    h.button(Pos2::new(grid_right, from.y), false);
    h.calls(2);
    let c = h.cells();
    let painted = c[0].iter().rposition(|&p| p == Some(9)).unwrap() as u16;
    assert!((end - 1..=end + 1).contains(&painted), "{painted} {end}");
    assert_eq!(c, with(&was, 0, 20, painted + 1, Some(9)));
    assert_eq!(h.steps(), (1, 0));
}

/// A pattern without a step has another box than one with, on each of its bars, from the frame
/// after the edit on; a bar without a pattern has none.
#[test]
fn the_boxes_follow_the_patterns_steps() {
    let mut h = Harness::new();
    let boxes = |h: &Harness, row: usize| -> Vec<_> {
        let all = h.app.song_editor_boxes().iter();
        all.filter(|b| b.0 == row)
            .map(|b| (b.1.clone(), b.2))
            .collect()
    };
    // the 808 plays A1 (3 bars), A5, A1 (12 bars), A4
    let [a1, a5] = [Some(0), Some(4)];
    let c = h.cells();
    assert_eq!((c[2][0], c[2][3], c[2][4], c[2][16]), (a1, a5, a1, Some(3)));
    assert_eq!(c[0][..8], [None; 8]);
    let b = boxes(&h, 2);
    assert_eq!(b[..3], [(0..3, false), (3..4, false), (4..16, false)]);
    // the 303-1 is off up to bar 8
    assert_eq!(boxes(&h, 0)[0].0.start, 8);
    h.app.panel.focus = 2;
    h.command(Cmd::ClearPattern);
    let b = boxes(&h, 2);
    assert_eq!(b[..3], [(0..3, true), (3..4, false), (4..16, true)]);
    // a step of the panel
    h.app.panel.set_step808(4, true);
    h.frame(vec![]);
    h.frame(vec![]);
    let b = boxes(&h, 2);
    assert_eq!(b[..3], [(0..3, false), (3..4, false), (4..16, false)]);
    h.command(Cmd::Undo);
    assert!(boxes(&h, 2)[0].1 && boxes(&h, 2)[2].1);
    h.command(Cmd::Undo);
    assert!(!boxes(&h, 2)[0].1);
}

/// M and S have no tooltip, the tools have one.
#[test]
fn m_and_s_have_no_hint() {
    let mut h = Harness::new();
    for (name, tip) in [("M1", false), ("S1", false), ("M3", false), ("paint", true)] {
        h.hover(h.app.song_editor_hit(name).unwrap().center());
        h.calls(80);
        assert_eq!(h.tooltip, tip, "{name}");
    }
}

/// The cursor over the ruler is the I beam, at an end of the loop the resize arrows, also
/// through a drag.
#[test]
fn the_rulers_cursor() {
    use egui::CursorIcon::{ResizeHorizontal, Text};
    let mut h = Harness::new();
    let d = [h.ruler(4), h.ruler(9)];
    h.drag(&d);
    let end = h.app.song_editor_ruler(10).unwrap().left_center();
    for (from, to, cursor) in [
        (h.ruler(2), h.ruler(3), Text),
        (h.ruler(6), h.ruler(7), Text),
        (end, h.ruler(12), ResizeHorizontal),
    ] {
        h.hover(from);
        assert_eq!(h.cursor, cursor);
        h.button(from, true);
        h.frame(vec![Event::PointerMoved(to)]);
        assert_eq!(h.cursor, cursor);
        h.button(to, false);
        h.calls(2);
        if cursor == Text {
            // the loop as it was
            h.drag(&d);
        }
    }
    h.hover(h.at(1, 2));
    assert_ne!(h.cursor, Text);
}

#[test]
fn clicks_select_and_pick() {
    let mut h = Harness::new();
    let c = h.cells();
    let sel = |h: &Harness| {
        h.app
            .song_editor_selection()
            .map(|s| (s.top, s.bottom, s.start, s.end))
    };
    let p = h.at(1, 5);
    h.click(p);
    assert_eq!(sel(&h), Some((1, 1, 5, 6)));
    // a double click: the group (303-2 plays A6 in its first 16 bars)
    assert_eq!(c[1][..17], [vec![Some(5); 16], vec![Some(1)]].concat());
    for down in [true, false, true, false] {
        h.button(p, down);
    }
    assert_eq!(sel(&h), Some((1, 1, 0, 16)));
    // a bar without a pattern: nothing is selected
    let p = h.at(0, 2);
    h.click(p);
    assert_eq!(sel(&h), None);
    // a rectangle takes the empty bars too
    let d = [h.at(0, 2), h.at(1, 4)];
    h.drag(&d);
    assert_eq!(sel(&h), Some((0, 1, 2, 5)));
    // Pick, then Paint; a bar without a pattern picks nothing
    h.hit("pick");
    let p = h.at(0, 3);
    h.click(p);
    assert_eq!(h.app.song_editor_tool(), (Mode::Pick, 0));
    let p = h.at(1, 18);
    h.click(p);
    assert_eq!(h.app.song_editor_tool(), (Mode::Paint, 1));
    // Alt picks in Paint
    h.mods = Modifiers::ALT;
    let p = h.at(3, 9);
    h.click(p);
    h.mods = Modifiers::NONE;
    assert_eq!(h.app.song_editor_tool(), (Mode::Paint, 14));
    // the pop-up of the four banks
    h.hit("pattern");
    let r = h.app.song_editor_hit("pattern").unwrap();
    h.click(r.left_bottom() + vec2(20.0, 65.0));
    let (mode, pattern) = h.app.song_editor_tool();
    assert_eq!((mode, pattern / 8, pattern % 8), (Mode::Paint, 2, 0));
    assert_eq!(h.steps(), (0, 0), "nothing was written");
    assert_eq!(h.cells(), c);
    for (name, m) in [("erase", Mode::Erase), ("select", Mode::Select)] {
        h.hit(name);
        assert_eq!(h.app.song_editor_tool().0, m);
    }
}

#[test]
fn the_ruler_sets_the_position_and_the_loop() {
    let mut h = Harness::new();
    let looping = h.app.panel.transport.looping;
    let range = |h: &Harness| {
        let g = &h.audio.current().frame.seq.globals;
        assert_eq!(g.loop_on != 0, looping, "the switch stays");
        (g.loop_start as i32 / BAR, g.loop_end as i32 / BAR)
    };
    let was = range(&h);
    let p = h.ruler(6);
    h.click(p);
    assert_eq!((h.tick(), h.view()), (6 * BAR, 0));
    assert_eq!(range(&h), was);
    // a small move is a click
    let p = h.ruler(3);
    h.drag(&[p, p + vec2(2.0, 0.0)]);
    assert_eq!((h.tick(), range(&h)), (3 * BAR, was));
    // a drag, either way
    let d = [h.ruler(4), h.ruler(9)];
    h.drag(&d);
    assert_eq!(range(&h), (4, 10));
    let d = [h.ruler(11), h.ruler(8)];
    h.drag(&d);
    assert_eq!(range(&h), (8, 12));
    // the ends, never less than a bar
    let edge = |h: &Harness, bar| h.app.song_editor_ruler(bar).unwrap().left_center();
    let d = [edge(&h, 12), edge(&h, 15) + vec2(3.0, 0.0)];
    h.drag(&d);
    assert_eq!(range(&h), (8, 15));
    let d = [edge(&h, 8), edge(&h, 20)];
    h.drag(&d);
    assert_eq!(range(&h), (14, 15));
    assert_eq!(h.tick(), 3 * BAR, "the drags do not move the position");
    assert_eq!(h.steps(), (0, 0));
    // while playing, as the panel's arrows
    h.app.command(Cmd::SongEditor);
    h.key(Key::Space);
    assert!(h.app.panel.transport.playing);
    let p = h.ruler(16);
    h.click(p);
    let t = h.tick();
    assert!(
        h.app.panel.transport.playing && (16 * BAR..17 * BAR).contains(&t),
        "{t}"
    );
}

#[test]
fn the_scroll_row_and_the_wheel_move_the_view_only() {
    let mut h = Harness::new();
    let before = h.saved();
    h.hit("right");
    assert_eq!(h.view(), 1);
    h.hit("right");
    h.hit("left");
    assert_eq!(h.view(), 1);
    // held it repeats
    let p = h.app.song_editor_hit("right").unwrap().center();
    h.button(p, true);
    h.calls(100);
    h.button(p, false);
    assert!(h.view() > 8, "{}", h.view());
    // typed: anywhere in the 999 bars
    for (text, view) in [("999", 998), ("1", 0), ("500", 499)] {
        h.hit("bar");
        h.key(Key::A);
        h.frame(vec![Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }]);
        h.frame(vec![Event::Text(text.into())]);
        h.key(Key::Enter);
        assert_eq!(h.view(), view);
    }
    // the wheel, up and down or sideways
    let p = h.at(1, 505);
    h.hover(p);
    for (delta, less) in [
        (vec2(0.0, 100.0), true),
        (vec2(0.0, -100.0), false),
        (vec2(100.0, 0.0), true),
    ] {
        let was = h.view();
        h.frame(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta,
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        }]);
        h.calls(30);
        assert_eq!(h.view() < was, less, "{delta:?}: {was} {}", h.view());
        assert_ne!(h.view(), was);
    }
    assert_eq!(h.tick(), 0);
    assert!(h.saved() == before && !h.app.doc.modified);
}

#[test]
fn the_view_follows_the_playhead_until_the_user_scrolls() {
    let mut h = Harness::new();
    let shown = h.app.song_editor_view().1;
    h.send(Command::LoopOn(false));
    h.send(Command::Locate(((shown - 1) as i32 * BAR + 700) as u32));
    h.key(Key::Space);
    h.calls(60);
    let bar = (h.tick() / BAR) as u16;
    assert_eq!((bar, h.view()), (shown, shown));
    // scrolled away it stays
    h.hit("left");
    h.app
        .link
        .as_mut()
        .unwrap()
        .send([Command::Locate(100 * 768)]);
    h.calls(20);
    assert_eq!(h.view(), shown - 1);
    // Play again follows
    h.key(Key::Space);
    assert!(!h.app.panel.transport.playing);
    h.send(Command::Locate(100 * 768));
    assert_eq!(h.view(), shown - 1);
    h.key(Key::Space);
    h.calls(5);
    assert_eq!(h.view(), 100);
    // and so does a click on the ruler
    h.hit("right");
    let p = h.ruler(105);
    h.click(p);
    h.app
        .link
        .as_mut()
        .unwrap()
        .send([Command::Locate(200 * 768)]);
    h.calls(5);
    assert_eq!(h.view(), 200);
}

/// Any press on the tracks stops the view's following, at the press; the mouse over them, M, S
/// and the tools do not. On the ruler a drag does and a click does not.
#[test]
fn a_press_on_the_tracks_stops_the_following() {
    let mut h = Harness::new();
    h.send(Command::LoopOn(false));
    h.key(Key::Space);
    assert!(h.app.panel.transport.playing);
    // the playhead goes out of view; whether the view went with it
    let follows = |h: &mut Harness, bar: u16| {
        let c = Command::Locate(bar as u32 * BAR as u32);
        h.app.link.as_mut().unwrap().send([c]);
        h.calls(4);
        h.view() == bar
    };
    let again = |h: &mut Harness| {
        let p = h.ruler(h.view() + 2);
        h.click(p);
        assert!(follows(h, 0), "a click on the ruler follows again");
    };
    // bars of the first view: the 303-1 is off in bar 3, the 808 plays A1
    let (off, on) = ((0, 2), (2, 1));
    let shift = Modifiers::SHIFT;
    for (mode, mods, at, to) in [
        (Mode::Select, Modifiers::NONE, on, on),
        (Mode::Select, Modifiers::NONE, off, off),
        (Mode::Select, Modifiers::NONE, off, (2, 6)),
        (Mode::Paint, Modifiers::NONE, off, (0, 5)),
        // paints what is there
        (Mode::Paint, Modifiers::NONE, on, on),
        (Mode::Paint, shift, (1, 4), (1, 4)),
        (Mode::Paint, Modifiers::ALT, off, off),
        (Mode::Pick, Modifiers::NONE, on, on),
        (Mode::Pick, Modifiers::NONE, (0, 7), (0, 7)),
        (Mode::Erase, Modifiers::NONE, on, on),
        (Mode::Erase, shift, (3, 4), (3, 4)),
    ] {
        let what = format!("{mode:?} {mods:?} {at:?}");
        again(&mut h);
        h.app.set_song_editor_selection(None);
        h.app.set_song_editor_tool(mode, 0);
        h.mods = mods;
        let (from, to) = (h.at(at.0, at.1), h.at(to.0, to.1));
        h.hover(from);
        assert!(follows(&mut h, 50) && follows(&mut h, 0), "over: {what}");
        h.t += 1.0;
        h.button(from, true);
        assert!(!follows(&mut h, 60) && h.view() == 0, "down: {what}");
        h.frame(vec![Event::PointerMoved(to)]);
        h.button(to, false);
        h.mods = Modifiers::NONE;
        assert!(!follows(&mut h, 70) && h.view() == 0, "up: {what}");
    }
    // a move and a copy of the selection
    for mods in [Modifiers::NONE, Modifiers::ALT] {
        again(&mut h);
        h.app.set_song_editor_tool(Mode::Select, 0);
        h.select(1, 2, 1, 3);
        h.mods = mods;
        let d = [h.at(1, 1), h.at(1, 5)];
        h.drag(&d);
        h.mods = Modifiers::NONE;
        assert_eq!(h.app.song_editor_selection().unwrap().start, 5);
        assert!(!follows(&mut h, 70));
    }
    // the next Play follows again
    h.key(Key::Space);
    h.key(Key::Space);
    assert!(h.app.panel.transport.playing && follows(&mut h, 110));
    // what does not stop it
    for name in ["M1", "M1", "S1", "S1", "paint", "erase", "select"] {
        h.hit(name);
        assert!(follows(&mut h, 150) && follows(&mut h, 80), "{name}");
    }
    // the ruler: the view stays while the button is down, and after a drag; a click follows
    let end = h.app.song_editor_ruler(86).unwrap().left_center();
    for (from, to) in [(h.ruler(82), h.ruler(85)), (end, end + vec2(41.0, 0.0))] {
        h.t += 1.0;
        h.hover(from);
        assert!(follows(&mut h, 150) && follows(&mut h, 80));
        h.button(from, true);
        assert!(!follows(&mut h, 160) && h.view() == 80, "the press");
        h.frame(vec![Event::PointerMoved(to)]);
        h.button(to, false);
        assert!(!follows(&mut h, 170) && h.view() == 80, "the drag");
        let p = h.ruler(83);
        h.t += 1.0;
        h.hover(p);
        h.button(p, true);
        assert!(!follows(&mut h, 160) && h.view() == 80);
        h.button(p, false);
        h.calls(3);
        assert_eq!((h.view(), h.tick() / BAR), (80, 83));
        assert!(follows(&mut h, 150) && follows(&mut h, 80), "the click");
    }
    let g = &h.audio.current().frame.seq.globals;
    let range = (g.loop_start as i32 / BAR, g.loop_end as i32 / BAR);
    assert_eq!(range, (82, 88));
    // the playhead leaves the view in the frame of the press: the press is on the bar it was over
    h.app.set_song_editor_tool(Mode::Paint, 9);
    let p = h.at(0, 82);
    h.hover(p);
    let c = Command::Locate(200 * BAR as u32);
    h.app.link.as_mut().unwrap().send([c]);
    let mut buf = vec![0i16; 2 * CALL_FRAMES];
    while h.tick() < 200 * BAR {
        h.audio.render_i16(&mut buf);
    }
    h.button(p, true);
    h.button(p, false);
    h.calls(2);
    assert_eq!((h.view(), h.cells()[0][82]), (80, Some(9)));
}

/// The follow button shows whether the view goes with the playhead, and switches it.
#[test]
fn the_follow_button_shows_and_switches_the_following() {
    let mut h = Harness::new();
    h.send(Command::LoopOn(false));
    // its place: over the S of the first track, in the ruler's row
    let r = h.app.song_editor_hit("follow").unwrap();
    let s1 = h.app.song_editor_hit("S1").unwrap();
    assert_eq!((r.size(), r.center().x), (s1.size(), s1.center().x));
    assert!((r.center().y - h.ruler(0).y).abs() < 0.01);
    h.hover(r.center());
    h.calls(80);
    assert!(h.tooltip);
    let on = |h: &Harness| h.app.song_editor_follows();
    let locate = |h: &mut Harness, bar: i32| h.send(Command::Locate((bar * BAR) as u32));
    let shown = h.app.song_editor_view().1;
    // stopped: on from the start, and a new position comes into view
    assert!(on(&h));
    locate(&mut h, 100);
    assert_eq!(h.view(), 100);
    h.hit("follow");
    assert!(!on(&h));
    locate(&mut h, 200);
    assert_eq!(h.view(), 100);
    h.hit("follow");
    assert!(on(&h) && h.view() == 200);
    // the position in view: nothing moves
    locate(&mut h, 205);
    h.hit("follow");
    h.hit("follow");
    assert!(on(&h) && h.view() == 200);
    // a click on the ruler with the position far away never shows the old one
    h.hit("follow");
    locate(&mut h, 0);
    let p = h.ruler(203);
    h.hover(p);
    h.button(p, true);
    h.button(p, false);
    for _ in 0..5 {
        assert!(on(&h) && h.view() == 200);
        h.calls(1);
    }
    // what stops it, stopped and playing; Play resumes it
    for playing in [false, true] {
        if playing {
            h.key(Key::Space);
        }
        let off = |h: &mut Harness, what: &str| {
            assert!(!on(h), "{what}");
            h.hit("follow");
            assert!(on(h), "{what}");
        };
        h.hit("right");
        off(&mut h, "arrow");
        let p = h.at(0, h.view() + 1);
        h.t += 1.0;
        h.hover(p);
        h.button(p, true);
        off(&mut h, "tracks");
        let d = [h.ruler(h.view() + 2), h.ruler(h.view() + 5)];
        h.drag(&d);
        off(&mut h, "loop");
        h.frame(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(-60.0, 0.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        }]);
        h.calls(20);
        off(&mut h, "wheel");
    }
    h.hit("follow");
    h.key(Key::Space);
    assert!(!h.app.panel.transport.playing && !on(&h), "Stop leaves it");
    h.key(Key::Space);
    assert!(h.app.panel.transport.playing && on(&h));
    // usable while Record is on, and at once back at the playhead
    h.send(Command::Record(true));
    assert!(h.app.panel.transport.recording);
    h.hit("follow");
    assert!(!on(&h));
    locate(&mut h, 400);
    assert_ne!(h.view(), 400);
    h.hit("follow");
    let bar = (h.tick() / BAR) as u16;
    assert!(on(&h) && (h.view()..h.view() + shown).contains(&bar));
}

/// Paste, Cut and Clear stop the following and Paste shows its bars; refused ones, Copy, Undo and
/// Redo change neither.
#[test]
fn paste_cut_and_clear_stop_the_following() {
    let mut h = Harness::new();
    h.send(Command::LoopOn(false));
    let shown = h.app.song_editor_view().1;
    let on = |h: &Harness| h.app.song_editor_follows();
    h.select(2, 2, 3, 7);
    h.frame(vec![Event::Copy]);
    h.calls(2);
    let four = h.copied.clone().unwrap();
    assert!(on(&h));
    // nothing selected, or refused
    h.app.set_song_editor_selection(None);
    h.frame(vec![Event::Cut]);
    h.key(Key::Delete);
    h.frame(vec![Event::Paste("no bars".into())]);
    h.send(Command::Record(true));
    h.frame(vec![Event::Paste(four.clone())]);
    h.send(Command::Record(false));
    assert!(on(&h) && h.view() == 0 && h.steps() == (0, 0));
    // a paste: where it goes, how long it is, the view before and after
    let long = shown + 10;
    for (at, n, from, to) in [
        (5, 4, 0, 0),
        // the last bars that fit, then one more
        (shown - 4, 4, 0, 0),
        (shown - 3, 4, 0, 1),
        (300, 4, 0, 304 - shown),
        (100, 4, 300, 100),
        // longer than the view: from its first bar
        (302, long, 300, 302),
        (100, long, 300, 100),
        (997, 4, 0, 999 - shown),
    ] {
        h.app.set_song_editor_selection(None);
        // (the view to `from`: a click on the ruler makes it follow there)
        h.send(Command::Locate(0));
        if !on(&h) {
            h.hit("follow");
        }
        h.send(Command::Locate((from as i32 * BAR) as u32));
        if h.view() != from {
            h.send(Command::Locate(900 * BAR as u32));
            h.send(Command::Locate((from as i32 * BAR) as u32));
        }
        assert_eq!((h.view(), on(&h)), (from, true));
        let mut bars = Bars::default();
        bars.0[1] = Some((0..n).map(|b| Some((b % 32) as u8)).collect());
        h.select(1, 1, at, at + 1);
        h.frame(vec![Event::Paste(bars_text(&bars))]);
        h.calls(2);
        assert_eq!((h.view(), on(&h)), (to, false), "{n} bars at {at}");
        // Undo and Redo leave the view and the button
        h.command(Cmd::Undo);
        h.command(Cmd::Redo);
        assert_eq!((h.view(), on(&h)), (to, false));
    }
    // the button and the keys
    for edit in ["Cut", "Paste", "Clear", "cut", "delete"] {
        h.hit("follow");
        assert!(on(&h));
        let v = h.view();
        h.select(2, 2, v, v + 2);
        match edit {
            "cut" => h.frame(vec![Event::Cut]),
            "delete" => h.key(Key::Delete),
            b => h.hit(b),
        }
        assert_eq!((h.view(), on(&h)), (v, false), "{edit}");
    }
    // playing on, the view stays
    h.hit("follow");
    h.key(Key::Space);
    h.select(2, 2, 50, 52);
    h.frame(vec![Event::Paste(four)]);
    h.calls(3);
    let v = h.view();
    assert!((v..v + shown - 3).contains(&50));
    h.send(Command::Locate(500 * BAR as u32));
    h.calls(3);
    assert_eq!((h.view(), on(&h)), (v, false));
    h.command(Cmd::Undo);
    assert_eq!((h.view(), on(&h)), (v, false));
}

/// While the song plays a stroke past the edge scrolls the view as when it is stopped.
#[test]
fn a_drag_past_the_edge_scrolls_while_playing() {
    let mut h = Harness::new();
    h.send(Command::LoopOn(false));
    h.key(Key::Space);
    let was = h.cells();
    h.app.set_song_editor_tool(Mode::Paint, 9);
    let from = h.at(0, 20);
    let right = Pos2::new(h.app.song_editor_window().unwrap().right(), from.y);
    h.hover(from);
    h.button(from, true);
    h.frame(vec![Event::PointerMoved(right)]);
    let mut last = h.view();
    while last < 40 {
        h.calls(1);
        assert!(h.view() >= last, "only the drag moves it");
        last = h.view();
    }
    h.button(right, false);
    h.calls(5);
    assert!(h.view() >= last, "not back to the playhead");
    assert!(h.app.panel.transport.playing && h.tick() < 20 * BAR);
    let c = h.cells();
    let painted = c[0].iter().rposition(|&p| p == Some(9)).unwrap() as u16;
    assert_eq!(c, with(&was, 0, 20, painted + 1, Some(9)));
    assert!(painted >= 40 && h.steps() == (1, 0));
}

#[test]
fn m_is_the_mixers_mute_and_s_is_for_listening_only() {
    let mut h = Harness::new();
    let before = h.saved();
    let solo = |h: &Harness| h.audio.current().frame.solo;
    h.hit("S1");
    h.hit("S4");
    assert_eq!(solo(&h), 0b1001);
    assert!(
        h.saved() == before && !h.app.doc.modified,
        "not in the song"
    );
    assert_eq!(h.steps(), (0, 0));
    h.hit("S1");
    assert_eq!(solo(&h), 0b1000);
    // M: the panel's button
    let on = |h: &Harness| h.audio.current().frame.devices.mixer.live.channels[1].enabled;
    let tracks = h.tracks();
    h.hit("M2");
    assert!(!h.app.panel.toggle_on("mixer2.mute"));
    assert_eq!((on(&h), solo(&h)), (0, 0b1000));
    assert!(h.saved() != before && h.app.doc.modified, "saved");
    assert_eq!(h.tracks(), tracks, "not automated");
    h.hit("M2");
    assert_eq!(on(&h), 1);
    assert!(h.saved() == before);
    // only the soloed section is heard: here one that is off
    h.app.set_song_editor_tool(Mode::Erase, 0);
    h.mods = Modifiers::SHIFT;
    let p = h.at(3, 0);
    h.click(p);
    h.mods = Modifiers::NONE;
    h.key(Key::Space);
    let quiet = |a: Vec<i16>| a.iter().all(|x| x.abs() < 4);
    let a = h.calls(200);
    assert!(quiet(a[a.len() / 2..].to_vec()));
    h.hit("S4");
    assert_eq!(solo(&h), 0);
    let a = h.calls(200);
    assert!(!quiet(a));
    // out of sight it goes on, with a word on the status line; another song has none
    h.hit("S2");
    h.send(Command::SongMode(false));
    assert_eq!(solo(&h), 0b10);
    let status = h.app.status.clone().unwrap();
    assert!(status.contains("solo is still on"), "{status}");
    h.app.doc.modified = false;
    h.app.command(Cmd::New);
    h.calls(5);
    assert_eq!(solo(&h), 0);
    assert_eq!(h.app.link.as_ref().unwrap().solo(), 0);
}

#[test]
fn the_clipboard_is_the_windows_while_it_has_the_focus() {
    let mut h = Harness::new();
    let was = h.cells();
    let status = |h: &Harness| h.app.status.clone().unwrap_or_default();
    // nothing selected
    h.frame(vec![Event::Copy]);
    assert_eq!(h.copied, None);
    assert_eq!(status(&h), "Song Editor: no bars are selected");
    h.select(0, 2, 7, 11);
    h.frame(vec![Event::Copy]);
    let text = h.copied.take().unwrap();
    let want = Bars(std::array::from_fn(|r| {
        (r < 3).then(|| was[r][7..11].to_vec())
    }));
    assert_eq!(read_bars(&text), Ok(want));
    assert_eq!(h.steps(), (0, 0));
    // no selection: at the song position
    h.app.set_song_editor_selection(None);
    h.send(Command::Locate((30 * BAR + 100) as u32));
    h.hit("Paste");
    assert_eq!(status(&h), "Song Editor: 4 bars pasted at bar 31");
    let now = h.cells();
    for r in 0..3 {
        assert_eq!(now[r][30..34], was[r][7..11]);
    }
    assert_eq!(now[3], was[3]);
    let s = h.app.song_editor_selection().unwrap();
    assert_eq!((s.top, s.bottom, s.start, s.end), (0, 2, 30, 34));
    // a pattern is refused here, bars in a pattern editor
    let pattern = include_str!("../../../assets/patterns/808.json");
    let steps = h.steps();
    for (text, why) in [
        (pattern, "The clipboard holds a pattern, not song bars"),
        ("hello", "The clipboard holds no song bars"),
        (
            &bars_text(&Bars([const { None }; 4])),
            "The clipboard's song bars are not valid: /tracks: must have a track",
        ),
    ] {
        h.frame(vec![Event::Paste(text.into())]);
        assert_eq!(status(&h), why);
    }
    // a press on the panel gives the keys back to the pattern commands
    let c = layout::controls()
        .into_iter()
        .find(|c| c.id == "transport.stop")
        .unwrap();
    h.click(Pos2::new(c.x + c.w / 2.0, c.y + c.h / 2.0 + 20.0));
    assert!(!h.app.song_editor_focused());
    h.frame(vec![Event::Copy]);
    assert!(h.copied.take().unwrap().contains("pattern-v1"));
    h.frame(vec![Event::Paste(text.clone())]);
    assert_eq!(status(&h), "The clipboard holds song bars, not a pattern");
    h.app.open_pattern_editor(0);
    h.calls(2);
    h.frame(vec![Event::Paste(text)]);
    assert_eq!(status(&h), "The clipboard holds song bars, not a pattern");
    assert_eq!(h.steps(), steps);
    // Edit > Paste Pattern is the pattern's, also with the focus on the Song Editor
    h.command(Cmd::SongEditor);
    assert!(h.app.song_editor_focused());
    h.app.panel.focus = 2;
    let (r, _) = h.edit_menu("Paste Pattern");
    h.hover(r.center());
    h.button(r.center(), true);
    h.button(r.center(), false);
    assert!(h.paste_asked && h.app.song_editor_focused());
    // the window system answers in the next frame
    h.frame(vec![Event::Paste(pattern.into())]);
    h.calls(2);
    assert_eq!(h.app.undo_name(), Some("Paste Pattern"));
    // and the next Ctrl/Cmd+V is the window's again
    h.frame(vec![Event::Paste(pattern.into())]);
    assert_eq!(status(&h), "The clipboard holds a pattern, not song bars");
}

/// While Record is on nothing is edited; the ruler, the scroll row, M and S go on.
#[test]
fn record_locks_the_edits() {
    let mut h = Harness::new();
    let was = h.cells();
    h.select(0, 3, 2, 8);
    h.frame(vec![Event::Copy]);
    let text = h.copied.take().unwrap();
    h.send(Command::Record(true));
    assert!(h.app.panel.transport.recording);
    h.app.set_song_editor_tool(Mode::Paint, 9);
    let p = h.at(0, 3);
    h.click(p);
    for n in ["erase", "Cut", "Clear", "Paste"] {
        h.hit(n);
    }
    assert_eq!(h.app.song_editor_tool().0, Mode::Paint);
    h.key(Key::Delete);
    h.frame(vec![Event::Cut]);
    h.frame(vec![Event::Paste(text)]);
    assert_eq!(
        h.app.status.as_deref(),
        Some("Song Editor: no edits while Record is on")
    );
    h.calls(2);
    assert_eq!(h.cells(), was);
    assert_eq!(h.steps(), (0, 0));
    h.hit("S1");
    assert_eq!(h.audio.current().frame.solo, 1);
    let p = h.ruler(5);
    h.click(p);
    assert_eq!(h.tick(), 5 * BAR);
    h.send(Command::Record(false));
    let p = h.at(0, 3);
    h.click(p);
    assert_eq!(h.cells(), with(&was, 0, 3, 4, Some(9)));
}

/// An edit while the song plays: the song sounds as before up to the bar line after it, and
/// the section then plays the new pattern.
#[test]
fn an_edit_while_playing_is_heard_from_the_bar_line() {
    // per call the tick before it and its audio
    let play = |edit: bool| {
        let mut h = Harness::new();
        h.send(Command::LoopOn(false));
        h.app.panel.press("transport.play", 0.0);
        let mut calls = Vec::new();
        while h.tick() < 3 * BAR {
            if edit && calls.len() == 20 {
                assert_eq!(h.tick() / BAR, 0);
                // the 303-2 plays A6 there
                h.app.song_act(Act::Fill {
                    row: 1,
                    start: 0,
                    end: 4,
                    cell: Some(1),
                });
            }
            calls.push((h.tick(), h.calls(1)));
        }
        let c = h.cells();
        assert_eq!(
            c[1][..5],
            if edit { [1, 1, 1, 1, 5] } else { [5; 5] }.map(Some)
        );
        calls
    };
    let (plain, edited) = (play(false), play(true));
    assert_eq!(plain.len(), edited.len());
    let d = plain.iter().zip(&edited).position(|(a, b)| a.1 != b.1);
    let tick = plain[d.expect("another pattern")].0;
    assert!((BAR - 10..2 * BAR).contains(&tick), "{tick}");
}

#[test]
fn the_place_and_the_width_are_saved() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ui.toml");
    let mut h = Harness::open(SONG);
    h.app.settings = Settings::load_from(&file);
    h.command(Cmd::SongEditor);
    h.calls(4);
    let w = h.app.song_editor_window().unwrap();
    let height = w.height();
    // the right edge
    let p = w.right_center() + vec2(-1.0, 0.0);
    h.drag(&[p, p - vec2(50.0, 0.0), p - vec2(100.0, 0.0)]);
    let r = h.app.song_editor_window().unwrap();
    assert!((r.width() - (w.width() - 100.0)).abs() < 3.0, "{r:?} {w:?}");
    assert!((r.height() - height).abs() < 1.0);
    // never less than the toolbar
    let p = r.right_center() + vec2(-1.0, 0.0);
    h.drag(&[p, p - vec2(200.0, 0.0), p - vec2(500.0, 0.0)]);
    let r = h.app.song_editor_window().unwrap();
    assert!(r.contains_rect(h.app.song_editor_hit("Clear").unwrap()));
    // the title bar
    let p = r.left_top() + vec2(30.0, 14.0);
    h.drag(&[p, p + vec2(20.0, 30.0), p + vec2(40.0, 60.0)]);
    let r = h.app.song_editor_window().unwrap();
    let s = Settings::load_from(&file);
    let [x, y] = s.song_editor_pos.unwrap();
    assert!((Pos2::new(x as f32, y as f32) - r.min).length() < 1.5);
    let width = s.song_editor_width.unwrap() as f32;
    // it opens there again
    let mut h = Harness::open(SONG);
    h.app.settings = Settings::load_from(&file);
    h.command(Cmd::SongEditor);
    h.calls(4);
    let again = h.app.song_editor_window().unwrap();
    assert!((again.min - r.min).length() < 1.5, "{again:?} {r:?}");
    assert!((again.width() - r.width()).abs() < 2.0, "{width}");
}

/// The last bars: a move, a paste and a fill end at bar 999.
#[test]
fn edits_end_at_bar_999() {
    let mut h = Harness::new();
    let was = h.cells();
    h.hit("bar");
    h.frame(vec![Event::Text("990".into())]);
    h.key(Key::Enter);
    let view = h.view();
    // (the field's text was replaced or added to: near the end either way)
    assert!(view >= 980, "{view}");
    h.select(1, 1, 990, 996);
    let d = [h.at(1, 991), h.at(1, 996)];
    h.drag(&d);
    let mut want = was.clone();
    want[1][990..995].fill(None);
    want[1][995..999].copy_from_slice(&was[1][990..994]);
    assert_eq!(h.cells(), want);
    let s = h.app.song_editor_selection().unwrap();
    assert_eq!((s.start, s.end), (995, 999));
    for t in &h.tracks()[1..5] {
        assert!(t.iter().all(|e| e.tick <= 998 * BAR));
    }
    // a press right of the last bar does nothing
    h.app.set_song_editor_tool(Mode::Erase, 0);
    let p = h.at(0, 998) + vec2(20.0, 0.0);
    h.click(p);
    assert_eq!(h.cells(), want);
}

/// A text from elsewhere, with tracks the window never copies together.
#[test]
fn a_paste_may_leave_tracks_out() {
    let mut h = Harness::new();
    let was = h.cells();
    let mut bars = Bars::default();
    bars.0[0] = Some(vec![Some(3), None]);
    bars.0[3] = Some(vec![None, Some(4)]);
    h.select(1, 1, 40, 41);
    h.frame(vec![Event::Paste(bars_text(&bars))]);
    h.calls(2);
    let mut want = was.clone();
    want[0][40..42].copy_from_slice(&[Some(3), None]);
    want[3][40..42].copy_from_slice(&[None, Some(4)]);
    assert_eq!(h.cells(), want);
    assert_eq!(h.app.song_editor_selection(), None);
}

/// The web page builds its engine again when the browser stopped the audio: the solo stays.
#[test]
fn the_solo_outlives_an_audio_restart() {
    let mut h = Harness::new();
    h.hit("S3");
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
    // the engine waits for Play behind the stopped one
    h.key(Key::Space);
    h.calls(3);
    assert_eq!(h.audio.current().frame.solo, 0b100);
}
