//! The 808 and 909 pattern editors' randomizer (task-383, docs/ui_spec.md section 24.1 and the
//! 909's differences in 25.1): the pure part, as `crate::randomizer` is the 303's. The panel's
//! settings ([`Settings`]), a roll ([`Roll`]: each lane's density and fixed random numbers per
//! lane and step) and the overlay they make of a pattern ([`overlay`]).
//!
//! The densities are the original's Randomize Pattern (section 28.3); Groove weighs them by the
//! step's musical place ([`groove`]).

use crate::drum_editor::{AC, CH909, DRUMS, Machine, OH909, STEP_BYTES, cell};
use crate::editor_frame::STEPS;
pub use crate::randomizer::Mode;
use crate::randomizer::Rng;

/// The rows of a drum grid: the accent (step byte 0) and the 11 drums (1..=11).
pub const LANES: usize = DRUMS + 1;

/// Rows as a mask: bit `n` for step byte `n`.
pub type Rows = u16;

/// Every row, AC included.
pub const ALL_ROWS: Rows = (1 << LANES) - 1;

const fn rows(columns: &[usize]) -> Rows {
    let mut m = 0;
    let mut i = 0;
    while i < columns.len() {
        m |= 1 << columns[i];
        i += 1;
    }
    m
}

/// The Drums dropdown of the 808 (its rows: BD SD LT/LC MT/MC HT/HC RS/CL CP/MA CB CY OH CH).
const GROUPS_808: [(&str, Rows); 7] = [
    ("None", 0),
    ("All", ALL_ROWS),
    ("Kick & Snare", rows(&[1, 2])),
    ("Hats", rows(&[10, 11])),
    ("Toms", rows(&[3, 4, 5])),
    ("Cymbal", rows(&[9])),
    ("Percussion", rows(&[6, 7, 8])),
];

/// The Drums dropdown of the 909 (its rows: BD SD LT MT HT RS CP CH OH CC RC).
const GROUPS_909: [(&str, Rows); 7] = [
    ("None", 0),
    ("All", ALL_ROWS),
    ("Kick & Snare", rows(&[1, 2])),
    ("Hats", rows(&[8, 9])),
    ("Toms", rows(&[3, 4, 5])),
    ("Cymbals", rows(&[10, 11])),
    ("Percussion", rows(&[6, 7])),
];

/// The entries of machine `m`'s Drums dropdown, top to bottom, with their rows.
pub fn groups(m: Machine) -> &'static [(&'static str, Rows)] {
    match m {
        Machine::Tr808 => &GROUPS_808,
        Machine::Tr909 => &GROUPS_909,
    }
}

/// The entry whose rows are `r`, `None` for a manual highlight that is none of them.
pub fn group_of(m: Machine, r: Rows) -> Option<usize> {
    groups(m).iter().position(|g| g.1 == r & ALL_ROWS)
}

/// The amounts, in the panel's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amount {
    Hits,
    Accent,
    /// The 909: the share of the hits that are no flams that are high.
    High,
    /// The 909: the share of the hits that are flams.
    Flam,
}

impl Amount {
    pub fn label(self) -> &'static str {
        match self {
            Amount::Hits => "Hits",
            Amount::Accent => "Accent",
            Amount::High => "High",
            Amount::Flam => "Flam",
        }
    }

    /// The amounts machine `m` has.
    pub fn of(m: Machine) -> &'static [Amount] {
        match m {
            Machine::Tr808 => &[Amount::Hits, Amount::Accent],
            Machine::Tr909 => &[Amount::Hits, Amount::Accent, Amount::High, Amount::Flam],
        }
    }
}

/// The panel's settings of one drum window, kept in the app's settings file (not in the song).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    /// The highlighted rows.
    pub rows: Rows,
    /// Random favors musical places.
    pub groove: bool,
    /// Hits, Accent, High and Flam, 0..=100 (%); the 808 has only the first two.
    pub amounts: [u8; 4],
}

impl Default for Settings {
    /// Random, every row, Groove on, Hits 50%, Accent 25%, High 50%, Flam 0%.
    fn default() -> Self {
        Self {
            mode: Mode::Random,
            rows: ALL_ROWS,
            groove: true,
            amounts: [50, 25, 50, 0],
        }
    }
}

impl Settings {
    /// Whether the row of step byte `column` is highlighted.
    pub fn row(&self, column: usize) -> bool {
        self.rows & (1 << column) != 0
    }

