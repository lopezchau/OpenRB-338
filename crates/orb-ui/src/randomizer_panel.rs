//! The randomizer panel's window side, shared by the 303 editors (`crate::pattern_editor`,
//! task-379) and the 808 and 909 editors (`crate::drum_editor`, task-383): a window's state
//! ([`Rand`]) with the engine's copy of its overlay, the dice button, the row labels that toggle
//! rows, the highlight's painting and the panel's common parts. What the overlay is made of is
//! in `crate::randomizer` and `crate::drum_randomizer`; docs/ui_spec.md section 23.1.

use egui::{Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::editor_frame::{self as frame, CELL_H};
use crate::link::Link;
use crate::palette::{AMBER, INK, INK_DIM, SLATE_LINE};
use crate::randomizer::{Mode, fresh_seed};

type Buttons = Vec<(&'static str, Rect)>;

/// The randomizer of a window (task-379).
#[derive(Clone, Debug)]
pub struct Rand {
    /// The dice is latched: the panel is open.
    pub open: bool,
    /// The seed of the roll the overlay is made from.
    pub(crate) seed: u64,
    /// The pattern Apply wrote the overlay into: the overlay rests on it (the engine plays the
    /// applied pattern) until the settings, the roll or the pattern change.
    applied: Option<u8>,
    /// What the engine holds instead of the base, if anything.
    sent: Option<Sent>,
    /// The song (`App::doc_serial`) seen last: a new song closes the panel.
    serial: u64,
    /// A drag over the row labels: the block it began on, the value its first row took, the
    /// last row set.
    drag: Option<RowsDrag>,
    /// Whether the mouse was down on each block of row labels at the last frame.
    down: [bool; 2],
    /// The settings changed since the settings file was written (it is written once no mouse
    /// button is down, not at every step of a slider's drag).
    unsaved: bool,
}

impl Default for Rand {
    fn default() -> Self {
        Self {
            open: false,
            seed: fresh_seed(),
            applied: None,
            sent: None,
            serial: 0,
            drag: None,
            down: [false; 2],
            unsaved: false,
        }
    }
}

/// An overlay sent to the engine: its pattern, the link's pattern revision then
/// ([`Link::pattern_rev`]: a new one means the engine may hold another copy now) and the bytes.
#[derive(Clone, Debug)]
struct Sent {
    pattern: u8,
    rev: u64,
    bytes: Vec<u8>,
}

/// A drag over the row labels of block `block`.
#[derive(Clone, Copy, Debug)]
struct RowsDrag {
    block: usize,
    on: bool,
    last: usize,
}

impl Rand {
    /// A new roll from `seed`.
    pub(crate) fn roll(&mut self, seed: u64) {
        self.seed = seed;
        self.applied = None;
    }

    /// The dice button on the song `serial`. An Apply keeps resting through a close and a
    /// reopening (section 23.1).
    pub(crate) fn toggle(&mut self, serial: u64) {
        self.song_seen(serial);
        self.open = !self.open;
        self.drag = None;
    }

    /// The window closed: the overlay goes with it, so a reopened editor shows what plays.
    pub(crate) fn close(&mut self) {
        self.open = false;
        self.drag = None;
    }

    /// The panel's settings changed.
    pub(crate) fn changed(&mut self) {
        self.unsaved = true;
        self.applied = None;
    }

    /// Apply wrote the overlay into `pattern`.
    pub(crate) fn apply(&mut self, pattern: u8) {
        self.applied = Some(pattern);
    }

    /// Whether the overlay plays on `pattern`: the panel is open and no Apply rests there.
    pub(crate) fn plays(&self, pattern: u8) -> bool {
        self.open && self.applied != Some(pattern)
    }

    /// An Apply rests only on its pattern: a change of the window's pattern ends it (section
    /// 23.1), so the overlay plays on the new pattern and again on the applied one after a
    /// switch back.
    pub(crate) fn pattern_seen(&mut self, pattern: u8) {
        if self.applied.is_some_and(|p| p != pattern) {
            self.applied = None;
        }
    }

    /// The song open is `serial`: a new one closes the panel and ends an Apply's rest, also
    /// when the panel is closed already.
    pub(crate) fn song_seen(&mut self, serial: u64) {
        if self.serial != serial {
            self.serial = serial;
            self.applied = None;
            self.close();
        }
    }

    /// Whether the settings are to be written now: they changed and no mouse button is down.
    pub(crate) fn take_unsaved(&mut self, ctx: &egui::Context) -> bool {
        let save = self.unsaved && !ctx.input(|i| i.pointer.any_down());
        if save {
            self.unsaved = false;
        }
        save
    }

    /// Keeps the engine's copy of the overlay of row `row` right (task-379), every frame:
    /// `want`, the pattern and the overlay that plays on it, goes to the engine when it changed
    /// or the engine may hold another copy of the pattern (an edit of the base, a song loaded);
    /// the base goes back where an overlay was sent and no longer plays (the panel or the window
    /// closed, the window switched patterns, Apply). Neither touches the song: the mirror keeps
    /// the base. What the engine does not take now is sent at a later frame.
    pub(crate) fn sync(
        &mut self,
        link: Option<&mut Link>,
        row: usize,
        want: Option<(u8, Vec<u8>)>,
    ) {
        let Some(link) = link else {
            self.sent = None;
            return;
        };
        let rev = link.pattern_rev();
        if let Some(s) = &self.sent
            && want.as_ref().is_none_or(|(p, _)| *p != s.pattern)
        {
            let base = link.pattern(row, s.pattern).to_vec();
            if !link.send_unsaved_pattern(row, s.pattern, &base) {
                return;
            }
            self.sent = None;
        }
        let Some((p, o)) = want else {
            return;
        };
        let current = self
            .sent
            .as_ref()
            .is_some_and(|s| s.pattern == p && s.rev == rev && s.bytes == o);
        // with nothing sent the engine holds the base
        if current || (self.sent.is_none() && o == link.pattern(row, p)) {
            return;
        }
        if link.send_unsaved_pattern(row, p, &o) {
            self.sent = Some(Sent {
                pattern: p,
                rev,
                bytes: o,
            });
        }
    }

    /// The mouse on block `block` (0 or 1) of `rows` row labels at `rect`, which toggle the
    /// randomizer's rows as the step grid's cells toggle: a press toggles the row under it, a
    /// drag gives every row it crosses the value the first row took, and stays on the block it
    /// began on. The rows to set in this frame, each with its value; `lit(row)` is a row's
    /// highlight.
    pub(crate) fn rows_press(
        &mut self,
        ui: &Ui,
        id: egui::Id,
        rect: Rect,
        rows: usize,
        block: usize,
        lit: impl Fn(usize) -> bool,
    ) -> Vec<(usize, bool)> {
        let r = ui.interact(rect, id, Sense::click_and_drag());
        let row_at = |p: egui::Pos2| {
            let row = ((p.y - rect.top()) / CELL_H).floor();
            (row >= 0.0).then_some((row as usize).min(rows - 1))
        };
        if let Some(row) = r.hover_pos().and_then(row_at) {
            ui.painter()
                .rect_filled(row_rect(rect, row), 0.0, Color32::from_white_alpha(18));
        }
        let down = r.is_pointer_button_down_on();
        let first = !std::mem::replace(&mut self.down[block], down);
        if !down {
            if !first && self.drag.is_some_and(|d| d.block == block) {
                self.drag = None;
            }
            return Vec::new();
        }
        let p = ui.input(|i| {
            if first {
                i.pointer.press_origin().or(i.pointer.latest_pos())
            } else {
                i.pointer.latest_pos()
            }
        });
        let Some(row) = p.and_then(row_at) else {
            return Vec::new();
        };
        if first {
            let on = !lit(row);
            self.drag = Some(RowsDrag {
                block,
                on,
                last: row,
            });
            return vec![(row, on)];
        }
        let Some(d) = self.drag.as_mut().filter(|d| d.block == block) else {
            return Vec::new();
        };
        let (a, b) = (d.last.min(row), d.last.max(row));
        d.last = row;
        let on = d.on;
        (a..=b).filter(|&r| lit(r) != on).map(|r| (r, on)).collect()
    }
}

/// Row `row` of a block of rows at `rect`.
pub(crate) fn row_rect(rect: Rect, row: usize) -> Rect {
    Rect::from_min_size(
        pos2(rect.left(), rect.top() + row as f32 * CELL_H),
        vec2(rect.width(), CELL_H),
    )
}

/// The name of an Apply's Undo.
pub(crate) fn undo_name(m: Mode) -> &'static str {
    match m {
        Mode::Random => "Randomize Pattern",
        Mode::Alter => "Alter Pattern",
    }
}

/// The tint of a row the randomizer changes, over the grid's row.
const HIGHLIGHT: Color32 = Color32::from_rgba_premultiplied(0x26, 0x1a, 0x00, 0x26);

/// A highlighted row (task-379): its label (`key`, a piano key or a row's label) gets an amber
/// bar at its left edge, its grid row an amber tint.
pub(crate) fn paint_highlight(painter: &egui::Painter, key: Rect, row: Rect) {
    painter.rect_filled(row, 0.0, HIGHLIGHT);
    let bar = Rect::from_min_size(key.min + vec2(1.0, 2.0), vec2(4.0, key.height() - 4.0));
    painter.rect_filled(bar, CornerRadius::same(1), AMBER);
}

/// The base's note, flag or hit under an overlay that moved or removed it: an outline.
pub(crate) fn paint_base(painter: &egui::Painter, c: Rect) {
    painter.rect_stroke(
        c,
        CornerRadius::same(2),
        Stroke::new(1.0, INK_DIM.gamma_multiply(0.7)),
        egui::StrokeKind::Inside,
    );
}

/// The dice button (task-379), the last of the top row, latched while the randomizer's panel is
/// open: a die's face with five pips, painted in code as the editors' arrows are. Its right edge
/// is the editor's: the row's end when the row is the widest part, else `least_w`, the least
/// width of the grid with what is beside it. Whether clicked.
pub(crate) fn dice_button(ui: &mut Ui, least_w: f32, latched: bool, buttons: &mut Buttons) -> bool {
    let h = ui.spacing().interact_size.y;
    let size = vec2(h + 6.0, h);
    let gap = ui.min_rect().left() + least_w - size.x - ui.cursor().left();
    ui.add_space(gap.max(0.0));
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    buttons.push(("dice", rect));
    let v = ui.style().interact_selectable(&r, latched);
    let fill = if latched {
        ui.visuals().selection.bg_fill
    } else {
        v.weak_bg_fill
    };
    ui.painter().rect(
        rect,
        v.corner_radius,
        fill,
        v.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let face = Rect::from_center_size(rect.center(), vec2(h - 5.0, h - 5.0));
    let ink = if latched || r.hovered() { INK } else { INK_DIM };
    ui.painter().rect_stroke(
        face,
        CornerRadius::same(3),
        Stroke::new(1.2, ink),
        egui::StrokeKind::Inside,
    );
    let q = face.width() * 0.27;
    let c = face.center();
    for d in [
        vec2(0.0, 0.0),
        vec2(-q, -q),
        vec2(q, -q),
        vec2(-q, q),
        vec2(q, q),
    ] {
        ui.painter().circle_filled(c + d, 1.4, ink);
    }
    r.on_hover_text("Randomizer").clicked()
}

/// The width of the randomizer's panel.
const RAND_W: f32 = 96.0;

/// The window's content: the editor (`left`) and, with `set` (the panel open), the panel
/// (`right`) at its right, a line between them.
pub(crate) fn beside<E, S>(
    ui: &mut Ui,
    mut e: E,
    set: Option<S>,
    left: impl FnOnce(&mut Ui, &mut E),
    right: impl FnOnce(&mut Ui, &mut E, S),
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let left = ui.vertical(|ui| left(ui, &mut e)).response.rect;
        if let Some(set) = set {
            // a line as high as the higher of the two, drawn once both are laid out (egui's
            // separator would take the whole height the screen leaves, and the window with it)
            let (line, _) = ui.allocate_exact_size(vec2(5.0, left.height()), Sense::hover());
            let right = ui.vertical(|ui| right(ui, &mut e, set)).response.rect;
            let x = line.center().x;
            ui.painter().line_segment(
                [
                    pos2(x, left.top()),
                    pos2(x, left.bottom().max(right.bottom())),
                ],
                Stroke::new(1.0, SLATE_LINE),
            );
        }
    });
}

