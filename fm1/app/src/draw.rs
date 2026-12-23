//! The screen: only what changes is repainted.
use fm1_graphics::{TextGrid, palette::{AMBER, CYAN, GREEN, MUTED, RED, WHITE}};
use fm1_rticx::bsp::display::{Display, Error, SIZE};
use panel_ui::{NAMES808, NAMES909, View, text};
const fn c(r: u16, g: u16, b: u16) -> u16 { (r >> 3) << 11 | (g >> 2) << 5 | b >> 3 }
const BACKGROUND: u16 = 0;
const EMPTY: u16 = c(28, 30, 36); const EMPTY_BEAT: u16 = c(48, 52, 62); const ROW: u16 = c(70, 76, 92);
const BRIGHT: u16 = c(255, 255, 255);
/// The color of each device: 303 A, 303 B, 808, 909.
const COLOR: [u16; 4] = [c(120, 230, 90), c(60, 200, 240), c(255, 150, 40), c(240, 90, 90)];
const DIM: [u16; 4] = [c(50, 100, 40), c(26, 86, 104), c(120, 66, 18), c(110, 40, 40)];
/// The grid: 16 columns of 15 pixels, 96 high, from y = 48.
const Y: u16 = 48; const HEIGHT: u16 = 96;

pub struct Painter { t: TextGrid, col: [u64; 16], foot: [u16; 16], tabs: [u16; 4], bars: [(u16, u16); 4] }
impl Painter {
    pub fn new() -> Self { Self { t: TextGrid::new(), col: [u64::MAX; 16], foot: [1; 16], tabs: [1; 4], bars: [(999, 0); 4] } }
    pub fn clear(&mut self, l: &mut Display) -> Result<(), Error> { l.fill_rect(0, 0, SIZE, SIZE, BACKGROUND) }
    pub fn paint(&mut self, l: &mut Display, v: &View) -> Result<(), Error> {
        let d = v.dev as usize;
        // Device tabs
        for (i, (x, n)) in [(0, "303A"), (5, "303B"), (11, "808"), (16, "909")].into_iter().enumerate() {
            self.t.text(x, 0, n, if v.muted[i] { RED } else if i == d { WHITE } else { MUTED });
            let k = if i == d { COLOR[i] } else { BACKGROUND };
            if self.tabs[i] != k { l.fill_rect(i as u16 * 61, 18, 56, 4, k)?; self.tabs[i] = k; }
        }
        // Pattern, length and tempo
        let name = [b'A' + v.pattern / 8, b'1' + v.pattern % 8];
        self.t.text(0, 2, "PAT", MUTED); self.t.text(4, 2, name, AMBER);
        self.t.text(7, 2, "LEN", MUTED); self.t.number(11, 2, 2, v.length as u32, WHITE);
        self.t.number(14, 2, 3, v.tempo as u32, WHITE); self.t.text(17, 2, "BPM", MUTED);
        // Grid
        for s in 0..16 {
            let k = self.column_key(v, s);
            if self.col[s] != k { if d < 2 { draw_bass(l, v, s)? } else { draw_drums(l, v, s)? } self.col[s] = k; }
            let foot = if v.playhead == Some(s as u8) { BRIGHT } else if s as u8 >= v.length { BACKGROUND } else if d < 2 && s as u8 == v.cursor { COLOR[d] } else { EMPTY_BEAT };
            if self.foot[s] != foot { l.fill_rect(s as u16 * 15, Y + HEIGHT + 3, 13, 5, foot)?; self.foot[s] = foot; }
        }
        // Detail of the step or the drum
        let mut x = [b' '; 20];
        let mut put = |i: usize, t: &[u8]| x[i..i + t.len()].copy_from_slice(t);
        if d < 2 {
            put(0, if v.note_mode { b"NOTE" } else { b"STEP" });
            put(5, &[b'0' + (v.cursor + 1) / 10, b'0' + (v.cursor + 1) % 10]);
            if let Some((n, a, s, r)) = v.bass[v.cursor as usize] {
                if r { put(8, b"REST"); } else { put(8, &note_name(n)); }
                if a { put(13, b"ACC"); } if s { put(17, b"SLD"); }
            }
        } else {
            put(0, b"DRUM"); put(5, (if d == 2 { NAMES808 } else { NAMES909 })[v.inst as usize].as_bytes());
        }
        self.t.text(0, 10, x, if v.note_mode { AMBER } else { CYAN });
        // Knobs
        let mut title = [b' '; 11]; title[..v.title.len()].copy_from_slice(v.title.as_bytes());
        self.t.text(0, 11, title, MUTED);
        self.t.text(15, 11, if v.playing { " PLAY" } else { " STOP" }, if v.playing { GREEN } else { MUTED });
        for i in 0..4 {
            let (mut n, mut val, mut b) = (*b"     ", *b"     ", (0, BACKGROUND));
            if let Some((name, x, max, f)) = v.params[i] {
                n[..name.len()].copy_from_slice(name.as_bytes()); val[..4].copy_from_slice(&text(x, f));
                b = ((x as u16 * 52) / max as u16, COLOR[d]);
            }
            self.t.text(i * 5, 12, n, WHITE); self.t.text(i * 5, 13, val, AMBER);
            if self.bars[i] != b {
                let x = i as u16 * 60;
                if b.0 > 0 { l.fill_rect(x, 228, b.0, 6, b.1)?; }
                l.fill_rect(x + b.0, 228, 54 - b.0, 6, if v.params[i].is_some() { EMPTY_BEAT } else { BACKGROUND })?;
                self.bars[i] = b;
            }
        }
        self.t.paint(l)
    }
    /// Everything that decides how column `s` looks.
    fn column_key(&self, v: &View, s: usize) -> u64 {
        let k = (v.dev as u64) << 61 | ((s as u8 >= v.length) as u64) << 60;
        if let Some((n, a, l, r)) = v.bass[s].filter(|_| v.dev < 2) { return k | (n + 12) as u64 | (a as u64) << 8 | (l as u64) << 9 | (r as u64) << 10; }
        v.drums[s].iter().enumerate().fold(k | (v.inst as u64) << 48, |k, (i, x)| k | (*x as u64) << (4 * i))
    }
}
fn note_name(n: i8) -> [u8; 3] {
    let i = n.rem_euclid(12) as usize;
    [b"CCDDEFFGGAAB"[i], b" # #  # # # "[i], (b'2' as i8 + n.div_euclid(12)) as u8]
}
fn draw_bass(l: &mut Display, v: &View, s: usize) -> Result<(), Error> {
    let (x, d) = (s as u16 * 15, v.dev as usize);
    let inside = (s as u8) < v.length;
    l.fill_rect(x, Y, 13, HEIGHT, if !inside { BACKGROUND } else if s % 4 == 0 { EMPTY_BEAT } else { EMPTY })?;
    l.fill_rect(x + 13, Y, 2, HEIGHT, BACKGROUND)?;
    let Some((n, acc, sl, false)) = v.bass[s] else { return Ok(()) };
    let (strong, dim) = if inside { (COLOR[d], DIM[d]) } else { (DIM[d], EMPTY) };
    // -12..=24 over 80 pixels: the note, and a dim stem down to the bottom; the accent sits at the foot
    let y = Y + 2 + (24 - n.clamp(-12, 24)) as u16 * 2;
    l.fill_rect(x + 4, y + 6, 5, Y + 86 - (y + 6), dim)?;
    l.fill_rect(x, y, if sl { 15 } else { 13 }, 6, strong)?;
    if sl { l.fill_rect(x + 13, y, 2, 6, BRIGHT)?; }
    if acc { l.fill_rect(x + 1, Y + 89, 11, 5, BRIGHT)?; }
    Ok(())
}
fn draw_drums(l: &mut Display, v: &View, s: usize) -> Result<(), Error> {
    let (x, d) = (s as u16 * 15, v.dev as usize);
    let inside = (s as u8) < v.length;
    l.fill_rect(x + 13, Y, 2, HEIGHT, BACKGROUND)?;
    for i in 0..12 {
        let (y, e) = (Y + i as u16 * 8, i == v.inst as usize);
        let k = match v.drums[s][i] { _ if !inside => BACKGROUND, 0 if e => ROW, 0 if s % 4 == 0 => EMPTY_BEAT, 0 => EMPTY, 1 if d == 3 => if e { COLOR[d] } else { DIM[d] }, _ if e => BRIGHT, _ => COLOR[d] };
        l.fill_rect(x, y, 13, 6, k)?; l.fill_rect(x, y + 6, 13, 2, BACKGROUND)?;
    }
    Ok(())
}
