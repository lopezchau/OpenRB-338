//! The FM-1 panel for the OpenRB-338 engine, free of any hardware access: buttons, keys and knobs
//! go in; engine commands (`Cmd`) and what to draw (`View`) come out.
#![cfg_attr(not(test), no_std)]
use orb_engine::{frame::Engine, song::Device};

pub const DEVICES: [Device; 8] = [Device::Tb303_1, Device::Tb303_2, Device::Tr808, Device::Tr909,
    Device::Pcf, Device::Delay, Device::Distortion, Device::Compressor];
const PCF: u8 = 4; const DELAY: u8 = 5; const DIST: u8 = 6; const COMP: u8 = 7;

/// A command for the engine; the audio task applies them between blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Param(u8, u8, u8), Global(u8, u8), Channel(u8, u8, u8), Field(u8, u8, u8, u8), Step(u8, u8, u8, u8, u8),
    Tempo(u32), Shuffle(u8), Vintage(u8), Play, Stop, Note(u8, u8, u8),
}
impl Cmd {
    /// A 16-bit digest of the command, for the tests.
    pub fn fingerprint(self) -> u16 {
        let (k, v) = match self { Cmd::Param(a, b, c) => (1, [a, b, c, 0, 0]), Cmd::Global(a, b) => (2, [a, b, 0, 0, 0]), Cmd::Channel(a, b, c) => (3, [a, b, c, 0, 0]),
            Cmd::Field(a, b, c, d) => (4, [a, b, c, d, 0]), Cmd::Step(a, b, c, d, e) => (5, [a, b, c, d, e]), Cmd::Tempo(t) => (6, [(t / 1000) as u8, 0, 0, 0, 0]),
            Cmd::Shuffle(a) => (7, [a, 0, 0, 0, 0]), Cmd::Vintage(a) => (8, [a, 0, 0, 0, 0]), Cmd::Play => (9, [0; 5]), Cmd::Stop => (10, [0; 5]), Cmd::Note(a, b, c) => (11, [a, b, c, 0, 0]) };
        v.iter().fold(k, |h: u16, x| h.wrapping_mul(31).wrapping_add(*x as u16 + 1))
    }
}
pub fn apply(e: &mut Engine, c: Cmd) {
    let d = |i: u8| DEVICES[i as usize & 7];
    match c {
        Cmd::Param(i, c, v) => e.device_param(d(i), c, v),
        Cmd::Global(k, v) => e.mixer_global(k, v),
        Cmd::Channel(c, k, v) => e.mixer_channel(c, k, v),
        Cmd::Field(i, p, f, v) => e.pattern_field(d(i), p, f, if f == 1 { v.clamp(1, 16) } else { v }),
        Cmd::Step(i, p, s, f, v) => e.step_field(d(i), p & 31, s & 15, f, v),
        Cmd::Tempo(t) => e.set_tempo(t),
        Cmd::Shuffle(v) => e.set_shuffle(v),
        Cmd::Vintage(v) => e.set_vintage(v),
        Cmd::Play => e.play(),
        Cmd::Stop => { e.stop(); e.locate(0); }
        Cmd::Note(i, n, v) => e.live_note(d(i), n, v),
    }
}

/// What the panel sends. Buttons: OCT- OCT+ FX SEL ENV LFO EDIT GLO HOME SAVE ARP SEQ PLAY REC.
/// Knobs: SELECT PRESETS ALGORITHM KNOB1..4.
#[derive(Clone, Copy, Debug)]
pub enum Ev { Button(u8, bool), Key(u8, bool), Turn(u8, i8) }