    pub fn set_row(&mut self, column: usize, on: bool) {
        if on {
            self.rows |= 1 << column;
        } else {
            self.rows &= !(1 << column);
        }
    }

    /// Amount `a` as a share, 0..=1.
    pub fn amount(&self, a: Amount) -> f64 {
        f64::from(self.amounts[a as usize].min(100)) / 100.0
    }

    /// The amount of the row of step byte `column`: Accent for AC, Hits for a drum.
    fn row_amount(&self, column: usize) -> f64 {
        self.amount(if column == AC {
            Amount::Accent
        } else {
            Amount::Hits
        })
    }
}

/// The numbers of one step of one lane in a roll, each in 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Numbers {
    /// Random: a hit when below the step's threshold.
    pub hit: f64,
    /// Random, the 909: a flam when below the Flam amount.
    pub flam: f64,
    /// Random, the 909: high when below the High amount, else low.
    pub high: f64,
    /// Alter: the step takes part when below the lane's amount.
    pub alter: f64,
    /// Alter: the step's place in the lane's shuffle order.
    pub order: f64,
}

/// A lane's part of a roll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    /// The original's `d`, 1..=15: a drum's density is 1/(d+1) ([`density`]).
    pub d: u8,
    pub steps: [Numbers; STEPS],
}

/// A roll: every lane's density and fixed numbers, from a seed. An amount only moves the
/// threshold they are compared with; Reroll takes a new seed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roll {
    /// By step byte (0 the accent, whose `d` is not used).
    pub lanes: [Lane; LANES],
}

impl Roll {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let lanes = std::array::from_fn(|_| Lane {
            d: 1 + ((rng.unit() * 15.0) as u8).min(14),
            steps: std::array::from_fn(|_| Numbers {
                hit: rng.unit(),
                flam: rng.unit(),
                high: rng.unit(),
                alter: rng.unit(),
                order: rng.unit(),
            }),
        });
        Self { lanes }
    }
}

/// The share of steps the original's Randomize Pattern makes hits in the drum lane `column` for
/// its `d`: 1/(d+1), and 1/(4d+1) for the 909's toms, crash and ride.
pub fn density(m: Machine, column: usize, d: u8) -> f64 {
    let sparse = m == Machine::Tr909 && matches!(column, 3 | 4 | 5 | 10 | 11);
    1.0 / (f64::from(d) * if sparse { 4.0 } else { 1.0 } + 1.0)
}

/// Four beats of the same four weights.
const fn beats(w: [f64; 4]) -> [f64; STEPS] {
    let [a, b, c, d] = w;
    [a, b, c, d, a, b, c, d, a, b, c, d, a, b, c, d]
}

/// The Groove weights, one per step: a lane's threshold is multiplied by them.
type Weights = [f64; STEPS];

