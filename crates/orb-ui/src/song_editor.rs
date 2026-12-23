//! Edit > Song Editor... (task-387, docs/ui_spec.md section 29): the song's patterns on a
//! timeline. A window of the standalone app and the web page, in song mode only: a toolbar, the
//! bar ruler with the loop, the four pattern tracks (303-1, 303-2, 808, 909) with a mute and a
//! solo each, and the row that scrolls the view over the 999 bars.
//!
//! What a bar plays comes from the track events ([`Link::bars`](crate::link::Link::bars)); an
//! edit goes back as runs of bars ([`Link::write_bars`](crate::link::Link::write_bars)), one
//! step of the history each. A drag is shown as it goes and written when it ends.

use egui::{Color32, Context, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};
use orb_engine::seq::bars::{BARS, ROWS, Run};
use rbs::json::Refused;
use rbs::json::bars::{Bars, bars_text, read_bars};

use crate::app::App;
use crate::behavior;
use crate::editor_frame::{self as frame, Placing};
use crate::link::is_empty_pattern;
use crate::menu::{ROW_NAMES, pattern_name};
use crate::model::BAR;
use crate::palette::{AMBER, BG, INK, INK_DIM, SLATE_DARK, SLATE_LINE};

/// The Edit menu's item.
pub const MENU_ITEM: &str = "Song Editor...";
const TITLE: &str = "Song Editor";
/// The window's value of `App::editor_focus` (the pattern editors' are their rows, 0 to 3).
pub(crate) const FOCUS: usize = ROWS;
/// The status line while a solo goes on with the window out of sight.
const SOLO_ON: &str = "Song Editor: solo is still on";

/// The width of a bar, the height of a track, the ruler and the scroll row, and the width of the
/// tracks' heads (the name, M and S), in points.
pub const BAR_W: f32 = 20.0;
const TRACK_H: f32 = 30.0;
const RULER_H: f32 = 20.0;
const SCROLL_H: f32 = 20.0;
const HEAD_W: f32 = 88.0;
/// The room of the window's resize corner, right of the scroll row.
const CORNER: f32 = 14.0;
/// The bars from one number of the ruler to the next, also a long group's names.
const NUMBER_STEP: u16 = 4;
/// The width the window opens with, where the main window has the room.
const WIDTH: f32 = 600.0;
/// How far the mouse moves before a press is a drag.
const DRAG_FROM: f32 = 4.0;
/// How near the loop's end a press on the ruler takes it.
const LOOP_GRIP: f32 = 5.0;
/// The seconds between two bars the view moves while a drag is past its edge.
const EDGE_STEP: f64 = 0.05;
/// The size of M, S and the follow button.
const HEAD_BUTTON: Vec2 = vec2(18.0, 18.0);
/// The size of a tool's button.
const TOOL: Vec2 = vec2(26.0, 20.0);

const BOX: Color32 = Color32::from_rgb(0x46, 0x62, 0x85);
const BOX_LINE: Color32 = Color32::from_rgb(0x7f, 0xa2, 0xca);
const LOOP: Color32 = Color32::from_rgb(0x3f, 0xb8, 0x8a);
const MUTED: Color32 = Color32::from_rgb(0xd8, 0x4a, 0x3a);
const ERASE: Color32 = Color32::from_rgb(0xff, 0x6a, 0x5a);

/// A pattern's box, in points: the space above and below it, the space left of it (the bar
/// line's), the radius of its corners, and the notch at a bar line inside it (half its width and
/// its depth).
const BOX_Y: f32 = 2.0;
const BOX_GAP: f32 = 1.0;
const BOX_R: f32 = 3.0;
const NOTCH: Vec2 = vec2(3.0, 4.0);
/// The gaps in the outline of an empty pattern's box.
const DASH_GAP: f32 = 2.0;

/// What each bar of each track plays.
type Cells = [Vec<Option<u8>>; ROWS];

/// What the mouse does on the tracks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Select and move.
    #[default]
    Select,
    Paint,
    /// Take the pattern number of a bar; then the mode is [`Mode::Paint`].
    Pick,
    Erase,
}

impl Mode {
    const ALL: [Mode; 4] = [Mode::Select, Mode::Paint, Mode::Pick, Mode::Erase];

    /// The button's name for the tests, and its tooltip.
    fn texts(self) -> (&'static str, &'static str) {
        match self {
            Mode::Select => (
                "select",
                "Select and move. Drag the selection to move it, with Alt to copy it.",
            ),
            Mode::Paint => (
                "paint",
                "Paint the chosen pattern. With Shift to the end of the song, with Alt pick.",
            ),
            Mode::Pick => ("pick", "Pick a pattern from the tracks, then paint."),
            Mode::Erase => ("erase", "Erase. With Shift to the end of the song."),
        }
    }
}

/// Bars `start..end` (from 0) of the tracks `top..=bottom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub top: usize,
    pub bottom: usize,
    pub start: u16,
    pub end: u16,
}

impl Selection {
    fn of(a: (usize, u16), b: (usize, u16)) -> Self {
        Selection {
            top: a.0.min(b.0),
            bottom: a.0.max(b.0),
            start: a.1.min(b.1),
            end: a.1.max(b.1) + 1,
        }
    }

    fn holds(&self, row: usize, bar: u16) -> bool {
        (self.top..=self.bottom).contains(&row) && (self.start..self.end).contains(&bar)
    }

    fn rows(&self) -> std::ops::RangeInclusive<usize> {
        self.top..=self.bottom
    }
}

/// What the window asks the app for.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// The song position goes to this bar (from 0).
    Locate(u16),
    /// The loop becomes these bars, the end not included.
    Loop(u16, u16),
    /// Track r's mixer channel is muted or not, as on the panel.
    Mute(usize),
    /// Track r's solo goes on or off.
    Solo(usize),
    Copy,
    Cut,
    Paste,
    Clear,
    /// Bars `start..end` of a track get a pattern or none.
    Fill {
        row: usize,
        start: u16,
        end: u16,
        cell: Option<u8>,
    },
    /// The selection moves (or with `copy` is copied) to this first bar.
    Move {
        to: u16,
        copy: bool,
    },
}

/// A press on the ruler or the tracks.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    /// On the ruler: the position, or as a drag a new loop from this bar.
    Ruler(u16),
    /// The loop's start or end, the other one in bars.
    LoopStart(u16),
    LoopEnd(u16),
    /// Selecting from this track and bar.
    Select(usize, u16),
    /// Moving the selection, pressed on this track and bar.
    Move(usize, u16),
    /// Painting or erasing track `row`, the bars `start..end` so far.
    Stroke {
        row: usize,
        start: u16,
        end: u16,
        cell: Option<u8>,
        /// With Shift: to the end of the song.
        fill: bool,
    },
    /// Nothing more until the button goes up (a pick).
    Done,
}

#[derive(Clone, Copy, Debug)]
struct Press {
    drag: Drag,
    from: Pos2,
    /// The mouse went far enough for a drag.
    moved: bool,
    /// When the view moved last with the mouse past its edge.
    edge: f64,
}

/// What the last frame drew, for the tests.
#[derive(Clone, Debug, Default)]
struct Hits {
    grid: Option<Rect>,
    ruler: Option<Rect>,
    buttons: Vec<(&'static str, Rect)>,
    names: Vec<(usize, u16)>,
    boxes: Vec<SpanHit>,
}

/// A drawn box: its track, its bars and whether its pattern is empty.
pub type SpanHit = (usize, std::ops::Range<u16>, bool);

/// The window's state.
#[derive(Debug, Default)]
pub struct SongEditor {
    /// Open, though out of sight in pattern mode.
    open: bool,
    win: Placing,
    /// The window's width at the last frame, and whether the user changed it since the last save.
    width: Option<f32>,
    resized: bool,
    mode: Mode,
    /// The pattern Paint writes.
    pattern: u8,
    /// The first bar in view.
    view: u16,
    /// The bars in view at the last frame.
    shown: u16,
    /// What is left of a scroll shorter than a bar.
    scroll: f32,
    /// The view stays where it is; else it goes with the playhead (the follow button). The user
    /// moved it or works on the tracks; the next Play ends it.
    paused: bool,
    was_playing: bool,
    /// The window is in sight.
    visible: bool,
    /// The view is to show the song position in the next frame.
    reveal: bool,
    selection: Option<Selection>,
    press: Option<Press>,
    /// A held scroll arrow: when it went down and the steps it made.
    held: Option<(f64, u32)>,
    /// The open song ([`App::doc_serial`]) the selection is of.
    song: Option<u64>,
    /// The empty patterns of each track, a bit each, at this [`crate::link::Link::pattern_rev`].
    empty: (Option<u64>, [u32; ROWS]),
    hits: Hits,
}

/// What the window shows of the app.
struct Shown {
    cells: Cells,
    /// The patterns that play nothing, a bit each ([`is_empty_pattern`]).
    empty: [u32; ROWS],
    /// The song position in bars, and whether the song plays.
    at: f32,
    looping: bool,
    /// The loop in bars.
    range: (u16, u16),
    muted: [bool; ROWS],
    solo: u8,
    /// Record is on: nothing is edited.
    locked: bool,
}

impl SongEditor {
    /// Moves the first bar in view by `n` bars, over the whole song.
    fn scroll_by(&mut self, n: i32) {
        self.view = (self.view as i32 + n).clamp(0, BARS as i32 - 1) as u16;
    }