/// The panel's width and spacing, and its header: the title's font, larger and brighter than
/// the section labels, over a line.
pub(crate) fn header(ui: &mut Ui, b: &mut Buttons) {
    ui.set_width(RAND_W);
    frame::compact(ui);
    let (head, _) = ui.allocate_exact_size(vec2(RAND_W, 22.0), Sense::hover());
    ui.painter().text(
        head.left_center(),
        egui::Align2::LEFT_CENTER,
        "Randomizer",
        egui::TextStyle::Heading.resolve(ui.style()),
        INK,
    );
    b.push(("randomizer_header", head));
    let (line, _) = ui.allocate_exact_size(vec2(RAND_W, 5.0), Sense::hover());
    ui.painter().line_segment(
        [line.left_center(), line.right_center()],
        Stroke::new(1.0, SLATE_LINE),
    );
}

/// The dropdown of row sets `names`, showing entry `chosen` (nothing for a manual highlight),
/// known to the tests as `hit`; the entry clicked.
pub(crate) fn rows_combo(
    ui: &mut Ui,
    id: egui::Id,
    hit: &'static str,
    names: &[&'static str],
    chosen: Option<usize>,
    b: &mut Buttons,
) -> Option<usize> {
    let mut out = None;
    let r = egui::ComboBox::from_id_salt(id)
        .width(RAND_W)
        .height(400.0)
        .selected_text(chosen.map_or("", |i| names[i]))
        .show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                let r = ui.selectable_label(chosen == Some(i), *n);
                b.push((n, r.rect));
                if r.clicked() {
                    out = Some(i);
                }
            }
        });
    b.push((hit, r.response.rect));
    out
}