/// The beats, the first strongest.
const W_AC: Weights = [
    2.5, 0.4, 1.0, 0.4, 2.0, 0.4, 1.0, 0.4, 2.0, 0.4, 1.0, 0.4, 2.0, 0.4, 1.0, 0.4,
];
/// The beats, a push on step 11.
const W_BD: Weights = [
    8.0, 0.3, 0.8, 0.3, 5.0, 0.3, 0.8, 0.3, 6.0, 0.3, 1.5, 0.3, 5.0, 0.3, 0.8, 0.3,
];
/// Steps 5 and 13, ghost notes on 8, 10 and 16.
const W_SD: Weights = [
    0.1, 0.2, 0.3, 0.3, 8.0, 0.2, 0.3, 0.8, 0.1, 0.8, 0.3, 0.3, 8.0, 0.2, 0.3, 0.8,
];
/// The toms: a fill down over the last beat, high to low.
const W_LT: Weights = [
    0.2, 0.2, 0.2, 0.4, 0.2, 0.2, 0.4, 0.4, 0.2, 0.2, 0.4, 0.4, 0.5, 0.5, 3.0, 4.0,
];
const W_MT: Weights = [
    0.2, 0.2, 0.2, 0.4, 0.2, 0.2, 0.4, 0.4, 0.2, 0.2, 0.4, 0.4, 0.5, 4.0, 3.0, 0.5,
];
const W_HT: Weights = [
    0.2, 0.2, 0.2, 0.4, 0.2, 0.2, 0.4, 0.4, 0.2, 0.2, 0.4, 0.4, 4.0, 3.0, 0.5, 0.5,
];
/// Rim shot or claves: the son clave's steps 1, 4, 7, 11 and 13.
const W_RS: Weights = [
    3.0, 0.2, 0.2, 3.0, 0.2, 0.2, 3.0, 0.2, 0.2, 0.2, 3.0, 0.2, 3.0, 0.2, 0.2, 0.2,
];
/// Steps 5 and 13.
const W_CP: Weights = [
    0.1, 0.1, 0.2, 0.2, 7.0, 0.1, 0.2, 0.3, 0.1, 0.1, 0.2, 0.2, 7.0, 0.1, 0.3, 0.5,
];
/// The cowbell: eighths, the offbeats first.
const W_CB: Weights = beats([1.0, 0.3, 2.0, 0.5]);
/// The 808's cymbal: step 1, then step 9 and the eighths.
const W_CY: Weights = [
    5.0, 0.2, 0.8, 0.2, 1.0, 0.2, 0.8, 0.2, 2.0, 0.2, 0.8, 0.2, 1.0, 0.2, 0.8, 0.2,
];
/// The offbeats.
const W_OH: Weights = beats([0.2, 0.1, 5.0, 0.2]);
/// The offbeats, then the beats, some sixteenths.
const W_CH: Weights = beats([1.5, 0.8, 3.0, 0.8]);
/// The crash: step 1, less step 9.
const W_CC: Weights = [
    12.0, 0.2, 0.4, 0.2, 0.4, 0.2, 0.4, 0.2, 3.0, 0.2, 0.4, 0.2, 0.4, 0.2, 0.4, 0.8,
];
/// The ride: eighths, the offbeats first.
const W_RC: Weights = beats([3.0, 0.5, 5.0, 0.5]);

/// The Groove weights of machine `m`'s row of step byte `column`.
pub fn groove(m: Machine, column: usize) -> &'static Weights {
    match (m, column) {
        (_, AC) => &W_AC,
        (_, 1) => &W_BD,
        (_, 2) => &W_SD,
        (_, 3) => &W_LT,
        (_, 4) => &W_MT,
        (_, 5) => &W_HT,
        (_, 6) => &W_RS,
        (_, 7) => &W_CP,
        (Machine::Tr808, 8) => &W_CB,
        (Machine::Tr808, 9) => &W_CY,
        (Machine::Tr808, 10) => &W_OH,
        (Machine::Tr808, _) => &W_CH,
        (Machine::Tr909, 8) => &W_CH,
        (Machine::Tr909, 9) => &W_OH,
        (Machine::Tr909, 10) => &W_CC,
        (Machine::Tr909, _) => &W_RC,
    }
}

fn at(s: usize, column: usize) -> usize {
    2 + STEP_BYTES * s + column
}

/// The overlay of `base` (194 bytes) of machine `m`: what the randomizer's `settings` and `roll`
/// make of it. Only the highlighted rows change, and only within the pattern's length.
pub fn overlay(m: Machine, base: &[u8], settings: &Settings, roll: &Roll) -> Vec<u8> {
    match settings.mode {
        Mode::Random => random(m, base, settings, roll),
        Mode::Alter => alter(m, base, settings, roll),
    }
}

fn length(b: &[u8]) -> usize {
    b[1].clamp(1, STEPS as u8) as usize
}

/// The amount above which step `st` of lane `column` is on in Random: its number over the
/// lane's 2 x density (a drum) or 1 (AC), and over its Groove weight. So a larger amount only
/// adds.
fn on_from(m: Machine, s: &Settings, roll: &Roll, column: usize, st: usize) -> f64 {
    let lane = &roll.lanes[column];
    let mut scale = if column == AC {
        1.0
    } else {
        2.0 * density(m, column, lane.d)
    };
    if s.groove {
        scale *= groove(m, column)[st];
    }
    lane.steps[st].hit / scale
}