    /// The user moved the view: it stays there while the song plays on.
    fn scroll_user(&mut self, n: i32) {
        if n != 0 {
            self.scroll_by(n);
            self.paused = true;
        }
    }

    /// Brings bar `bar` into view, at its left edge when it is out of it.
    fn show_bar(&mut self, bar: u16) {
        if bar < self.view || bar >= self.view + self.shown.max(1) {
            self.view = bar.min(BARS - 1);
        }
    }

    /// Brings the bars `start..end` into view with the least move, the first one in any case.
    fn show_bars(&mut self, start: u16, end: u16) {
        if start < self.view {
            self.view = start;
        } else if end > self.view + self.shown {
            self.view = start.min(end.saturating_sub(self.shown));
        }
    }
}

/// The runs that write `new` over the bars of `ranges` (a track, its first bar and the end), the
/// tracks where nothing changes left out.
fn runs(old: &Cells, new: &Cells, ranges: &[(usize, u16, u16)]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for row in 0..ROWS {
        let mut mine = vec![false; BARS as usize];
        for &(_, a, b) in ranges.iter().filter(|r| r.0 == row) {
            mine[a as usize..b as usize].fill(true);
        }
        if (0..BARS as usize).all(|i| !mine[i] || old[row][i] == new[row][i]) {
            continue;
        }
        for i in (0..BARS).filter(|&i| mine[i as usize]) {
            let cell = new[row][i as usize];
            match out.last_mut() {
                Some(r) if r.row as usize == row && r.end == i && r.cell == cell => r.end += 1,
                _ => out.push(Run {
                    row: row as u8,
                    start: i,
                    end: i + 1,
                    cell,
                }),
            }
        }
    }
    out
}

/// `cells` with the bars of `s` at first bar `to` (the bars past the end left out) and, unless
/// they are copied, none where they were; and the ranges this writes.
fn moved(cells: &Cells, s: Selection, to: u16, copy: bool) -> (Cells, Vec<(usize, u16, u16)>) {
    let mut new = cells.clone();
    let mut ranges = Vec::new();
    let n = (s.end - s.start).min(BARS - to);
    for row in s.rows() {
        if !copy {
            new[row][s.start as usize..s.end as usize].fill(None);
            ranges.push((row, s.start, s.end));
        }
        let from = &cells[row][s.start as usize..(s.start + n) as usize];
        new[row][to as usize..(to + n) as usize].copy_from_slice(from);
        ranges.push((row, to, to + n));
    }
    (new, ranges)
}

/// The bars around `bar` of a track that play its pattern: the group's first bar and its end.
fn group(track: &[Option<u8>], bar: u16) -> (u16, u16) {
    let p = track[bar as usize];
    let mut a = bar as usize;
    while a > 0 && track[a - 1] == p {
        a -= 1;
    }
    let mut b = bar as usize + 1;
    while b < track.len() && track[b] == p {
        b += 1;
    }
    (a as u16, b as u16)
}

/// The drawing area: the tracks right of their heads, and the first bar at the left edge.
#[derive(Clone, Copy)]
struct Area {
    grid: Rect,
    view: u16,
}

impl Area {
    fn x(&self, bar: f32) -> f32 {
        self.grid.left() + (bar - self.view as f32) * BAR_W
    }

    /// The bars at least partly in view.
    fn bars(&self) -> std::ops::Range<u16> {
        let n = (self.grid.width() / BAR_W).ceil() as u16;
        self.view..(self.view + n).min(BARS)
    }

    /// The bar under `x`, held to the bars in view.
    fn bar(&self, x: f32) -> u16 {
        let x = x.clamp(self.grid.left(), self.grid.right() - 0.5);
        let b = ((x - self.grid.left()) / BAR_W) as u16;
        (self.view + b).min(BARS - 1)
    }

    /// The bar line nearest to `x`.
    fn line(&self, x: f32) -> u16 {
        let b = ((x - self.grid.left()) / BAR_W).round().max(0.0);
        (self.view + b as u16).min(BARS)
    }

    fn row(&self, y: f32) -> usize {
        (((y - self.grid.top()) / TRACK_H).max(0.0) as usize).min(ROWS - 1)
    }

    /// Bars `start..end` of the tracks `top..=bottom`.
    fn rect(&self, top: usize, bottom: usize, start: u16, end: u16) -> Rect {
        Rect::from_min_max(
            pos2(self.x(start as f32), self.grid.top() + top as f32 * TRACK_H),
            pos2(
                self.x(end as f32),
                self.grid.top() + (bottom + 1) as f32 * TRACK_H,
            ),
        )
    }
}

impl App {
    /// Edit > Song Editor...: opens the window or brings it to the front; it takes the focus.
    /// Nothing outside song mode and in a plugin.
    pub fn open_song_editor(&mut self) {
        if !self.can_init() || self.is_plugin() {
            return;
        }
        let e = &mut self.song_editor;
        e.win.open(e.open);
        e.reveal |= !e.open;
        e.open = true;
        self.editor_focus = Some(FOCUS);
    }

    /// Whether the Song Editor is open and in sight, with the focus: Cut, Copy, Paste, Delete
    /// and Backspace are its own then.
    pub fn song_editor_focused(&self) -> bool {
        self.song_editor.visible && self.editor_focus == Some(FOCUS)
    }

    /// Where the window was drawn last (`None` when closed or hidden).
    pub fn song_editor_window(&self) -> Option<Rect> {
        self.song_editor
            .win
            .window
            .filter(|_| self.song_editor.visible)
    }

    /// Where the window drew bar `bar` (from 0) of track `row` last, wherever that is.
    pub fn song_editor_bar(&self, row: usize, bar: u16) -> Option<Rect> {
        let grid = self.song_editor.hits.grid?;
        let view = self.song_editor.view;
        Some(Area { grid, view }.rect(row, row, bar, bar + 1))
    }

    /// Where the window drew bar `bar` of the ruler last.
    pub fn song_editor_ruler(&self, bar: u16) -> Option<Rect> {
        let r = self.song_editor.hits.ruler?;
        let b = self.song_editor_bar(0, bar)?;
        Some(Rect::from_x_y_ranges(b.x_range(), r.y_range()))
    }

    /// Where the window drew its button or value `name` last ("pattern", "select", "paint",
    /// "pick", "erase", "Copy", "Cut", "Paste", "Clear", "M1".."S4", "left", "bar", "right").
    pub fn song_editor_hit(&self, name: &str) -> Option<Rect> {
        let b = &self.song_editor.hits.buttons;
        b.iter().find(|(n, _)| *n == name).map(|&(_, r)| r)
    }

    /// The tracks and bars (from 0) the window drew a pattern's name on last.
    pub fn song_editor_names(&self) -> &[(usize, u16)] {
        &self.song_editor.hits.names
    }

    /// The first bar in view (from 0) and the number of bars wholly in view.
    pub fn song_editor_view(&self) -> (u16, u16) {
        (self.song_editor.view, self.song_editor.shown)
    }

    /// The mode and the chosen pattern.
    pub fn song_editor_tool(&self) -> (Mode, u8) {
        (self.song_editor.mode, self.song_editor.pattern)
    }

    /// The boxes the last frame drew.
    pub fn song_editor_boxes(&self) -> &[SpanHit] {
        &self.song_editor.hits.boxes
    }

    /// Whether the view goes with the playhead, as the follow button shows.
    pub fn song_editor_follows(&self) -> bool {
        !self.song_editor.paused
    }