/// Random and Alter, one selected.
pub(crate) fn mode_buttons(ui: &mut Ui, mode: &mut Mode, b: &mut Buttons) {
    ui.horizontal(|ui| {
        ui.spacing_mut().button_padding.x = 2.0;
        for (m, name, label) in [
            (Mode::Random, "random", "Random"),
            (Mode::Alter, "alter", "Alter"),
        ] {
            let r = ui.add(egui::Button::selectable(*mode == m, label));
            b.push((name, r.rect));
            if r.clicked() {
                *mode = m;
            }
        }
    });
}

/// An amount's name over its slider (the panel stays narrow enough for the window to fit the
/// panel's native width, 624 points), known to the tests as `hit`.
pub(crate) fn amount(
    ui: &mut Ui,
    label: &str,
    hit: &'static str,
    v: &mut u8,
    enabled: bool,
    b: &mut Buttons,
) {
    let text = egui::RichText::new(label).size(12.0).color(INK_DIM);
    ui.add_enabled(enabled, egui::Label::new(text));
    ui.spacing_mut().slider_width = RAND_W - 48.0;
    let r = ui.add_enabled(enabled, egui::Slider::new(v, 0..=100).suffix("%"));
    b.push((hit, r.rect));
}

/// Reroll and Apply: whether each was clicked.
pub(crate) fn roll_buttons(ui: &mut Ui, b: &mut Buttons) -> (bool, bool) {
    let size = vec2(RAND_W, ui.spacing().interact_size.y + 2.0);
    let mut one = |label, hit| {
        let r = ui.add_sized(size, egui::Button::new(label));
        b.push((hit, r.rect));
        r.clicked()
    };
    (one("Reroll", "reroll"), one("Apply", "apply"))
}