/// Random: new values in the highlighted rows. A drum step is a hit when its number is below
/// Hits x 2 x the lane's density (50%: the original's distribution), an AC step on when its
/// number is below Accent, with Groove both weighted by the step. A 909 hit is a flam, high or
/// low by its own numbers.
///
/// The 909's hi-hats never share a step: with both rows highlighted, the one of the two that
/// comes on at the lower amount has the step at every amount (so raising Hits still only adds,
/// and never swaps one for the other); with one highlighted, it gets no hit where the pattern
/// has the other.
fn random(m: Machine, base: &[u8], s: &Settings, roll: &Roll) -> Vec<u8> {
    let mut b = base.to_vec();
    for column in (0..LANES).filter(|&c| s.row(c)) {
        let other = other_hat(m, column);
        for st in 0..length(base) {
            let from = on_from(m, s, roll, column, st);
            let mut on = from < s.row_amount(column);
            if let Some(o) = other {
                on &= if s.row(o) {
                    let theirs = on_from(m, s, roll, o, st);
                    from < theirs || (from == theirs && column == CH909)
                } else {
                    cell(base, st, o) == 0
                };
            }
            let n = &roll.lanes[column].steps[st];
            b[at(st, column)] = match (on, m) {
                (false, _) => 0,
                (true, Machine::Tr808) => 1,
                (true, Machine::Tr909) if column == AC => 2,
                (true, Machine::Tr909) if n.flam < s.amount(Amount::Flam) => 3,
                (true, Machine::Tr909) => 1 + u8::from(n.high < s.amount(Amount::High)),
            };
        }
    }
    b
}

/// The other hi-hat of the 909's hi-hat row `column`.
fn other_hat(m: Machine, column: usize) -> Option<usize> {
    (m == Machine::Tr909 && (column == CH909 || column == OH909)).then(|| CH909 + OH909 - column)
}