    /// Sets the mode and the chosen pattern, as the toolbar does.
    pub fn set_song_editor_tool(&mut self, mode: Mode, pattern: u8) {
        self.song_editor.mode = mode;
        self.song_editor.pattern = pattern.min(31);
    }

    pub fn song_editor_selection(&self) -> Option<Selection> {
        self.song_editor.selection
    }

    pub fn set_song_editor_selection(&mut self, s: Option<Selection>) {
        self.song_editor.selection = s;
    }

    /// Writes `new` over `ranges` of the song as one step of the history, `what`. False when
    /// the song has no room for the events.
    fn song_write(
        &mut self,
        what: &'static str,
        new: &Cells,
        ranges: &[(usize, u16, u16)],
    ) -> bool {
        // what the panel did before goes first
        self.note_edits();
        let Some(link) = &mut self.link else {
            return false;
        };
        link.forward(&mut self.panel);
        let runs = runs(&link.bars(), new, ranges);
        if runs.is_empty() {
            return true;
        }
        if !link.write_bars(what, runs) {
            self.status = Some("Song Editor: the song has no room for more events".into());
            return false;
        }
        self.doc.modified = true;
        true
    }

    /// Runs what the window or its keys asked for. An edit while Record is on does nothing.
    pub fn song_act(&mut self, a: Act) {
        let Some(link) = &self.link else {
            return;
        };
        let recording = self.panel.transport.recording;
        let selection = self.song_editor.selection;
        match a {
            Act::Locate(bar) => {
                self.panel.locate_bar(bar as i32);
                self.song_editor.paused = false;
            }
            Act::Loop(start, end) => self.panel.set_loop_bars(start as i32, end as i32),
            Act::Mute(r) => self.panel.press(&mute_id(r), 0.0),
            Act::Solo(r) => {
                let solo = link.solo() ^ 1 << r;
                if let Some(link) = &mut self.link {
                    link.set_solo(solo);
                }
            }
            Act::Copy => {
                self.song_copy();
            }
            _ if recording => {
                self.status = Some("Song Editor: no edits while Record is on".into());
            }
            Act::Cut => {
                if self.song_copy() {
                    self.song_clear("Cut Bars");
                }
            }
            Act::Clear => {
                self.song_clear("Clear Bars");
            }
            Act::Paste => match self.clipboard.read() {
                Some(text) => self.song_paste_text(&text),
                None => self.status = Some("The clipboard holds no song bars".into()),
            },
            Act::Fill {
                row,
                start,
                end,
                cell,
            } => {
                let mut new = link.bars();
                new[row][start as usize..end as usize].fill(cell);
                let what = match cell {
                    Some(_) => "Paint Bars",
                    None => "Erase Bars",
                };
                self.song_write(what, &new, &[(row, start, end)]);
            }
            Act::Move { to, copy } => {
                let Some(s) = selection else {
                    return;
                };
                let to = to.min(BARS - 1);
                let (new, ranges) = moved(&link.bars(), s, to, copy);
                let what = if copy { "Copy Bars" } else { "Move Bars" };
                if self.song_write(what, &new, &ranges) {
                    self.song_editor.selection = Some(Selection {
                        start: to,
                        end: (to + (s.end - s.start)).min(BARS),
                        ..s
                    });
                }
            }
        }
    }

    /// The selected bars to the clipboard; whether there were any.
    fn song_copy(&mut self) -> bool {
        let (Some(s), Some(link)) = (self.song_editor.selection, &self.link) else {
            self.status = Some("Song Editor: no bars are selected".into());
            return false;
        };
        let cells = link.bars();
        let mut bars = Bars::default();
        for row in s.rows() {
            bars.0[row] = Some(cells[row][s.start as usize..s.end as usize].to_vec());
        }
        let text = bars_text(&bars);
        // as `App::copy_pattern_at`: a memory clipboard has it at once
        self.clipboard.copied(&text);
        self.clip_text = Some(text);
        self.status = Some(format!(
            "Song Editor: {} copied",
            bar_count(s.end - s.start)
        ));
        true
    }

    fn song_clear(&mut self, what: &'static str) {
        let (Some(s), Some(link)) = (self.song_editor.selection, &self.link) else {
            self.status = Some("Song Editor: no bars are selected".into());
            return;
        };
        let mut new = link.bars();
        let ranges: Vec<_> = s.rows().map(|r| (r, s.start, s.end)).collect();
        for r in s.rows() {
            new[r][s.start as usize..s.end as usize].fill(None);
        }
        if self.song_write(what, &new, &ranges) {
            self.song_editor.paused = true;
            let done = if what == "Cut Bars" { "cut" } else { "cleared" };
            let n = bar_count(s.end - s.start);
            self.status = Some(format!("Song Editor: {n} {done}"));
        }
    }

    /// The bars in `text`, the clipboard's, at the start of the selection, else at the song
    /// position, on the tracks they were copied from. The pasted bars become the selection.
    pub fn song_paste_text(&mut self, text: &str) {
        let bars = match read_bars(text) {
            Ok(bars) => bars,
            Err(Refused::NotPattern) => {
                let pattern = crate::pattern_json::parse_for(text, "303");
                self.status = Some(match pattern {
                    Err(Refused::NotPattern) => "The clipboard holds no song bars".into(),
                    _ => "The clipboard holds a pattern, not song bars".into(),
                });
                return;
            }
            Err(Refused::Invalid(why)) => {
                self.status = Some(format!("The clipboard's song bars are not valid: {why}"));
                return;
            }
        };
        if self.panel.transport.recording {
            self.status = Some("Song Editor: no edits while Record is on".into());
            return;
        }
        let Some(link) = &self.link else {
            return;
        };
        let to = match self.song_editor.selection {
            Some(s) => s.start,
            None => ((self.panel.transport.position / BAR) as u16).min(BARS - 1),
        };
        let n = (bars.len() as u16).min(BARS - to);
        let mut new = link.bars();
        let mut ranges = Vec::new();
        for (row, t) in bars.0.iter().enumerate() {
            if let Some(t) = t {
                new[row][to as usize..(to + n) as usize].copy_from_slice(&t[..n as usize]);
                ranges.push((row, to, to + n));
            }
        }
        if !self.song_write("Paste Bars", &new, &ranges) {
            return;
        }
        self.song_editor.paused = true;
        self.song_editor.show_bars(to, to + n);
        let (top, bottom) = (ranges[0].0, ranges[ranges.len() - 1].0);
        // (a text from elsewhere may leave a track out between two)
        self.song_editor.selection = (bottom - top + 1 == ranges.len()).then_some(Selection {
            top,
            bottom,
            start: to,
            end: to + n,
        });
        self.status = Some(format!(
            "Song Editor: {} pasted at bar {}",
            bar_count(n),
            to + 1
        ));
    }