#[derive(Clone, Copy, PartialEq)]
enum T { Dev(u8, u8), Global(u8), Channel(u8), Field(u8), Shuffle, Vintage }
#[derive(Clone, Copy, PartialEq)]
pub enum F { Num, OnOff, Pan, Channel, Comp, Wave, Filter }
#[derive(Clone, Copy)]
struct P { n: &'static str, t: T, max: u8, f: F }
const fn p(n: &'static str, t: T) -> P { P { n, t, max: 127, f: F::Num } }
const fn q(n: &'static str, t: T, max: u8, f: F) -> P { P { n, t, max, f } }

static CHANNEL: [P; 4] = [p("LEV", T::Channel(1)), q("PAN", T::Channel(2), 127, F::Pan), p("DLY", T::Channel(3)), q("DIST", T::Channel(4), 1, F::OnOff)];
macro_rules! page303 { ($d:expr) => { [
    [p("CUT", T::Dev($d, 3)), p("RES", T::Dev($d, 4)), p("ENV", T::Dev($d, 5)), p("DEC", T::Dev($d, 6))],
    [p("ACC", T::Dev($d, 7)), p("TUNE", T::Dev($d, 2)), q("WAVE", T::Dev($d, 8), 1, F::Wave), p("LEV", T::Channel(1))]] } }
static P303: [[[P; 4]; 2]; 2] = [page303!(0), page303!(1)];
const fn d8(n: &'static str, c: u8) -> P { p(n, T::Dev(2, c)) }
const fn d9(n: &'static str, c: u8) -> P { p(n, T::Dev(3, c)) }
static P808: [&[P]; 12] = [
    &[d8("ACC", 2)], &[d8("LEV", 3), d8("TONE", 4), d8("DEC", 5)], &[d8("LEV", 6), d8("TONE", 7), d8("SNAP", 8)],
    &[d8("LEV", 9), d8("TUNE", 10), q("CONG", T::Dev(2, 11), 1, F::OnOff)],
    &[d8("LEV", 12), d8("TUNE", 13), q("CONG", T::Dev(2, 14), 1, F::OnOff)],
    &[d8("LEV", 15), d8("TUNE", 16), q("CONG", T::Dev(2, 17), 1, F::OnOff)],
    &[d8("LEV", 18), q("CLAV", T::Dev(2, 19), 1, F::OnOff)], &[d8("LEV", 20), q("MARA", T::Dev(2, 21), 1, F::OnOff)],
    &[d8("LEV", 22)], &[d8("LEV", 23), d8("TONE", 24), d8("DEC", 25)], &[d8("LEV", 26), d8("DEC", 27)], &[d8("LEV", 28)]];
static P909: [&[P]; 12] = [
    &[d9("ACC", 2), d9("FLAM", 29)], &[d9("LEV", 3), d9("TUNE", 4), d9("ATT", 5), d9("DEC", 6)],
    &[d9("LEV", 7), d9("TUNE", 8), d9("TONE", 9), d9("SNAP", 10)],
    &[d9("LEV", 11), d9("TUNE", 12), d9("DEC", 13)], &[d9("LEV", 14), d9("TUNE", 15), d9("DEC", 16)],
    &[d9("LEV", 17), d9("TUNE", 18), d9("DEC", 19)], &[d9("LEV", 21)], &[d9("LEV", 22)],
    &[d9("LEV", 20), d9("DEC", 23)], &[d9("LEV", 20), d9("DEC", 24)], &[d9("LEV", 25), d9("TUNE", 26)], &[d9("LEV", 27), d9("TUNE", 28)]];
static EFFECTS: [(&str, &[P]); 5] = [
    ("PCF FILTER", &[q("TO", T::Global(2), 4, F::Channel), p("FREQ", T::Dev(PCF, 1)), p("RES", T::Dev(PCF, 2)), p("AMT", T::Dev(PCF, 3))]),
    ("PCF PATTERN", &[q("WAVE", T::Dev(PCF, 4), 54, F::Num), p("DEC", T::Dev(PCF, 5)), q("MODE", T::Dev(PCF, 6), 1, F::Filter)]),
    ("DELAY", &[q("STEP", T::Dev(DELAY, 1), 32, F::Num), p("FDBK", T::Dev(DELAY, 3)), q("PAN", T::Dev(DELAY, 4), 127, F::Pan), q("16TH", T::Dev(DELAY, 2), 1, F::OnOff)]),
    ("DISTORTION", &[p("AMT", T::Dev(DIST, 1)), p("SHAP", T::Dev(DIST, 2))]),
    ("COMPRESSOR", &[q("TO", T::Global(1), 5, F::Comp), p("AMT", T::Dev(COMP, 1)), p("THR", T::Dev(COMP, 2))])];
static GENERAL: [P; 4] = [q("LEN", T::Field(1), 16, F::Num), q("SWNG", T::Field(0), 1, F::OnOff), p("SHUF", T::Shuffle), q("VINT", T::Vintage, 1, F::OnOff)];
pub static NAMES808: [&str; 12] = ["AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CB", "CY", "OH", "CH"];
pub static NAMES909: [&str; 12] = ["AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CH", "OH", "CC", "RC"];
/// The white and black keys of the keyboard, left to right (0 = F3).
pub const WHITE_KEYS: [u8; 16] = [0, 2, 4, 6, 7, 9, 11, 12, 14, 16, 18, 19, 21, 23, 24, 26];
pub const BLACK_KEYS: [u8; 11] = [1, 3, 5, 8, 10, 13, 15, 17, 20, 22, 25];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page { Device(u8), Effect(u8), General }

type S3 = [u8; 6];
pub struct Ui {
    pub dev: u8, pub page: Page, pub note_mode: bool, pub playing: bool, pub cursor: u8, pub inst: [u8; 2], pub pattern: [u8; 4],
    p303: [[[S3; 16]; 32]; 2], pdr: [[[[u8; 12]; 16]; 32]; 2],
    headers: [[[u8; 2]; 32]; 4],
    params: [[u8; 30]; 8], globals: [u8; 3], channels: [[u8; 5]; 4], shuffle: u8, vintage: u8,
    pub tempo: u16,
    rec_combo: bool, rec_down: bool, live_note: Option<(u8, u8)>, last_turn: (u8, u32),
}

/// A one-bar demo, so that PLAY alone makes sound (written for this firmware).
/// (note 0..12, octave -1..1, accent, slide), or a rest.
type N = Option<(u8, i8, bool, bool)>;
const fn n(a: u8, o: i8, ac: bool, sl: bool) -> N { Some((a, o, ac, sl)) }
static BASS: [N; 16] = [n(9, -1, true, false), None, n(9, -1, false, false), n(9, 0, false, true), n(0, 0, false, false), None, n(9, -1, true, false), n(4, 0, false, false),
    n(9, -1, false, true), n(7, 0, true, false), None, n(9, -1, false, false), n(2, 0, false, true), n(0, 0, false, false), n(7, -1, true, false), None];
static LEAD: [N; 16] = [None, None, n(4, 1, false, false), None, None, n(0, 1, true, false), None, None,
    None, None, n(4, 1, false, true), n(2, 1, false, false), None, n(9, 0, true, false), None, None];

impl Ui {
    /// Writes the initial state into `self`, which arrives zeroed: it is too large for the stack.
    pub fn init(&mut self) {
        self.dev = 0; self.live_note = None; self.rec_down = false; self.rec_combo = false; self.last_turn = (255, 0);
        self.page = Page::Device(0); self.note_mode = false; self.playing = false; self.cursor = 0;
        self.inst = [1, 1]; self.pattern = [0; 4]; self.tempo = 130;
        for d in &mut self.headers { for c in d { *c = [0, 16]; } }
        for d in &mut self.p303 { for p in d { for s in p { *s = [0, 0, 0, 0, 0, 1]; } } }
        let copy = |a: &mut [u8; 30], b: &[u8]| { let n = b.len().min(30); a[..n].copy_from_slice(&b[..n]); };
        use orb_engine::*;
        copy(&mut self.params[0], &tb303::DEFAULT_PARAMS); copy(&mut self.params[1], &tb303::DEFAULT_PARAMS);
        copy(&mut self.params[2], &tr808::DEFAULT_PARAMS); copy(&mut self.params[3], &tr909::DEFAULT_PARAMS);
        copy(&mut self.params[4], &pcf::DEFAULTS); copy(&mut self.params[5], &delay::DEFAULTS);
        copy(&mut self.params[6], &dist::DEFAULTS); copy(&mut self.params[7], &comp::DEFAULTS);
        self.params[0][3..8].copy_from_slice(&[48, 96, 60, 70, 90]);
        self.params[1][3..9].copy_from_slice(&[64, 80, 48, 50, 80, 1]);
        self.globals = [100, 0, 0]; self.channels = [[1, 100, 64, 0, 0]; 4];
        self.channels[1] = [1, 72, 80, 50, 0]; self.shuffle = 0; self.vintage = 0;
        for (k, m) in [&BASS, &LEAD].into_iter().enumerate() {
            for (s, x) in m.iter().enumerate() {
                if let Some((no, o, a, sl)) = *x { self.p303[k][0][s] = [no, sl as u8, a as u8, (o > 0) as u8, (o < 0) as u8, 0]; }
            }
        }
        for s in 0..16 {
            if s % 4 == 0 { self.pdr[1][0][s][1] = 2; }
            if s % 8 == 4 { self.pdr[1][0][s][7] = 2; }
            if s % 4 == 2 { self.pdr[1][0][s][9] = 2; } else { self.pdr[1][0][s][8] = 1; }
            if [3, 6, 11, 14].contains(&s) { self.pdr[0][0][s][6] = 1; }
        }
        self.pdr[0][0][15][8] = 1;
    }
    /// The whole state as commands, so that the engine starts out matching the screen.
    pub fn dump(&self, mut o: impl FnMut(Cmd)) {
        for (d, lp) in self.params.iter().enumerate() {
            let n = [9, 9, 29, 30, 7, 5, 3, 3][d];
            for (c, v) in lp[..n].iter().enumerate() { o(Cmd::Param(d as u8, c as u8, *v)); }
        }
        for k in 0..3 { o(Cmd::Global(k, self.globals[k as usize])); }
        for c in 0..4 { for k in 0..5 { o(Cmd::Channel(c, k, self.channels[c as usize][k as usize])); } }
        for p in 0..32u8 { let i = p as usize;
            for d in 0..4u8 { for f in 0..2 { o(Cmd::Field(d, p, f, self.headers[d as usize][i][f as usize])); } }
            for s in 0..16u8 { let j = s as usize;
                for d in 0..2u8 { for f in 0..6 { o(Cmd::Step(d, p, s, f, self.p303[d as usize][i][j][f as usize])); } }
                for d in 0..2u8 { for f in 0..12 { o(Cmd::Step(d + 2, p, s, f, self.pdr[d as usize][i][j][f as usize])); } }
            }
        }
        o(Cmd::Tempo(self.tempo as u32 * 1000)); o(Cmd::Shuffle(self.shuffle)); o(Cmd::Vintage(self.vintage));
    }

    fn pat(&self) -> usize { self.pattern[self.dev as usize] as usize }
    fn current_page(&self) -> &'static [P] {
        match self.page {
            Page::Effect(i) => EFFECTS[i as usize].1,
            Page::General => &GENERAL,
            Page::Device(i) => match (self.dev, i) {
                (0 | 1, 0 | 1) => &P303[self.dev as usize][i as usize],
                (2, 0) => P808[self.inst[0] as usize], (3, 0) => P909[self.inst[1] as usize], _ => &CHANNEL,
            },
        }
    }
    fn cell_mut(&mut self, t: T) -> &mut u8 {
        let (d, p) = (self.dev as usize, self.pat());
        match t {
            T::Dev(d, c) => &mut self.params[d as usize][c as usize], T::Global(k) => &mut self.globals[k as usize],
            T::Channel(k) => &mut self.channels[d][k as usize], T::Field(f) => &mut self.headers[d][p][f as usize],
            T::Shuffle => &mut self.shuffle, T::Vintage => &mut self.vintage,
        }
    }
    fn value(&self, t: T) -> u8 {
        let (d, p) = (self.dev as usize, self.pat());
        match t {
            T::Dev(d, c) => self.params[d as usize][c as usize], T::Global(k) => self.globals[k as usize],
            T::Channel(k) => self.channels[d][k as usize], T::Field(f) => self.headers[d][p][f as usize],
            T::Shuffle => self.shuffle, T::Vintage => self.vintage,
        }
    }
    fn set_step303(&mut self, s: u8, v: S3, o: &mut impl FnMut(Cmd)) {
        let (d, p) = (self.dev, self.pat());
        self.p303[d as usize][p][s as usize] = v;
        for f in 0..6 { o(Cmd::Step(d, p as u8, s, f, v[f as usize])); }
    }
    fn length(&self) -> u8 { self.headers[self.dev as usize][self.pat()][1] }
    fn select_pattern(&mut self, p: u8, o: &mut impl FnMut(Cmd)) {
        self.pattern[self.dev as usize] = p & 31;
        self.params[self.dev as usize][1] = p & 31;
        o(Cmd::Param(self.dev, 1, p & 31));
    }
    fn silence(&mut self, o: &mut impl FnMut(Cmd)) { if let Some((d, m)) = self.live_note.take() { o(Cmd::Note(d, m, 0)); } }

    /// One panel event. `ms` is a clock that only moves forward.
    pub fn event(&mut self, ev: Ev, ms: u32, mut out: impl FnMut(Cmd)) {
        let o = &mut out;
        let bass = self.dev < 2;
        match ev {
            Ev::Button(13, true) => { self.rec_down = true; self.rec_combo = false; }
            Ev::Button(13, false) => {
                if self.rec_down && !self.rec_combo {
                    let c = self.dev; let v = self.channels[c as usize][0] ^ 1;
                    self.channels[c as usize][0] = v; o(Cmd::Channel(c, 0, v));
                }
                self.rec_down = false;
            }
            Ev::Button(12, true) => { self.silence(o); self.playing = !self.playing; o(if self.playing { Cmd::Play } else { Cmd::Stop }); }
            Ev::Button(b @ 8..=11, true) => { self.silence(o); self.dev = b - 8; self.page = Page::Device(0); if self.dev > 1 { self.note_mode = false; } }
            Ev::Button(2, true) => self.page = match self.page { Page::Effect(i) => Page::Effect((i + 1) % 5), _ => Page::Effect(0) },
            Ev::Button(3, true) => self.page = match self.page {
                Page::Device(i) => Page::Device((i + 1) % if bass { 3 } else { 2 }), _ => Page::Device(0) },
            Ev::Button(7, true) => self.page = if self.page == Page::General { Page::Device(0) } else { Page::General },
            Ev::Button(6, true) if bass => { self.silence(o); self.note_mode = !self.note_mode; }
            Ev::Button(b @ (0 | 1 | 4 | 5), true) if bass => {
                let mut v = self.p303[self.dev as usize][self.pat()][self.cursor as usize];
                match b { 4 => v[2] ^= 1, 5 => v[1] ^= 1,
                    _ => { let oc = (v[3] as i8 - v[4] as i8 + if b == 0 { -1 } else { 1 }).clamp(-1, 1); v[3] = (oc > 0) as u8; v[4] = (oc < 0) as u8; } }
                self.set_step303(self.cursor, v, o);
            }
            Ev::Button(b @ (0 | 1), true) => { let i = &mut self.inst[self.dev as usize - 2]; *i = (*i + if b == 0 { 11 } else { 1 }) % 12; }
            Ev::Button(..) => {}
            Ev::Key(k, down) if self.note_mode => {
                if !down { if self.live_note == Some((self.dev, k + 29)) { self.silence(o); } return; }
                let s = k as i8 - 7; // C4 starts the middle octave
                let oc = s.div_euclid(12);
                let v0 = self.p303[self.dev as usize][self.pat()][self.cursor as usize];
                self.set_step303(self.cursor, [s.rem_euclid(12) as u8, v0[1], v0[2], (oc > 0) as u8, (oc < 0) as u8, 0], o);
                if !self.playing { self.silence(o); o(Cmd::Note(self.dev, k + 29, 80)); self.live_note = Some((self.dev, k + 29)); }
                self.cursor = (self.cursor + 1) % self.length();
            }
            Ev::Key(_, false) => {}
            Ev::Key(k, true) => {
                if let Some(s) = WHITE_KEYS.iter().position(|b| *b == k) {
                    self.cursor = s as u8;
                    if bass {
                        let mut v = self.p303[self.dev as usize][self.pat()][s]; v[5] ^= 1; self.set_step303(s as u8, v, o);
                    } else {
                        let (d, p) = (self.dev as usize - 2, self.pat()); let i = self.inst[d];
                        let c = &mut self.pdr[d][p][s][i as usize];
                        *c = match (d, i, *c) { (0, _, 0) => 1, (0, ..) => 0, (_, _, 0) => 2, (_, 0, _) => 0, (_, _, 2) => 1, (_, _, 1) => 4, _ => 0 };
                        o(Cmd::Step(self.dev, p as u8, s as u8, i, *c));
                    }
                } else if let Some(b) = BLACK_KEYS.iter().position(|b| *b == k) {
                    let p = self.pat() as u8;
                    match b as u8 {
                        b @ 0..=7 => self.select_pattern(p & 24 | b, o),
                        8 => self.select_pattern(p.wrapping_sub(8), o), 9 => self.select_pattern(p.wrapping_add(8), o),
                        _ if self.rec_down => { // REC + last black key: clear the pattern
                            self.rec_combo = true;
                            for s in 0..16 {
                                if bass { self.set_step303(s, [0, 0, 0, 0, 0, 1], o); }
                                else { self.pdr[self.dev as usize - 2][p as usize][s as usize] = [0; 12]; for f in 0..12 { o(Cmd::Step(self.dev, p, s, f, 0)); } }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ev::Turn(e, g) => {
                let fast = self.last_turn.0 == e && ms.wrapping_sub(self.last_turn.1) < 70; self.last_turn = (e, ms);
                let moved = |v: i32, min: i32, max: i32, step: i32| (v + g as i32 * step).clamp(min, max);
                match e {
                    0 => { self.tempo = moved(self.tempo as i32, 40, 250, 1) as u16; o(Cmd::Tempo(self.tempo as u32 * 1000)); }
                    1 => { let p = moved(self.pat() as i32, 0, 31, 1) as u8; if p != self.pat() as u8 { self.select_pattern(p, o); } }
                    2 if bass => self.cursor = moved(self.cursor as i32, 0, self.length() as i32 - 1, 1) as u8,
                    2 => { let i = &mut self.inst[self.dev as usize - 2]; *i = moved(*i as i32, 0, 11, 1) as u8; }
                    _ => if let Some(x) = self.current_page().get(e as usize - 3).copied() {
                        let min = matches!(x.t, T::Field(1) | T::Dev(DELAY, 1)) as i32;
                        let v = moved(self.value(x.t) as i32, min, x.max as i32, if fast && x.max == 127 { 4 } else { 1 }) as u8;
                        if v == self.value(x.t) { return; }
                        *self.cell_mut(x.t) = v;
                        let (d, p) = (self.dev, self.pat() as u8);
                        o(match x.t { T::Dev(d, c) => Cmd::Param(d, c, v), T::Global(k) => Cmd::Global(k, v), T::Channel(k) => Cmd::Channel(d, k, v),
                            T::Field(f) => Cmd::Field(d, p, f, v), T::Shuffle => Cmd::Shuffle(v), T::Vintage => Cmd::Vintage(v) });
                    }
                }
                self.cursor = self.cursor.min(self.length() - 1);
            }
        }
    }

    /// What is shown. `step`: steps played since the start, if playing.
    pub fn view(&self, step: Option<u32>) -> View {
        let (d, p) = (self.dev as usize, self.pat());
        let mut v = View { dev: self.dev, note_mode: self.note_mode, playing: self.playing, cursor: self.cursor, pattern: p as u8, length: self.length(), tempo: self.tempo,
            muted: core::array::from_fn(|c| self.channels[c][0] == 0), playhead: step.map(|s| (s % self.length() as u32) as u8), inst: 0,
            bass: [None; 16], drums: [[0; 12]; 16], title: "", params: [None; 4], leds: 0, keys: 0 };
        v.title = match self.page { Page::Effect(i) => EFFECTS[i as usize].0, Page::General => "PATTERN",
            Page::Device(i) if i as usize == if d < 2 { 2 } else { 1 } => "CHANNEL", Page::Device(_) => "SOUND" };
        for (a, x) in v.params.iter_mut().zip(self.current_page()) { *a = Some((x.n, self.value(x.t), x.max, x.f)); }
        let mut act = 0u32;
        if d < 2 { for s in 0..16 { let x = self.p303[d][p][s]; if x[5] == 0 { act |= 1 << s; }
            v.bass[s] = Some((x[0] as i8 + 12 * (x[3] as i8 - x[4] as i8), x[2] != 0, x[1] != 0, x[5] != 0)); } }
        else { v.inst = self.inst[d - 2]; v.drums = self.pdr[d - 2][p]; for s in 0..16 { if v.drums[s][v.inst as usize] != 0 { act |= 1 << s; } } }
        act &= (1u32 << v.length) - 1;
        if let Some(c) = v.playhead { act ^= 1 << c; }
        if self.note_mode {
            if let Some((s, _, _, false)) = v.bass[self.cursor as usize] { let k = s + 7; if (0..27).contains(&k) { v.keys |= 1 << k; } }
        } else {
            for (s, k) in WHITE_KEYS.iter().enumerate() { v.keys |= (act >> s & 1) << k; }
            v.keys |= 1 << BLACK_KEYS[p & 7];
        }
        v.leds = 1 << (8 + d) | (self.note_mode as u16) << 6 | (v.muted[d] as u16) << 13
            | match self.page { Page::Effect(_) => 1 << 2, Page::General => 1 << 7, Page::Device(i) => ((i > 0) as u16) << 3 };
        if let Some((_, a, s, _)) = v.bass[self.cursor as usize] { v.leds |= (a as u16) << 4 | (s as u16) << 5; }
        v
    }
}

#[derive(Clone, Copy)]
pub struct View {
    pub dev: u8, pub note_mode: bool, pub playing: bool, pub cursor: u8, pub pattern: u8, pub length: u8, pub tempo: u16, pub muted: [bool; 4],
    pub playhead: Option<u8>, pub inst: u8,
    /// (semitone -12..24, accent, slide, rest) of each 303 step.
    pub bass: [Option<(i8, bool, bool, bool)>; 16],
    pub drums: [[u8; 12]; 16],
    pub title: &'static str,
    /// Name, value, maximum and format of the four knobs.
    pub params: [Option<(&'static str, u8, u8, F)>; 4],
    /// Lights of the buttons (bit = button) and of the keys (bit = key).
    pub leds: u16, pub keys: u32,
}
/// A knob value in four characters.
pub fn text(v: u8, f: F) -> [u8; 4] {
    let mut b = *b"    ";
    let fixed = |s: &str| { let mut b = *b"    "; for (a, c) in b.iter_mut().zip(s.bytes()) { *a = c; } b };
    let (sign, n) = match f {
        F::OnOff => return fixed(["OFF", "ON"][(v != 0) as usize]),
        F::Channel => return fixed(["OFF", "303A", "303B", "808", "909"][v.min(4) as usize]),
        F::Comp => return fixed(["OFF", "MAIN", "303A", "303B", "808", "909"][v.min(5) as usize]),
        F::Wave => return fixed(["SAW", "SQR"][(v != 0) as usize]),
        F::Filter => return fixed(["BP", "LP"][(v != 0) as usize]),
        F::Pan if v == 64 => return fixed("MID"),
        F::Pan => (Some(if v < 64 { b'L' } else { b'R' }), v.abs_diff(64)),
        F::Num => (None, v),
    };
    let mut i = 0; if let Some(s) = sign { b[0] = s; i = 1; }
    if n >= 100 { b[i] = b'0' + n / 100; i += 1; }
    if n >= 10 { b[i] = b'0' + n / 10 % 10; i += 1; }
    b[i] = b'0' + n % 10;
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::{boxed::Box, vec::Vec};
    fn ui() -> Box<Ui> { let mut u: Box<Ui> = unsafe { Box::new_zeroed().assume_init() }; u.init(); u }
    fn send(u: &mut Ui, e: Ev) -> Vec<Cmd> { let mut v = Vec::new(); u.event(e, 0, |c| v.push(c)); v }
    #[test] fn buttons_pick_the_device_and_play_toggles() {
        let mut u = ui();
        for d in 0..4 { send(&mut u, Ev::Button(8 + d, true)); assert_eq!(u.dev, d); }
        assert_eq!(send(&mut u, Ev::Button(12, true)), [Cmd::Play]); assert_eq!(send(&mut u, Ev::Button(12, true)), [Cmd::Stop]);
    }
    #[test] fn steps_of_the_909_and_the_808() {
        let mut u = ui(); send(&mut u, Ev::Button(11, true));
        let k = Ev::Key(WHITE_KEYS[1], true);
        for v in [2, 1, 4, 0] { assert_eq!(send(&mut u, k), [Cmd::Step(3, 0, 1, 1, v)]); }
        send(&mut u, Ev::Button(10, true));
        for v in [1, 0] { assert_eq!(send(&mut u, k), [Cmd::Step(2, 0, 1, 1, v)]); }
    }
    #[test] fn entering_notes() {
        let mut u = ui(); send(&mut u, Ev::Button(6, true));
        for (k, note, up, down) in [(0u8, 5, 0, 1), (6, 11, 0, 1), (7, 0, 0, 0), (18, 11, 0, 0), (19, 0, 1, 0), (26, 7, 1, 0)] {
            let c = u.cursor; let v = send(&mut u, Ev::Key(k, true));
            assert!(v.contains(&Cmd::Step(0, 0, c, 0, note)) && v.contains(&Cmd::Step(0, 0, c, 3, up)) && v.contains(&Cmd::Step(0, 0, c, 4, down)) && v.contains(&Cmd::Step(0, 0, c, 5, 0)));
            assert!(v.contains(&Cmd::Note(0, 29 + k, 80)));
            assert_eq!(u.view(None).bass[c as usize].unwrap().0, k as i8 - 7);
            assert_eq!(send(&mut u, Ev::Key(k, false)), [Cmd::Note(0, 29 + k, 0)]);
            assert_eq!(u.cursor, c + 1);
        }
    }
    #[test] fn rec_mutes_and_rec_plus_black_key_clears() {
        let mut u = ui();
        send(&mut u, Ev::Button(13, true)); assert_eq!(send(&mut u, Ev::Button(13, false)), [Cmd::Channel(0, 0, 0)]);
        assert!(send(&mut u, Ev::Key(BLACK_KEYS[10], true)).is_empty());
        send(&mut u, Ev::Button(13, true)); assert_eq!(send(&mut u, Ev::Key(BLACK_KEYS[10], true)).len(), 96);
        assert!(send(&mut u, Ev::Button(13, false)).is_empty());
        assert!(u.view(None).bass.iter().all(|s| s.unwrap().3));
    }
    /// Thousands of random events: no command leaves its limits, and the state on screen matches
    /// what the engine was sent.
    #[test] fn random_events() {
        let mut u = ui(); let mut r = 1u32; let mut rnd = |n: u32| { r ^= r << 13; r ^= r >> 17; r ^= r << 5; r % n };
        let mut mirror = std::collections::HashMap::new();
        fn key(c: Cmd) -> Option<([u8; 5], u8)> { Some(match c { Cmd::Param(a, b, v) => ([0, a, b, 0, 0], v), Cmd::Global(a, v) => ([1, a, 0, 0, 0], v), Cmd::Channel(a, b, v) => ([2, a, b, 0, 0], v),
            Cmd::Field(a, b, c, v) => ([3, a, b, c, 0], v), Cmd::Step(a, b, c, d, v) => ([4 + a, b, c, d, 0], v), Cmd::Shuffle(v) => ([9; 5], v), Cmd::Vintage(v) => ([10; 5], v), _ => return None }) }
        u.dump(|c| if let Some((k, v)) = key(c) { mirror.insert(k, v); });
        for i in 0..200_000 {
            let ev = match rnd(3) { 0 => Ev::Button(rnd(14) as u8, rnd(2) == 0), 1 => Ev::Key(rnd(27) as u8, rnd(2) == 0), _ => Ev::Turn(rnd(7) as u8, rnd(9) as i8 - 4) };
            u.event(ev, i * 30, |c| {
                match c { Cmd::Field(_, p, 1, v) => assert!(p < 32 && (1..=16).contains(&v)), Cmd::Step(d, p, s, _, v) => assert!(d < 4 && p < 32 && s < 16 && v <= 12), Cmd::Param(d, 1, v) if d < 4 => assert!(v < 32), Cmd::Param(5, 1, v) => assert!((1..=32).contains(&v)), Cmd::Param(_, _, v) => assert!(v < 128), Cmd::Tempo(t) => assert!((40_000..=250_000).contains(&t)), _ => {} }
                if let Some((k, v)) = key(c) { mirror.insert(k, v); }
            });
            assert!(u.cursor < 16); let v = u.view(Some(i)); for (_, x, _, f) in v.params.into_iter().flatten() { text(x, f); }
        }
        let mut n = 0; u.dump(|c| if let Some((k, v)) = key(c) { assert_eq!(mirror[&k], v, "{c:?}"); n += 1; }); assert!(n > 15_000);
    }
    #[test] fn value_text() { for (v, f, t) in [(127, F::Num, "127 "), (100, F::Num, "100 "), (7, F::Num, "7   "), (64, F::Pan, "MID "), (0, F::Pan, "L64 "), (127, F::Pan, "R63 "), (70, F::Pan, "R6  ")] { assert_eq!(text(v, f), t.as_bytes()); } }
}