/// Alter: every highlighted lane shuffles on its own. The steps whose number is below the
/// lane's amount (Hits, or Accent for AC) pass their values along one cycle in the lane's
/// shuffle order, so no value is lost or changed.
///
/// The 909's hi-hats: with both rows highlighted they move together, as one lane with CH's
/// numbers; a step the pattern holds both on keeps them. With one highlighted, the steps that
/// hold the other do not take part.
fn alter(m: Machine, base: &[u8], s: &Settings, roll: &Roll) -> Vec<u8> {
    let mut b = base.to_vec();
    for column in (0..LANES).filter(|&c| s.row(c)) {
        let other = other_hat(m, column);
        let pair = other.filter(|&o| s.row(o));
        if pair.is_some() && column == OH909 {
            continue; // moved with CH
        }
        let hit = |st, c| cell(base, st, c) != 0;
        let may = |st: usize| match other {
            Some(o) if pair.is_some() => !(hit(st, column) && hit(st, o)),
            Some(o) => !hit(st, o),
            None => true,
        };
        let n = &roll.lanes[column].steps;
        let mut order: Vec<usize> = (0..length(base))
            .filter(|&st| n[st].alter < s.row_amount(column) && may(st))
            .collect();
        order.sort_by(|&x, &y| n[x].order.total_cmp(&n[y].order).then(x.cmp(&y)));
        for (j, &from) in order.iter().enumerate() {
            let to = order[(j + 1) % order.len()];
            for c in [Some(column), pair].into_iter().flatten() {
                b[at(to, c)] = base[at(from, c)];
            }
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drum_editor::{PATTERN_BYTES, with_cell};
    use crate::pattern_editor::with_length;

    const M8: Machine = Machine::Tr808;
    const M9: Machine = Machine::Tr909;

    fn empty() -> Vec<u8> {
        let mut b = vec![0u8; PATTERN_BYTES];
        b[1] = 16;
        b
    }

    /// Hits in every lane, no two lanes alike; on the 909 all three values and no step with both
    /// hi-hats.
    fn varied(m: Machine) -> Vec<u8> {
        let mut b = empty();
        for c in 0..LANES {
            for st in 0..STEPS {
                let on = (st * (c + 3) + c) % 7 < 3;
                let v = match m {
                    _ if !on => 0,
                    M8 => 1,
                    M9 if c == AC => 2,
                    M9 => 1 + ((st + c) % 3) as u8,
                };
                b = with_cell(&b, st, c, v);
            }
        }
        if m == M9 {
            for st in 0..STEPS {
                if cell(&b, st, CH909) != 0 {
                    b = with_cell(&b, st, OH909, 0);
                }
            }
        }
        b
    }

    fn lane(b: &[u8], c: usize) -> Vec<u8> {
        (0..STEPS).map(|st| cell(b, st, c)).collect()
    }

    fn set(mode: Mode, rows: Rows, groove: bool, amounts: [u8; 4]) -> Settings {
        Settings {
            mode,
            rows,
            groove,
            amounts,
        }
    }

    fn sorted(mut v: Vec<u8>) -> Vec<u8> {
        v.sort();
        v
    }

    fn both_hats(b: &[u8]) -> usize {
        (0..STEPS)
            .filter(|&st| cell(b, st, CH909) != 0 && cell(b, st, OH909) != 0)
            .count()
    }

    #[test]
    fn the_groups_cover_each_drum_once_and_a_manual_highlight_is_none() {
        for m in Machine::ALL {
            let g = groups(m);
            assert_eq!((g[0], g[1]), (("None", 0), ("All", ALL_ROWS)));
            assert_eq!(ALL_ROWS & 1 << AC, 1, "All has AC");
            let drums = g[2..].iter().fold(0, |all, &(name, r)| {
                assert_eq!(all & r, 0, "{name}");
                all | r
            });
            assert_eq!(drums, ALL_ROWS & !1);
            for (i, &(_, r)) in g.iter().enumerate() {
                assert_eq!(group_of(m, r), Some(i));
            }
            assert_eq!(group_of(m, 0b10), None);
        }
    }

    #[test]
    fn a_roll_is_fixed_by_its_seed_and_its_densities_are_the_originals() {
        assert_eq!(Roll::new(5), Roll::new(5));
        assert_ne!(Roll::new(5), Roll::new(6));
        let mut seen = [0usize; 16];
        for seed in 0..500 {
            for l in Roll::new(seed).lanes {
                seen[l.d as usize] += 1;
            }
        }
        assert_eq!(seen[0], 0);
        // 6000 draws, 400 of each
        assert!(seen[1..].iter().all(|n| (300..500).contains(n)), "{seen:?}");
        assert_eq!(density(M8, 3, 1), 0.5);
        assert_eq!(density(M8, 11, 15), 1.0 / 16.0);
        for c in 1..=DRUMS {
            let sparse = [3, 4, 5, 10, 11].contains(&c);
            assert_eq!(
                density(M9, c, 2),
                if sparse { 1.0 / 9.0 } else { 1.0 / 3.0 }
            );
        }
    }

    /// Without Groove, Hits 50% gives each lane the original's share of hits, 100% twice that,
    /// 0% none; Accent is a plain share.
    #[test]
    fn even_random_has_the_densities_of_the_original() {
        for (m, a, c) in [
            (M8, 50, 1),
            (M8, 100, 11),
            (M9, 50, 6),
            (M9, 50, 11),
            (M9, 100, 3),
        ] {
            let s = set(Mode::Random, 1 << c, false, [a, 0, 50, 0]);
            let (mut hits, mut want) = (0.0, 0.0);
            for seed in 0..3000 {
                let roll = Roll::new(seed);
                let o = overlay(m, &empty(), &s, &roll);
                hits += lane(&o, c).iter().filter(|&&v| v != 0).count() as f64;
                want += 16.0 * f64::from(a) / 50.0 * density(m, c, roll.lanes[c].d);
            }
            assert!(
                (hits / want - 1.0).abs() < 0.05,
                "{m:?} {a} {c}: {hits} {want}"
            );
        }
        for m in Machine::ALL {
            let at = |a: u8| {
                (0..500)
                    .map(|seed| {
                        let s = set(Mode::Random, 1, false, [0, a, 0, 0]);
                        let o = overlay(m, &varied(m), &s, &Roll::new(seed));
                        lane(&o, AC).iter().filter(|&&v| v != 0).count()
                    })
                    .sum::<usize>()
            };
            assert_eq!((at(0), at(100)), (0, 8000));
            assert!((1800..2200).contains(&at(25)), "{}", at(25));
            let zero = set(Mode::Random, ALL_ROWS, true, [0, 0, 50, 50]);
            let o = overlay(m, &varied(m), &zero, &Roll::new(1));
            assert_eq!(o, empty(), "0%: none");
        }
    }

    /// Raising an amount only adds hits, and a hit keeps its value (which hi-hat has the step
    /// too), with Groove and without.
    #[test]
    fn sliders_only_add_or_remove() {
        for m in Machine::ALL {
            for groove in [false, true] {
                for seed in 0..40 {
                    let roll = Roll::new(seed);
                    let mut prev = empty();
                    for a in 0..=100 {
                        let s = set(Mode::Random, ALL_ROWS, groove, [a, a, 50, 20]);
                        let now = overlay(m, &varied(m), &s, &roll);
                        for (i, (p, n)) in prev.iter().zip(&now).enumerate().skip(2) {
                            assert!(*p == 0 || p == n, "{m:?} {seed} {a}% byte {i}: {p} -> {n}");
                        }
                        prev = now;
                    }
                }
            }
        }
    }

    #[test]
    fn high_and_flam_share_the_909s_hits_and_the_808_has_only_ones() {
        let values = |high: u8, flam: u8| {
            let mut n = [0usize; 4];
            for seed in 0..400 {
                let s = set(Mode::Random, 0b110, false, [100, 0, high, flam]);
                let o = overlay(M9, &empty(), &s, &Roll::new(seed));
                for v in lane(&o, 1).into_iter().chain(lane(&o, 2)) {
                    n[v as usize] += 1;
                }
            }
            n
        };
        let n = values(50, 0);
        assert_eq!(n[3], 0);
        let share = n[2] as f64 / (n[1] + n[2]) as f64;
        assert!((0.45..0.55).contains(&share), "{share}");
        assert_eq!(&values(0, 0)[2..], [0, 0]);
        assert_eq!(values(100, 0)[1], 0);
        assert_eq!(&values(50, 100)[1..3], [0, 0]);
        // Flam takes from low and high alike, and no hit comes or goes
        let f = values(50, 30);
        assert_eq!(f[0], n[0]);
        let share = f[3] as f64 / (f[1] + f[2] + f[3]) as f64;
        assert!((0.25..0.35).contains(&share), "{share}");
        let s = set(Mode::Random, ALL_ROWS, true, [100, 100, 100, 100]);
        let o8 = overlay(M8, &empty(), &s, &Roll::new(1));
        assert!(o8[2..].iter().all(|&v| v <= 1));
        let o9 = overlay(M9, &empty(), &s, &Roll::new(1));
        assert!(lane(&o9, AC).iter().all(|&v| v == 0 || v == 2));
        assert!(lane(&o9, AC).contains(&2));
    }

    /// Groove: the kick mostly on the beats, snare and clap on steps 5 and 13, the hats on the
    /// offbeats, AC on the beats; no step is impossible.
    #[test]
    fn groove_favors_the_musical_places() {
        for m in Machine::ALL {
            let hits = |c: usize| {
                let s = set(Mode::Random, 1 << c, true, [50, 25, 50, 0]);
                let mut n = [0usize; STEPS];
                for seed in 0..2000 {
                    let o = overlay(m, &empty(), &s, &Roll::new(seed));
                    for (st, v) in lane(&o, c).into_iter().enumerate() {
                        n[st] += usize::from(v != 0);
                    }
                }
                n
            };
            let best = |c: usize, k: usize| {
                let n = hits(c);
                let mut order: Vec<usize> = (0..STEPS).collect();
                order.sort_by_key(|&st| std::cmp::Reverse(n[st]));
                order.truncate(k);
                order.sort();
                order
            };
            let (ch, oh) = if m == M8 { (11, 10) } else { (CH909, OH909) };
            assert_eq!(best(AC, 4), [0, 4, 8, 12]);
            assert_eq!(best(1, 4), [0, 4, 8, 12]);
            assert_eq!(best(2, 2), [4, 12]);
            assert_eq!(best(7, 2), [4, 12]);
            assert_eq!(best(ch, 4), [2, 6, 10, 14]);
            assert_eq!(best(oh, 4), [2, 6, 10, 14]);
            for c in 0..LANES {
                assert!(groove(m, c).iter().all(|&w| w > 0.0));
            }
        }
    }

    #[test]
    fn alter_shuffles_each_lane_on_its_own_and_keeps_its_values() {
        for m in Machine::ALL {
            let base = varied(m);
            let all = set(Mode::Alter, ALL_ROWS, true, [100, 100, 0, 0]);
            let mut apart = 0;
            for seed in 0..50 {
                let roll = Roll::new(seed);
                let o = overlay(m, &base, &all, &roll);
                for c in 0..LANES {
                    assert_eq!(sorted(lane(&o, c)), sorted(lane(&base, c)), "{m:?} {c}");
                }
                // two lanes that are alike do not stay alike
                let twins = (0..STEPS).fold(base.clone(), |b, st| {
                    let v = cell(&b, st, 1);
                    with_cell(&b, st, 2, v)
                });
                let t = overlay(m, &twins, &all, &roll);
                apart += usize::from(lane(&t, 1) != lane(&t, 2));
                // a lane moves the same whatever else is highlighted
                let one = set(Mode::Alter, 1 << 1, true, [100, 100, 0, 0]);
                assert_eq!(lane(&overlay(m, &base, &one, &roll), 1), lane(&o, 1));
                // High, Flam and Groove do nothing in Alter
                let s = set(Mode::Alter, ALL_ROWS, false, [100, 100, 80, 90]);
                assert_eq!(overlay(m, &base, &s, &roll), o);
                // AC follows Accent, the drums Hits
                let s = set(Mode::Alter, ALL_ROWS, true, [0, 100, 0, 0]);
                let a = overlay(m, &base, &s, &roll);
                assert_eq!(lane(&a, AC), lane(&o, AC));
                assert_eq!(lane(&a, 1), lane(&base, 1));
            }
            assert!(apart >= 48, "{apart}");
            let zero = set(Mode::Alter, ALL_ROWS, true, [0; 4]);
            assert_eq!(overlay(m, &base, &zero, &Roll::new(2)), base);
        }
    }

    /// Only the highlighted rows change, and nothing at the header or past the length.
    #[test]
    fn only_highlighted_rows_within_the_length_change() {
        for m in Machine::ALL {
            let base = with_length(&varied(m), 6);
            for mode in [Mode::Random, Mode::Alter] {
                for seed in 0..60u64 {
                    let rows = (seed.wrapping_mul(0x9e37) as Rows) & ALL_ROWS;
                    let s = set(mode, rows, seed % 2 == 0, [100, 100, 50, 30]);
                    let o = overlay(m, &base, &s, &Roll::new(seed));
                    assert_eq!(o[..2], base[..2]);
                    assert_eq!(o[at(6, 0)..], base[at(6, 0)..]);
                    for c in (0..LANES).filter(|&c| !s.row(c)) {
                        assert_eq!(lane(&o, c), lane(&base, c), "{m:?} {mode:?} {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_909s_hats_never_meet_and_alter_loses_no_hit() {
        const CH: Rows = 1 << CH909;
        const OH: Rows = 1 << OH909;
        let base = varied(M9);
        assert_eq!(both_hats(&base), 0);
        for seed in 0..200 {
            let roll = Roll::new(seed);
            for rows in [CH, OH, CH | OH, ALL_ROWS] {
                for a in [30, 100] {
                    for mode in [Mode::Random, Mode::Alter] {
                        let s = set(mode, rows, seed % 2 == 0, [a, a, 50, 20]);
                        let o = overlay(M9, &base, &s, &roll);
                        assert_eq!(both_hats(&o), 0, "{seed} {rows:b} {a} {mode:?}");
                        if mode == Mode::Alter {
                            for c in [CH909, OH909] {
                                assert_eq!(sorted(lane(&o, c)), sorted(lane(&base, c)));
                            }
                        }
                    }
                }
            }
        }
        // the 808's hats are two rows like any others
        let s = set(Mode::Random, ALL_ROWS, true, [100, 0, 0, 0]);
        assert!((0..50).any(|seed| {
            let o = overlay(M8, &empty(), &s, &Roll::new(seed));
            (0..STEPS).any(|st| cell(&o, st, 10) != 0 && cell(&o, st, 11) != 0)
        }));
    }

    /// A song may hold both hi-hats on a step: Alter leaves such a step alone and makes no other;
    /// Random clears it where a row it changes is concerned.
    #[test]
    fn a_step_with_both_hats_in_the_song_is_not_moved() {
        let base = with_cell(&with_cell(&varied(M9), 5, CH909, 1), 5, OH909, 2);
        for seed in 0..50 {
            for rows in [1 << CH909, 1 << OH909, 0b11 << CH909] {
                let s = set(Mode::Alter, rows, true, [100, 0, 0, 0]);
                let o = overlay(M9, &base, &s, &Roll::new(seed));
                assert_eq!((cell(&o, 5, CH909), cell(&o, 5, OH909)), (1, 2));
                assert_eq!(both_hats(&o), 1);
                let s = set(Mode::Random, rows, true, [100, 0, 0, 0]);
                assert_eq!(both_hats(&overlay(M9, &base, &s, &Roll::new(seed))), 0);
            }
        }
    }
}