    /// Draws the window when it is open and the song is in song mode, and runs what it asks
    /// for.
    pub(crate) fn song_editor_ui(&mut self, ctx: &Context) {
        let t = &self.panel.transport;
        let (playing, song_mode, at) = (t.playing, t.song_mode, t.position as f32 / BAR as f32);
        let serial = self.doc_serial;
        let e = &mut self.song_editor;
        if e.song != Some(serial) {
            // another song: nothing of the old one is selected
            e.song = Some(serial);
            e.selection = None;
            e.press = None;
            e.reveal = true;
        }
        if playing && !e.was_playing {
            e.paused = false;
        }
        e.was_playing = playing;
        let Some(link) = self.link.as_ref().filter(|_| e.open && song_mode) else {
            // in pattern mode the window is out of sight, not closed
            if std::mem::take(&mut e.visible) {
                e.press = None;
                // back at its place, as a window that opens
                e.win.open(false);
                self.song_solo_note();
            }
            return;
        };
        e.visible = true;
        let rev = Some(link.pattern_rev());
        if e.empty.0 != rev {
            let bits = |r| {
                (0..32)
                    .filter(|&p| is_empty_pattern(r, link.pattern(r, p)))
                    .fold(0, |m, p| m | 1 << p)
            };
            e.empty = (rev, std::array::from_fn(bits));
        }
        let shown = Shown {
            cells: link.bars(),
            empty: e.empty.1,
            at,
            looping: t.looping,
            range: (
                (t.loop_start / BAR).clamp(0, BARS as i32 - 1) as u16,
                (t.loop_end / BAR).clamp(1, BARS as i32) as u16,
            ),
            muted: std::array::from_fn(|r| !self.panel.toggle_on(&mute_id(r))),
            solo: link.solo(),
            locked: t.recording,
        };
        // (a press is on the bar the user saw: the view does not move before it is taken)
        let pressed = ctx.input(|i| i.pointer.primary_pressed());
        let still = e.press.is_none() && !pressed;
        if e.shown > 0 && still && (!e.paused || e.reveal) {
            e.show_bar(at as u16);
            e.reveal = false;
        }
        let saved = self.settings.song_editor_width.map(|w| w as f32);
        let spec = frame::Spec {
            id: egui::Id::unique("orb_song_editor"),
            title: TITLE,
            saved: self.settings.song_editor_pos,
            guess: vec2(WIDTH, 240.0),
            keep: true,
            width: Some(
                saved
                    .unwrap_or(WIDTH)
                    .min(ctx.content_rect().width() - 2.0 * crate::layout::DIALOG_MARGIN),
            ),
        };
        let mut acts = Vec::new();
        let mut win = std::mem::take(&mut e.win);
        let mut width = 0.0;
        let out = frame::show_window(ctx, spec, &mut win, |ui| {
            width = window_ui(ui, e, &shown, &mut acts);
        });
        e.win = win;
        // the width is saved once the window is let go
        let down = ctx.input(|i| i.pointer.any_down());
        e.resized |= down && e.width.is_some_and(|w| w != width);
        e.width = Some(width);
        let resized = !down && std::mem::take(&mut e.resized);
        if out.pressed {
            self.editor_focus = Some(FOCUS);
        }
        if !acts.is_empty() {
            ctx.request_repaint();
        }
        for a in acts {
            self.song_act(a);
        }
        if let Some(pos) = out.save {
            self.settings.set_song_editor_pos(Some(pos));
        }
        if resized {
            self.settings
                .set_song_editor_width(Some(width.round() as i32));
        }
        if (out.save.is_some() || resized)
            && let Err(e) = self.settings.save()
        {
            self.fail(e);
        }
        if !out.open {
            let e = &mut self.song_editor;
            e.open = false;
            e.visible = false;
            e.press = None;
            self.editor_unfocus(FOCUS);
            self.song_solo_note();
        }
    }

    /// Says that a solo goes on without its window.
    fn song_solo_note(&mut self) {
        if self.link.as_ref().is_some_and(|l| l.solo() != 0) {
            self.status = Some(SOLO_ON.into());
        }
    }
}

/// The panel's mute button of track `r`'s mixer channel (lit while the channel is heard).
fn mute_id(r: usize) -> String {
    format!("mixer{}.mute", r + 1)
}

fn bar_count(n: u16) -> String {
    format!("{n} bar{}", if n == 1 { "" } else { "s" })
}

/// The window's content; what it asks for goes to `acts`. Its width.
fn window_ui(ui: &mut Ui, e: &mut SongEditor, s: &Shown, acts: &mut Vec<Act>) -> f32 {
    e.hits.buttons.clear();
    e.hits.names.clear();
    e.hits.boxes.clear();
    frame::compact(ui);
    toolbar(ui, e, s, acts);
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.add_space(4.0);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(
        vec2(w, RULER_H + ROWS as f32 * TRACK_H + 4.0 + SCROLL_H),
        Sense::hover(),
    );
    let ruler = Rect::from_min_max(
        pos2(rect.left() + HEAD_W, rect.top()),
        pos2(rect.right(), rect.top() + RULER_H),
    );
    let grid = Rect::from_min_size(
        ruler.left_bottom(),
        vec2(ruler.width(), ROWS as f32 * TRACK_H),
    );
    e.shown = (grid.width() / BAR_W).floor().max(1.0) as u16;
    e.hits.ruler = Some(ruler);
    e.hits.grid = Some(grid);
    wheel(ui, e, Rect::from_min_max(rect.min, grid.max));
    follow_button(
        ui,
        e,
        s,
        pos2(rect.left() + HEAD_W - 16.0, ruler.center().y),
    );
    for r in 0..ROWS {
        head(ui, e, s, r, rect.left(), acts);
    }
    scroll_row(ui, e, grid);
    let r = ui.interact(
        ruler,
        ui.scope_id().with("song_ruler"),
        Sense::click_and_drag(),
    );
    let g = ui.interact(
        grid,
        ui.scope_id().with("song_grid"),
        Sense::click_and_drag(),
    );
    let preview = mouse(ui, e, s, (&r, &g), acts);
    let a = Area { grid, view: e.view };
    paint_tracks(ui, e, s, a, &preview);
    paint_ruler(ui, s, a, ruler, preview.range.unwrap_or(s.range));
    w
}

/// The pattern selector, the modes and the edit buttons.
fn toolbar(ui: &mut Ui, e: &mut SongEditor, s: &Shown, acts: &mut Vec<Act>) {
    const LOCKED: &str = "No edits while Record is on.";
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!s.locked, |ui| {
            pattern_menu(ui, e);
            ui.add_space(6.0);
            for m in Mode::ALL {
                let (name, tip) = m.texts();
                let tip = if ui.ctx().os().is_mac() {
                    tip.replace("Alt", "Option")
                } else {
                    tip.into()
                };
                let (rect, r) = ui.allocate_exact_size(TOOL, Sense::click());
                e.hits.buttons.push((name, rect));
                let v = ui.style().interact_selectable(&r, e.mode == m);
                ui.painter().rect(
                    rect,
                    v.corner_radius,
                    v.weak_bg_fill,
                    v.bg_stroke,
                    egui::StrokeKind::Inside,
                );
                let color = if ui.is_enabled() {
                    v.fg_stroke.color
                } else {
                    INK_DIM.gamma_multiply(0.5)
                };
                tool_icon(ui.painter(), rect.center(), m, color);
                if r.on_hover_text(tip)
                    .on_disabled_hover_text(LOCKED)
                    .clicked()
                {
                    e.mode = m;
                    e.press = None;
                }
            }
        });
        ui.add_space(6.0);
        for (name, act) in [
            ("Copy", Act::Copy),
            ("Cut", Act::Cut),
            ("Paste", Act::Paste),
            ("Clear", Act::Clear),
        ] {
            let edits = act != Act::Copy;
            let on = (act == Act::Paste || e.selection.is_some()) && !(edits && s.locked);
            let r = ui.add_enabled(on, egui::Button::new(name));
            e.hits.buttons.push((name, r.rect));
            let why = if edits && s.locked {
                LOCKED
            } else {
                "Select bars first."
            };
            if r.on_disabled_hover_text(why).clicked() {
                acts.push(act);
            }
        }
    });
}

/// The chosen pattern's button and its pop-up, the four banks.
fn pattern_menu(ui: &mut Ui, e: &mut SongEditor) {
    let (rect, r) = ui.allocate_exact_size(vec2(44.0, TOOL.y), Sense::click());
    e.hits.buttons.push(("pattern", rect));
    let v = ui.style().interact(&r);
    let p = ui.painter();
    p.rect(
        rect,
        v.corner_radius,
        v.weak_bg_fill,
        v.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let font = egui::FontId::proportional(14.0);
    let at = pos2(rect.left() + 7.0, rect.center().y);
    let color = v.fg_stroke.color;
    let name = pattern_name(e.pattern);
    p.text(at, egui::Align2::LEFT_CENTER, name, font, color);
    let c = pos2(rect.right() - 10.0, rect.center().y);
    let pts = vec![
        c + vec2(-4.0, -2.0),
        c + vec2(4.0, -2.0),
        c + vec2(0.0, 3.0),
    ];
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    egui::Popup::menu(&r).show(|ui| {
        for bank in 0..4u8 {
            ui.horizontal(|ui| {
                frame::compact(ui);
                for k in 0..8 {
                    let n = bank * 8 + k;
                    let b = egui::Button::selectable(e.pattern == n, pattern_name(n));
                    if ui.add(b.min_size(vec2(26.0, 20.0))).clicked() {
                        e.pattern = n;
                        ui.close();
                    }
                }
            });
        }
    });
    r.on_hover_text("The pattern to paint")
        .on_disabled_hover_text("No edits while Record is on.");
}

/// A mode's icon around `c`: an arrow, a brush, a pipette, an eraser.
fn tool_icon(p: &egui::Painter, c: Pos2, m: Mode, color: Color32) {
    let line = Stroke::new(1.4, color);
    let poly = |pts: &[(f32, f32)], fill: Color32| {
        let pts = pts.iter().map(|&(x, y)| c + vec2(x, y)).collect();
        p.add(egui::Shape::convex_polygon(pts, fill, line));
    };
    let seg = |a: (f32, f32), b: (f32, f32), w: f32| {
        p.line_segment(
            [c + vec2(a.0, a.1), c + vec2(b.0, b.1)],
            Stroke::new(w, color),
        );
    };
    match m {
        Mode::Select => {
            poly(&[(-4.0, -7.0), (5.0, 1.5), (-4.0, 4.5)], color);
            seg((-0.5, 1.5), (3.0, 7.0), 2.4);
        }
        Mode::Paint => {
            // an artist's brush: a thin handle, the ferrule, and bristles with a belly that run
            // out to a bent tip
            seg((7.5, -7.5), (3.3, -3.3), 1.6);
            seg((3.0, -3.0), (0.8, -0.8), 4.0);
            poly(
                &[
                    (-2.4, -0.5),
                    (0.5, 2.4),
                    (-0.7, 4.9),
                    (-3.1, 6.5),
                    (-7.0, 7.0),
                    (-5.5, 4.9),
                    (-5.0, 2.0),
                ],
                color,
            );
        }
        Mode::Pick => {
            // the bulb, the collar and the glass tube with its tip
            seg((6.0, -6.0), (3.0, -3.0), 4.6);
            seg((-0.5, -4.5), (4.5, 0.5), 2.0);
            poly(
                &[(0.5, -2.5), (2.5, -0.5), (-4.0, 6.0), (-6.0, 4.0)],
                Color32::TRANSPARENT,
            );
            seg((-5.0, 5.0), (-7.0, 7.0), 1.6);
        }
        Mode::Erase => {
            poly(
                &[(1.0, -6.5), (7.0, -2.5), (2.5, 4.0), (-3.5, 0.0)],
                Color32::TRANSPARENT,
            );
            poly(
                &[
                    (-3.5, 0.0),
                    (2.5, 4.0),
                    (1.0, 6.0),
                    (-3.5, 6.0),
                    (-6.0, 3.8),
                ],
                color,
            );
            seg((-7.5, 7.2), (7.5, 7.2), 1.2);
        }
    }
}

/// The button left of the ruler, around `c`: whether the view goes with the playhead.
fn follow_button(ui: &Ui, e: &mut SongEditor, s: &Shown, c: Pos2) {
    let rect = Rect::from_center_size(c, HEAD_BUTTON);
    let b = ui.interact(rect, ui.scope_id().with("follow"), Sense::click());
    e.hits.buttons.push(("follow", rect));
    if b.clicked() {
        e.paused = !e.paused;
        if !e.paused {
            e.show_bar(s.at as u16);
        }
    }
    let v = ui.style().interact(&b);
    let (fill, ink) = if e.paused {
        (v.weak_bg_fill, INK_DIM)
    } else {
        (AMBER.gamma_multiply(0.25), AMBER)
    };
    let inside = egui::StrokeKind::Inside;
    let p = ui.painter();
    p.rect(rect, v.corner_radius, fill, v.bg_stroke, inside);
    follow_icon(p, c, ink);
    b.on_hover_text("Follow playhead");
}

/// The playhead, as on the ruler and the tracks, and an arrow the way it goes.
fn follow_icon(p: &egui::Painter, c: Pos2, color: Color32) {
    let poly = |pts: [(f32, f32); 3]| {
        let pts = pts.iter().map(|&(x, y)| c + vec2(x, y)).collect();
        p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    };
    let seg = |a: Vec2, b: Vec2, w: f32| {
        p.line_segment([c + a, c + b], Stroke::new(w, color));
    };
    poly([(-7.0, -6.0), (0.0, -6.0), (-3.5, -1.0)]);
    seg(vec2(-3.5, -3.0), vec2(-3.5, 6.0), 1.0);
    seg(vec2(-0.5, 2.0), vec2(4.0, 2.0), 1.4);
    poly([(3.0, -1.0), (7.0, 2.0), (3.0, 5.0)]);
}

/// A track's head: its name, M and S.
fn head(ui: &Ui, e: &mut SongEditor, s: &Shown, r: usize, left: f32, acts: &mut Vec<Act>) {
    let grid = e.hits.grid.unwrap_or(Rect::NOTHING);
    let y = grid.top() + (r as f32 + 0.5) * TRACK_H;
    let font = egui::FontId::proportional(14.0);
    ui.painter().text(
        pos2(left, y),
        egui::Align2::LEFT_CENTER,
        ROW_NAMES[r],
        font,
        INK,
    );
    let names = [["M1", "S1"], ["M2", "S2"], ["M3", "S3"], ["M4", "S4"]][r];
    let solo = s.solo >> r & 1 != 0;
    let rows = [
        ("M", s.muted[r], MUTED, Act::Mute(r)),
        ("S", solo, AMBER, Act::Solo(r)),
    ];
    for (i, (text, on, color, act)) in rows.into_iter().enumerate() {
        let c = pos2(left + HEAD_W - 36.0 + 20.0 * i as f32, y);
        let rect = Rect::from_center_size(c, HEAD_BUTTON);
        let b = ui.interact(rect, ui.scope_id().with(names[i]), Sense::click());
        e.hits.buttons.push((names[i], rect));
        let v = ui.style().interact(&b);
        let (fill, ink) = if on {
            (color, Color32::BLACK)
        } else {
            (v.weak_bg_fill, INK_DIM)
        };
        ui.painter().rect(
            rect,
            v.corner_radius,
            fill,
            v.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let font = egui::FontId::proportional(12.5);
        ui.painter()
            .text(c, egui::Align2::CENTER_CENTER, text, font, ink);
        if b.clicked() {
            acts.push(act);
        }
    }
}

/// The wheel and the trackpad over the ruler and the tracks move the view, either way of the
/// wheel along the song.
fn wheel(ui: &Ui, e: &mut SongEditor, over: Rect) {
    if !ui.rect_contains_pointer(over) {
        e.scroll = 0.0;
        return;
    }
    let d = ui.input(|i| i.smooth_scroll_delta());
    let d = if d.x.abs() > d.y.abs() { d.x } else { d.y };
    e.scroll -= d / BAR_W;
    let n = e.scroll.trunc();
    e.scroll -= n;
    e.scroll_user(n as i32);
}

/// The row under the tracks: an arrow, the first bar in view, an arrow.
fn scroll_row(ui: &mut Ui, e: &mut SongEditor, grid: Rect) {
    let top = grid.bottom() + 4.0;
    let size = vec2(24.0, SCROLL_H);
    let now = ui.input(|i| i.time);
    let mut down = false;
    let left = Rect::from_min_size(pos2(grid.left(), top), size);
    let right = Rect::from_min_size(pos2(grid.right() - size.x - CORNER, top), size);
    for (rect, dir, name) in [(left, -1i32, "left"), (right, 1, "right")] {
        let r = ui.interact(
            rect,
            ui.scope_id().with(("song_scroll", name)),
            Sense::click_and_drag(),
        );
        e.hits.buttons.push((name, rect));
        frame::paint_arrow(ui, &r, vec2(dir as f32, 0.0));
        if !r.is_pointer_button_down_on() {
            continue;
        }
        // held, it repeats as the panel's arrows do (a click alone ends after 0.8 s, so the arrow
        // senses a drag too)
        down = true;
        let (t0, taken) = e.held.unwrap_or((now, 0));
        let total = 1 + behavior::repeat_extra_steps(((now - t0) * 1000.0) as u32);
        e.scroll_user(dir * (total - taken) as i32);
        e.held = Some((t0, total));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
    if !down {
        e.held = None;
    }
    let rect = Rect::from_center_size(
        pos2(grid.center().x, top + SCROLL_H / 2.0),
        vec2(76.0, SCROLL_H),
    );
    let mut n = e.view + 1;
    let layout = egui::Layout::centered_and_justified(egui::Direction::LeftToRight);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(layout), |ui| {
        let dv = egui::DragValue::new(&mut n)
            .range(1..=BARS)
            .speed(0.25)
            .prefix("Bar ");
        let (r, changed) = frame::value_field(ui, "song_bar", dv);
        e.hits.buttons.push(("bar", r.rect));
        if changed {
            e.scroll_user(n as i32 - 1 - e.view as i32);
        }
        r.on_hover_text("The first bar in view")
    });
}

/// What the mouse would do, drawn over the song.
#[derive(Default)]
struct Preview {
    /// The tracks as the drag leaves them.
    cells: Option<Cells>,
    /// Bars to write or erase: the track, the first bar, the end, the pattern.
    write: Option<(usize, u16, u16, Option<u8>)>,
    selection: Option<Selection>,
    range: Option<(u16, u16)>,
}

/// The mouse on the ruler and the tracks.
fn mouse(
    ui: &Ui,
    e: &mut SongEditor,
    s: &Shown,
    (ruler, grid): (&Response, &Response),
    acts: &mut Vec<Act>,
) -> Preview {
    use egui::PointerButton::Primary;
    let (went_down, is_down, origin, latest, mods, now) = ui.input(|i| {
        (
            i.pointer.button_pressed(Primary),
            i.pointer.button_down(Primary),
            i.pointer.press_origin().or(i.pointer.latest_pos()),
            i.pointer.latest_pos(),
            i.modifiers,
            i.time,
        )
    });
    let mut a = Area {
        grid: grid.rect,
        view: e.view,
    };
    let on_grid = |r: &Response| r.contains_pointer() || r.is_pointer_button_down_on();
    if let Some(p) = origin.filter(|_| went_down) {
        if on_grid(grid) && grid.rect.contains(p) {
            // whatever it does, the view stays where the user works, as after a scroll
            e.paused = true;
        }
        let drag = if on_grid(ruler) && ruler.rect.contains(p) {
            Some(ruler_press(a, s, p))
        } else if on_grid(grid) && grid.rect.contains(p) && !s.locked && a.x(BARS as f32) > p.x {
            grid_press(e, s, (a.row(p.y), a.bar(p.x)), mods)
        } else {
            None
        };
        e.press = drag.map(|drag| Press {
            drag,
            from: p,
            moved: false,
            edge: now,
        });
    }
    let double = grid.double_clicked() || grid.triple_clicked();
    let mut out = Preview::default();
    if s.locked && e.press.is_some_and(|p| !is_ruler(p.drag)) {
        // Record went on in the middle of it
        e.press = None;
    }
    let (Some(mut press), Some(p)) = (e.press, latest) else {
        if grid.hovered() && !s.locked {
            hover(ui, e, s, a, mods, &mut out);
        }
        if let Some(p) = ruler.hover_pos() {
            ui.ctx().set_cursor_icon(match grip(a, s, p.x) {
                Some(_) => egui::CursorIcon::ResizeHorizontal,
                None => egui::CursorIcon::Text,
            });
        }
        return out;
    };
    match press.drag {
        Drag::Ruler(_) => ui.ctx().set_cursor_icon(egui::CursorIcon::Text),
        Drag::LoopStart(_) | Drag::LoopEnd(_) => {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        _ => {}
    }
    press.moved |= p.distance(press.from) >= DRAG_FROM;
    if press.moved {
        // also a drag of the loop on the ruler; a click there follows again
        e.paused = true;
    }
    // a drag past the edge moves the view
    if press.moved && press.drag != Drag::Done && is_down {
        let past = if p.x < a.grid.left() {
            p.x - a.grid.left()
        } else {
            (p.x - a.grid.right()).max(0.0)
        };
        if past != 0.0 {
            if now - press.edge >= EDGE_STEP {
                press.edge = now;
                // faster the farther it is
                let n = 1 + (past.abs() / 30.0) as i32;
                e.scroll_user(n * past.signum() as i32);
                a.view = e.view;
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(EDGE_STEP));
        }
    }
    let (row, bar) = (a.row(p.y), a.bar(p.x));
    match &mut press.drag {
        Drag::Ruler(from) => {
            let range = ((*from).min(bar), (*from).max(bar) + 1);
            if press.moved {
                out.range = Some(range);
            }
            if !is_down {
                acts.push(match press.moved {
                    true => Act::Loop(range.0, range.1),
                    false => Act::Locate(*from),
                });
            }
        }
        &mut (Drag::LoopStart(other) | Drag::LoopEnd(other)) => {
            let line = a.line(p.x);
            let range = if matches!(press.drag, Drag::LoopStart(_)) {
                (line.min(other - 1), other)
            } else {
                (other, line.max(other + 1))
            };
            if press.moved {
                out.range = Some(range);
            }
            if !is_down {
                acts.push(match press.moved {
                    true => Act::Loop(range.0, range.1),
                    false => Act::Locate(a.bar(press.from.x)),
                });
            }
        }
        &mut Drag::Select(r0, b0) => {
            if press.moved {
                e.selection = Some(Selection::of((r0, b0), (row, bar)));
            } else if !is_down {
                click(e, s, (r0, b0), double);
            }
        }
        &mut Drag::Move(r0, b0) => {
            if !press.moved {
                if !is_down {
                    click(e, s, (r0, b0), double);
                }
            } else if let Some(sel) = e.selection {
                let to = (sel.start as i32 + bar as i32 - b0 as i32).clamp(0, BARS as i32 - 1);
                let (to, copy) = (to as u16, mods.alt);
                if is_down {
                    out.cells = Some(moved(&s.cells, sel, to, copy).0);
                    out.selection = Some(Selection {
                        start: to,
                        end: (to + sel.end - sel.start).min(BARS),
                        ..sel
                    });
                    ui.ctx().set_cursor_icon(if copy {
                        egui::CursorIcon::Copy
                    } else {
                        egui::CursorIcon::Grabbing
                    });
                } else if to != sel.start {
                    acts.push(Act::Move { to, copy });
                }
            }
        }
        Drag::Stroke {
            row,
            start,
            end,
            cell,
            fill,
        } => {
            if press.moved && !*fill {
                *start = (*start).min(bar);
                *end = (*end).max(bar + 1);
            }
            let mut cells = s.cells.clone();
            cells[*row][*start as usize..*end as usize].fill(*cell);
            out.cells = Some(cells);
            out.write = Some((*row, *start, *end, *cell));
            if !is_down {
                acts.push(Act::Fill {
                    row: *row,
                    start: *start,
                    end: *end,
                    cell: *cell,
                });
            }
        }
        Drag::Done => {}
    }
    e.press = is_down.then_some(press);
    out
}

fn is_ruler(d: Drag) -> bool {
    matches!(d, Drag::Ruler(_) | Drag::LoopStart(_) | Drag::LoopEnd(_))
}

/// The loop's start (`false`) or end (`true`) that a press at `x` of the ruler takes: the nearer
/// one within [`LOOP_GRIP`].
fn grip(a: Area, s: &Shown, x: f32) -> Option<bool> {
    let d = |bar: u16| (a.x(bar as f32) - x).abs();
    let (start, end) = (d(s.range.0), d(s.range.1));
    (start.min(end) <= LOOP_GRIP).then_some(end < start)
}

fn ruler_press(a: Area, s: &Shown, p: Pos2) -> Drag {
    match grip(a, s, p.x) {
        Some(true) => Drag::LoopEnd(s.range.0),
        Some(false) => Drag::LoopStart(s.range.1),
        None => Drag::Ruler(a.bar(p.x)),
    }
}

/// A press on the tracks at track and bar `at`.
fn grid_press(
    e: &mut SongEditor,
    s: &Shown,
    at: (usize, u16),
    mods: egui::Modifiers,
) -> Option<Drag> {
    let (row, bar) = at;
    let under = s.cells[row][bar as usize];
    let stroke = |cell| Drag::Stroke {
        row,
        start: bar,
        end: if mods.shift { BARS } else { bar + 1 },
        cell,
        fill: mods.shift,
    };
    match e.mode {
        Mode::Select => Some(match e.selection {
            Some(sel) if sel.holds(row, bar) => Drag::Move(row, bar),
            _ => Drag::Select(row, bar),
        }),
        Mode::Paint if !mods.alt => Some(stroke(Some(e.pattern))),
        Mode::Paint | Mode::Pick => {
            e.pattern = under?;
            e.mode = Mode::Paint;
            Some(Drag::Done)
        }
        Mode::Erase => Some(stroke(None)),
    }
}

/// A click in the select mode: the bar with a pattern, with a double click its group; on a bar
/// without one nothing is selected.
fn click(e: &mut SongEditor, s: &Shown, (row, bar): (usize, u16), double: bool) {
    e.selection = s.cells[row][bar as usize].map(|_| {
        let (start, end) = if double {
            group(&s.cells[row], bar)
        } else {
            (bar, bar + 1)
        };
        Selection {
            top: row,
            bottom: row,
            start,
            end,
        }
    });
}

/// The mouse over the tracks with no button down: what a click would do.
fn hover(ui: &Ui, e: &SongEditor, s: &Shown, a: Area, mods: egui::Modifiers, out: &mut Preview) {
    let Some(p) = ui.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    if a.x(BARS as f32) <= p.x {
        return;
    }
    let (row, bar) = (a.row(p.y), a.bar(p.x));
    let end = if mods.shift { BARS } else { bar + 1 };
    let icon = match e.mode {
        Mode::Select if e.selection.is_some_and(|s| s.holds(row, bar)) => {
            if mods.alt {
                egui::CursorIcon::Copy
            } else {
                egui::CursorIcon::Grab
            }
        }
        Mode::Select => return,
        Mode::Paint if !mods.alt => {
            let mut cells = s.cells.clone();
            cells[row][bar as usize..end as usize].fill(Some(e.pattern));
            out.cells = Some(cells);
            out.write = Some((row, bar, end, Some(e.pattern)));
            return;
        }
        Mode::Erase => {
            out.write = Some((row, bar, end, None));
            return;
        }
        Mode::Paint | Mode::Pick if s.cells[row][bar as usize].is_some() => {
            egui::CursorIcon::Crosshair
        }
        _ => egui::CursorIcon::NotAllowed,
    };
    ui.ctx().set_cursor_icon(icon);
}

/// The tracks: the bars, the patterns' boxes, the loop, the preview, the selection and the
/// playhead. Only the bars in view are drawn.
fn paint_tracks(ui: &Ui, e: &mut SongEditor, s: &Shown, a: Area, preview: &Preview) {
    let p = ui
        .painter()
        .with_clip_rect(a.grid.intersect(ui.clip_rect()));
    let bars = a.bars();
    let cells = preview.cells.as_ref().unwrap_or(&s.cells);
    let line = |x: f32, color| {
        p.line_segment(
            [pos2(x, a.grid.top()), pos2(x, a.grid.bottom())],
            Stroke::new(1.0, color),
        );
    };
    p.rect_filled(a.grid, 0.0, BG);
    p.rect_filled(a.rect(0, ROWS - 1, bars.start, bars.end), 0.0, SLATE_DARK);
    for bar in bars.start..=bars.end {
        let strong = bar % NUMBER_STEP == 0;
        let color = SLATE_LINE.gamma_multiply(if strong { 0.8 } else { 0.3 });
        line(a.x(bar as f32), color);
    }
    let range = preview.range.unwrap_or(s.range);
    let shade = LOOP.gamma_multiply(if s.looping { 0.22 } else { 0.08 });
    let loop_rect = a.rect(0, ROWS - 1, range.0, range.1);
    p.rect_filled(loop_rect, 0.0, shade);
    let ppp = ui.ctx().pixels_per_point();
    let is_empty = |r: usize, pattern: u8| s.empty[r] >> pattern & 1 != 0;
    for (r, track) in cells.iter().enumerate() {
        let heard = !s.muted[r] && (s.solo == 0 || s.solo >> r & 1 != 0);
        let mut bar = bars.start;
        while bar < bars.end {
            let (first, end) = group(track, bar);
            if let Some(pattern) = track[bar as usize] {
                let empty = is_empty(r, pattern);
                let color = |c| frame::dimmed(c, !heard);
                Span::new(a, r, (first, end), 1.0, ppp).paint(
                    &p,
                    color(BOX),
                    color(BOX_LINE),
                    empty,
                );
                e.hits.boxes.push((r, first..end, empty));
                // (dimmed twice it would be too faint to read)
                let ink = if empty && heard { INK_DIM } else { color(INK) };
                for b in names(ui, first, end, bars.clone(), pattern) {
                    e.hits.names.push((r, b));
                    name(&p, a, r, b, pattern, ink);
                }
            }
            bar = end;
        }
    }
    for r in 1..ROWS {
        let y = a.grid.top() + r as f32 * TRACK_H;
        let ends = [pos2(a.grid.left(), y), pos2(a.grid.right(), y)];
        p.line_segment(ends, Stroke::new(1.0, SLATE_LINE.gamma_multiply(0.6)));
    }
    // over the patterns too, so the range shows on a track that is full
    p.rect_filled(loop_rect, 0.0, shade.gamma_multiply(0.5));
    for bar in [range.0, range.1] {
        line(
            a.x(bar as f32),
            LOOP.gamma_multiply(if s.looping { 0.9 } else { 0.35 }),
        );
    }
    if let Some((r, start, end, cell)) = preview.write {
        if let Some(pattern) = cell {
            let empty = is_empty(r, pattern);
            let fill = AMBER.gamma_multiply(0.35);
            Span::new(a, r, (start, end), 1.5, ppp).paint(&p, fill, AMBER, empty);
            // over the tint, also in the middle of a group of the same pattern
            let ink = if empty { INK_DIM } else { INK };
            for b in names(ui, start, end, bars.clone(), pattern) {
                name(&p, a, r, b, pattern, ink);
            }
        } else {
            p.rect(
                a.rect(r, r, start, end).shrink2(vec2(0.5, BOX_Y)),
                2.0,
                BG.gamma_multiply(0.7),
                Stroke::new(1.5, ERASE),
                egui::StrokeKind::Inside,
            );
        }
    }
    if let Some(sel) = preview.selection.or(e.selection) {
        p.rect(
            a.rect(sel.top, sel.bottom, sel.start, sel.end)
                .shrink2(vec2(0.0, 1.0)),
            2.0,
            Color32::from_white_alpha(28),
            Stroke::new(1.5, INK),
            egui::StrokeKind::Inside,
        );
    }
    line(a.x(s.at), AMBER);
}

/// The outline of a box: rounded corners, and a notch in the top and the bottom edge at each bar
/// line inside it. In pixels, on the pixel grid, so all notches are alike at any scale.
struct Span {
    /// Pixels per point, and the width of the line in pixels.
    ppp: f32,
    line: f32,
    top: f32,
    bottom: f32,
    /// Along the box: x, and how far the top and the bottom edge are inward there.
    edge: Vec<(f32, f32)>,
}

impl Span {
    /// Bars `start..end` of `row`, with a line of `line` points. A group of 999 bars is as wide
    /// as 20000 points, so only the bars in view and one on each side are in it.
    fn new(a: Area, row: usize, (start, end): (u16, u16), line: f32, ppp: f32) -> Self {
        let bars = a.bars();
        let (start, end) = (
            start.max(bars.start.saturating_sub(1)),
            end.min(bars.end + 1),
        );
        let px = |points: f32| (points * ppp).round();
        let line = px(line).max(1.0);
        // (rounded down, so the line and a name stay apart)
        let gap = (BOX_GAP * ppp).floor().max(1.0);
        let y = a.rect(row, row, start, end).y_range();
        // (the line's middle)
        let left = px(a.x(start as f32)) + gap + line / 2.0;
        let right = px(a.x(end as f32)) - line / 2.0;
        let r = px(BOX_R);
        let corner = [0.0f32, 22.5, 45.0, 67.5, 90.0]
            .map(|d| d.to_radians())
            .map(|t| (r * (1.0 - t.cos()), r * (1.0 - t.sin())));
        let mut edge = Vec::with_capacity(10 + 3 * (end - start) as usize);
        edge.extend(corner.iter().map(|&(x, inward)| (left + x, inward)));
        for bar in start + 1..end {
            let x = px(a.x(bar as f32)) + gap / 2.0;
            let (half, depth) = (px(NOTCH.x), px(NOTCH.y));
            edge.extend([(x - half, 0.0), (x, depth), (x + half, 0.0)]);
        }
        edge.extend(corner.iter().rev().map(|&(x, inward)| (right - x, inward)));
        Self {
            ppp,
            line,
            top: px(y.min + BOX_Y) + line / 2.0,
            bottom: px(y.max - BOX_Y) - line / 2.0,
            edge,
        }
    }

    /// Fills and outlines the box; an empty pattern's has a dashed outline and no fill.
    fn paint(&self, p: &egui::Painter, fill: Color32, line: Color32, empty: bool) {
        let at = |x: f32, y: f32| pos2(x / self.ppp, y / self.ppp);
        let stroke = Stroke::new(self.line / self.ppp, line);
        let top = |&(x, inward): &(f32, f32)| at(x, self.top + inward);
        let bottom = |&(x, inward): &(f32, f32)| at(x, self.bottom - inward);
        if !empty {
            // (the outline is not convex, which egui's own fill needs)
            let mut mesh = egui::Mesh::default();
            for (i, v) in self.edge.iter().enumerate() {
                mesh.colored_vertex(top(v), fill);
                mesh.colored_vertex(bottom(v), fill);
                if i > 0 {
                    let k = 2 * i as u32;
                    mesh.add_triangle(k - 2, k - 1, k);
                    mesh.add_triangle(k - 1, k, k + 1);
                }
            }
            p.add(mesh);
            let around = self.edge.iter().map(top);
            let around = around.chain(self.edge.iter().rev().map(bottom));
            p.add(egui::Shape::closed_line(around.collect(), stroke));
            return;
        }
        // the corners and the notches are whole, the straight parts between them have dashes: so
        // they stay where they are when the view moves
        let mut from = 0;
        for i in 1..=self.edge.len() {
            let straight = self.edge.get(i).map(|b| (self.edge[i - 1], *b));
            if straight.is_some_and(|(a, b)| a.1 != 0.0 || b.1 != 0.0) {
                continue;
            }
            let part = &self.edge[from..i];
            p.add(egui::Shape::line(part.iter().map(top).collect(), stroke));
            p.add(egui::Shape::line(part.iter().map(bottom).collect(), stroke));
            from = i;
            if let Some((a, b)) = straight {
                for (x0, x1) in self.dashes(a.0, b.0, 2) {
                    for y in [self.top, self.bottom] {
                        p.line_segment([at(x0, y), at(x1, y)], stroke);
                    }
                }
            }
        }
        let ends = [self.edge[0], self.edge[self.edge.len() - 1]];
        for (x, inward) in ends {
            for (y0, y1) in self.dashes(self.top + inward, self.bottom - inward, 3) {
                p.line_segment([at(x, y0), at(x, y1)], stroke);
            }
        }
    }

    /// `n` dashes between `a` and `b`, in whole pixels, with a gap before and after each.
    fn dashes(&self, a: f32, b: f32, n: usize) -> impl Iterator<Item = (f32, f32)> + use<> {
        let gap = (DASH_GAP * self.ppp).round().max(1.0);
        let (a, b) = ((a + gap).ceil(), (b - gap).floor());
        let step = (b - a + gap) / n as f32;
        (0..n).map(move |i| {
            let from = (a + i as f32 * step).round();
            (from, (a + (i + 1) as f32 * step).round() - gap)
        })
    }
}

fn name_font() -> egui::FontId {
    egui::FontId::proportional(12.5)
}

/// The space between a bar line and a name.
const NAME_X: f32 = 3.0;

/// The bars of the group `first..end` in `view` that get its name: the first, then those with a
/// number on the ruler, where the name does not touch the first one.
fn names(ui: &Ui, first: u16, end: u16, view: std::ops::Range<u16>, pattern: u8) -> Vec<u16> {
    let w = ui
        .painter()
        .layout_no_wrap(pattern_name(pattern), name_font(), INK)
        .size()
        .x;
    (view.start.max(first)..view.end.min(end))
        .filter(|&b| {
            let apart = (b - first) as f32 * BAR_W >= w + 2.0 * NAME_X;
            b == first || b % NUMBER_STEP == 0 && apart
        })
        .collect()
}

fn name(p: &egui::Painter, a: Area, row: usize, bar: u16, pattern: u8, ink: Color32) {
    let at = pos2(
        a.x(bar as f32) + NAME_X,
        a.grid.top() + (row as f32 + 0.5) * TRACK_H,
    );
    p.text(
        at,
        egui::Align2::LEFT_CENTER,
        pattern_name(pattern),
        name_font(),
        ink,
    );
}

/// The ruler: the bar lines, the numbers, the loop with its ends, and the playhead's marker.
fn paint_ruler(ui: &Ui, s: &Shown, a: Area, ruler: Rect, range: (u16, u16)) {
    let p = ui.painter().with_clip_rect(ruler.intersect(ui.clip_rect()));
    p.rect_filled(ruler, 0.0, BG);
    let level = if s.looping { 1.0 } else { 0.4 };
    let band = Rect::from_min_max(
        pos2(a.x(range.0 as f32), ruler.bottom() - 5.0),
        pos2(a.x(range.1 as f32), ruler.bottom()),
    );
    let all = Rect::from_x_y_ranges(band.x_range(), ruler.y_range());
    p.rect_filled(all, 0.0, LOOP.gamma_multiply(0.25 * level));
    p.rect_filled(band, 0.0, LOOP.gamma_multiply(level));
    for x in [band.left(), band.right()] {
        p.line_segment(
            [pos2(x, ruler.top()), pos2(x, ruler.bottom())],
            Stroke::new(2.0, LOOP.gamma_multiply(level)),
        );
    }
    let bars = a.bars();
    for bar in bars.start..=bars.end {
        let x = a.x(bar as f32);
        let numbered = bar % NUMBER_STEP == 0;
        let h = if numbered { 8.0 } else { 4.0 };
        p.line_segment(
            [pos2(x, ruler.bottom() - h), pos2(x, ruler.bottom())],
            Stroke::new(1.0, SLATE_LINE),
        );
    }
    // a number may start left of the view
    let first = bars.start / NUMBER_STEP * NUMBER_STEP;
    for bar in (first..bars.end).step_by(NUMBER_STEP as usize) {
        p.text(
            pos2(a.x(bar as f32) + NAME_X, ruler.top() + 1.0),
            egui::Align2::LEFT_TOP,
            bar + 1,
            egui::FontId::proportional(11.5),
            INK_DIM,
        );
    }
    let x = a.x(s.at);
    let y = ruler.bottom();
    let pts = vec![pos2(x - 5.0, y - 8.0), pos2(x + 5.0, y - 8.0), pos2(x, y)];
    p.add(egui::Shape::convex_polygon(pts, AMBER, Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At each scale and place all notches are alike, at the bar lines of the span only, clear
    /// of the names, and on the pixel grid.
    #[test]
    fn a_box_has_a_like_notch_at_each_bar_line_inside_it() {
        for ppp in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
            for left in [88.0, 90.4, 101.75] {
                let size = vec2(500.0, 4.0 * TRACK_H);
                let a = Area {
                    grid: Rect::from_min_size(pos2(left, 57.3), size),
                    view: 10,
                };
                let deep = |s: &Span| -> Vec<usize> {
                    (5..s.edge.len() - 5)
                        .filter(|&i| s.edge[i].1 > 0.0)
                        .collect()
                };
                let s = Span::new(a, 1, (12, 16), 1.0, ppp);
                let at = deep(&s);
                assert_eq!(at.len(), 3);
                for (i, bar) in at.into_iter().zip(13..) {
                    let [l, m, r] = [s.edge[i - 1], s.edge[i], s.edge[i + 1]];
                    let (half, depth) = ((3.0 * ppp).round(), (4.0 * ppp).round());
                    assert_eq!((m.0 - l.0, r.0 - m.0, m.1), (half, half, depth));
                    assert_eq!((l.1, r.1), (0.0, 0.0));
                    assert!((m.0 - a.x(bar as f32) * ppp).abs() <= 0.5 + ppp);
                }
                // the line covers whole pixels
                assert_eq!((s.top - s.line / 2.0).fract(), 0.0);
                assert_eq!((s.edge[0].0 - s.line / 2.0).fract(), 0.0);
                // the names' line, 12.5 points around the middle of the track, is free
                let middle = (a.grid.top() + 1.5 * TRACK_H) * ppp;
                assert!(s.top + 4.0 * ppp + 1.0 < middle - 5.5 * ppp);
                assert!(s.bottom - 4.0 * ppp - 1.0 > middle + 5.5 * ppp);
                // cut by both edges of the view: a notch at each bar line in view, the ends out
                // of it
                let s = Span::new(a, 0, (0, BARS), 1.0, ppp);
                // (25 bars, or 26 where the width rounds up)
                assert!((26..=27).contains(&deep(&s).len()));
                assert!(s.edge[0].0 + 5.0 < a.grid.left() * ppp);
                assert!(s.edge[s.edge.len() - 1].0 - 5.0 > a.grid.right() * ppp);
                let notch = s.edge[deep(&s)[0]].0 - (left * ppp).round();
                assert!((0.5..=1.5).contains(&notch), "{notch}");
            }
        }
    }
}
