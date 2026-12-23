//! orb's own, not the original's: the Song Editor's write of whole bars to the pattern tracks
//! (task-387, `docs/ui_spec.md` section 29).
//!
//! The four pattern tracks (303-1, 303-2, 808, 909) hold in controller 0 whether the section
//! plays and in controller 1 its pattern (0..=31), both effective at bar lines. What a bar
//! plays is the track's state chased to its start; the last event holds to bar 999.
//!
//! [`Sequencer::write_bars`] gives ranges of bars a pattern or none. Only controllers 0 and 1
//! of the rows written change: their events in the ranges are removed, an event goes where a
//! value changes, and after a range the state from before the write comes back where the
//! track has no event of its own there. Events outside the ranges, off a bar line too, stay.

use super::{BAR, Event, MERGE_CHUNK, Sequencer};
use crate::frame::Devices;

/// The bars of a song.
pub const BARS: u16 = 999;
/// The rows: 303-1, 303-2, 808 and 909, tracks 1 to 4.
pub const ROWS: usize = 4;
/// Controller 0: the section plays; controller 1: its pattern.
const ON: usize = 0;
const PATTERN: usize = 1;

/// Bars `start..end` (from 0, `end` not included) of row `row` (0..=3) get `cell`: the pattern
/// (0..=31), or `None`, where the section is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub row: u8,
    pub start: u16,
    pub end: u16,
    pub cell: Option<u8>,
}

/// Whether `runs` can be written: each a range of the song's bars, in the order of the rows and
/// bars, none over another.
pub fn valid(runs: &[Run]) -> bool {
    runs.iter().all(|r| {
        (r.row as usize) < ROWS && r.start < r.end && r.end <= BARS && r.cell.is_none_or(|p| p < 32)
    }) && runs
        .windows(2)
        .all(|w| (w[0].row, w[0].end) <= (w[1].row, w[1].start) || w[0].row < w[1].row)
}

/// What each bar of a pattern track with `events` plays: the state at its bar line.
pub fn cells(events: &[Event]) -> Vec<Option<u8>> {
    let mut state = [0u8; 2];
    let mut i = 0;
    (0..BARS)
        .map(|bar| {
            while i < events.len() && events[i].tick <= bar as i32 * BAR {
                if let Some(v) = state.get_mut(events[i].ctrl as usize) {
                    *v = events[i].value;
                }
                i += 1;
            }
            (state[ON] != 0).then_some(state[PATTERN] & 31)
        })
        .collect()
}

/// The new events of `runs`, one row's, on a track with `events`, in tick order.
fn plan(events: &[Event], runs: &[Run], mut add: impl FnMut(Event)) {
    // the values before the write as the walk goes (0xFF: none), and those in effect after it
    let mut was = [0xFFu8; 2];
    let mut now;
    let mut i = 0;
    let mut chase = |was: &mut [u8; 2], before: i32| {
        while i < events.len() && events[i].tick < before {
            if let Some(w) = was.get_mut(events[i].ctrl as usize) {
                *w = events[i].value;
            }
            i += 1;
        }
    };
    let mut k = 0;
    while k < runs.len() {
        // (the first bar changes the values of tick 0 where they are: `write_row`)
        chase(&mut was, (runs[k].start as i32 * BAR).max(1));
        now = was;
        let mut end;
        // the runs that follow each other without a gap are one range
        loop {
            let r = &runs[k];
            end = r.end;
            let to = match r.cell {
                Some(p) => [1, p],
                None => [0, now[PATTERN]],
            };
            let tick = r.start as i32 * BAR;
            for c in [ON, PATTERN] {
                // "on" is any value but 0
                let on = c == ON && now[c] != 0xFF && now[c] != 0 && to[c] != 0;
                let same = now[c] == to[c] || on;
                if !same && to[c] != 0xFF && tick > 0 {
                    add(Event {
                        tick,
                        ctrl: c as u8,
                        value: to[c],
                    });
                }
                if !same {
                    now[c] = to[c];
                }
            }
            k += 1;
            if runs.get(k).is_none_or(|n| n.start != end) {
                break;
            }
        }
        if end < BARS {
            let tick = end as i32 * BAR;
            chase(&mut was, tick);
            for c in [ON, PATTERN] {
                let own = events[events.partition_point(|e| e.tick < tick)..]
                    .iter()
                    .take_while(|e| e.tick == tick)
                    .any(|e| e.ctrl as usize == c);
                if !own && was[c] != now[c] && was[c] != 0xFF {
                    add(Event {
                        tick,
                        ctrl: c as u8,
                        value: was[c],
                    });
                }
            }
        }
    }
}

/// The runs of row `row` in `runs`.
fn row_runs(runs: &[Run], row: usize) -> &[Run] {
    let a = runs.partition_point(|r| (r.row as usize) < row);
    let b = runs.partition_point(|r| (r.row as usize) <= row);
    &runs[a..b]
}

impl Sequencer {
    /// Writes `runs` to the pattern tracks (the module doc). In song mode the sections follow
    /// at once where the write changed controller 0 or 1 at the position; what a section
    /// plays changes at its next bar line. Nothing is written, and the answer is false, when
    /// `runs` are not [`valid`] or the song's pool might not have the room. Allocates nothing.
    pub fn write_bars(&mut self, runs: &[Run], devices: &mut Devices) -> bool {
        if !valid(runs) {
            return false;
        }
        let mut nodes = 0;
        for row in 0..ROWS {
            let mut n = 0;
            let list = self.tracks[row + 1].events(&self.pool);
            plan(list, row_runs(runs, row), |_| n += 1);
            if n > MERGE_CHUNK {
                return false;
            }
            nodes += n;
        }
        // (as an insert, which wants more than one node free)
        if nodes > 0 && self.pool.free() <= nodes {
            return false;
        }
        for row in 0..ROWS {
            let r = row_runs(runs, row);
            if !r.is_empty() {
                self.write_row(row, r, devices);
            }
        }
        self.revision += 1;
        true
    }

    fn write_row(&mut self, row: usize, runs: &[Run], devices: &mut Devices) {
        let t = self.tick_pos();
        let song_mode = self.song_mode();
        let tr = &mut self.tracks[row + 1];
        let (was, _) = tr.state_at(&self.pool, t);
        let buf = &mut self.buf.0;
        buf.clear();
        // within the capacity: `write_bars` counted them
        plan(tr.events(&self.pool), runs, |e| buf.push(e));
        // tick 0 keeps its events, with the first bar's values
        if runs[0].start == 0 {
            for e in self.pool.list_mut(tr.list) {
                match (e.tick, e.ctrl as usize, runs[0].cell) {
                    (1.., ..) => break,
                    (_, ON, cell) => {
                        let on = e.value != 0;
                        if on != cell.is_some() {
                            e.value = cell.is_some() as u8;
                        }
                    }
                    (_, PATTERN, Some(p)) => e.value = p,
                    _ => {}
                }
            }
        }
        let mut k = 0;
        let gone = self.pool.retain(tr.list, tr.next, |e| {
            if e.ctrl > 1 || e.tick == 0 {
                return true;
            }
            while k < runs.len() && runs[k].end as i32 * BAR <= e.tick {
                k += 1;
            }
            k == runs.len() || e.tick < runs[k].start as i32 * BAR
        });
        tr.next -= gone;
        tr.flush(&mut self.pool, &mut self.buf);
        let now = tr.chase(&self.pool, t);
        if song_mode {
            let d = devices.device_mut(tr.device);
            for c in [ON, PATTERN] {
                if now[c] != 0xFF && now[c] != was[c] {
                    d.set_param(c as u8, now[c]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seq::TrackMut;
    use crate::song::Device;

    type Cells = Vec<Option<u8>>;

    fn run(row: u8, start: u16, end: u16, cell: Option<u8>) -> Run {
        Run {
            row,
            start,
            end,
            cell,
        }
    }

    /// A song in song mode with every pattern track's values at tick 0, and the 303s.
    struct Engine {
        seq: Sequencer,
        devices: Devices,
    }

    fn engine() -> Engine {
        let mut e = Engine {
            seq: Sequencer::default(),
            devices: Devices::implemented(None),
        };
        for i in 1..5 {
            let mut t = e.seq.track_mut(i);
            put(&mut t, 0, 0, 1);
            put(&mut t, 0, 1, 3);
            put(&mut t, 0, 2, 64);
        }
        e.seq.set_song_mode(1, &mut e.devices);
        e
    }

    fn put(t: &mut TrackMut<'_>, tick: i32, ctrl: u8, value: u8) {
        assert!(t.insert(tick, ctrl, value));
    }

    fn write(e: &mut Engine, runs: &[Run]) -> bool {
        e.seq.write_bars(runs, &mut e.devices)
    }

    /// The events of controllers 0 and 1 on track `i`.
    fn on_pattern(e: &Engine, i: usize) -> Vec<(i32, u8, u8)> {
        let mut v: Vec<_> = e
            .seq
            .events(i)
            .iter()
            .filter(|e| e.ctrl < 2)
            .map(|e| (e.tick, e.ctrl, e.value))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_range_is_written_and_the_state_after_it_comes_back() {
        let mut e = engine();
        assert!(write(&mut e, &[run(0, 4, 6, Some(9))]));
        let v = on_pattern(&e, 1);
        let b = BAR;
        assert_eq!(v, [(0, 0, 1), (0, 1, 3), (4 * b, 1, 9), (6 * b, 1, 3)]);
        // erased: the pattern number stays, only the switch is written
        assert!(write(&mut e, &[run(0, 5, 8, None)]));
        let v = on_pattern(&e, 1);
        assert_eq!(
            v,
            [
                (0, 0, 1),
                (0, 1, 3),
                (4 * b, 1, 9),
                (5 * b, 0, 0),
                (8 * b, 0, 1),
                (8 * b, 1, 3),
            ]
        );
        // the first bar, and to the last: no event past bar 999
        assert!(write(
            &mut e,
            &[run(0, 0, 1, None), run(0, 998, 999, Some(31))]
        ));
        let v = on_pattern(&e, 1);
        assert_eq!(v[..3], [(0, 0, 0), (0, 1, 3), (b, 0, 1)]);
        assert_eq!(v.last(), Some(&(998 * b, 1, 31)));
        let c = cells(e.seq.events(1));
        assert_eq!(
            (c[0], c[1], c[997], c[998]),
            (None, Some(3), Some(3), Some(31))
        );
        // the other rows and controllers as they were
        for i in 2..5 {
            assert_eq!(on_pattern(&e, i), [(0, 0, 1), (0, 1, 3)]);
        }
    }

    #[test]
    fn bad_runs_write_nothing() {
        let mut e = engine();
        let before = e.seq.events(1).to_vec();
        for bad in [
            vec![run(0, 4, 4, None)],
            vec![run(0, 4, 1000, None)],
            vec![run(4, 4, 5, None)],
            vec![run(0, 4, 5, Some(32))],
            vec![run(0, 4, 6, None), run(0, 5, 7, None)],
            vec![run(1, 4, 6, None), run(0, 5, 7, None)],
        ] {
            assert!(!write(&mut e, &bad), "{bad:?}");
        }
        assert_eq!(e.seq.events(1), before);
        assert!(write(
            &mut e,
            &[
                run(0, 4, 6, None),
                run(0, 6, 7, Some(1)),
                run(1, 0, 1, None)
            ]
        ));
    }

    /// A pool with too little room refuses the whole write.
    #[test]
    fn a_full_pool_refuses_the_write() {
        let mut e = engine();
        let mut c = 0;
        while e.seq.free_nodes() > 4 {
            let (tick, ctrl) = (24 + 24 * (c / 100), 4 + (c % 100) as u8);
            put(&mut e.seq.track_mut(0), tick, ctrl, 1);
            c += 1;
        }
        let two = [run(0, 4, 5, Some(9)), run(1, 4, 5, None)];
        assert!(!write(&mut e, &two));
        assert_eq!(on_pattern(&e, 1), [(0, 0, 1), (0, 1, 3)]);
        assert!(write(&mut e, &two[..1]));
        assert_eq!(on_pattern(&e, 1).len(), 4);
    }

    /// The position's values follow, and only controllers 0 and 1.
    #[test]
    fn the_section_follows_at_the_position() {
        let mut e = engine();
        e.seq.locate(5 * BAR + 100, &mut e.devices);
        let live = |e: &mut Engine| e.devices.device_mut(Device::Tb303_1).live().to_vec();
        // a knob moved by hand stays
        e.devices.device_mut(Device::Tb303_1).set_param(2, 99);
        let before = live(&mut e);
        assert!(write(&mut e, &[run(0, 5, 6, Some(20))]));
        let after = live(&mut e);
        assert_eq!((after[0], after[1]), (1, 20));
        assert_eq!(after[2..], before[2..]);
        assert!(write(&mut e, &[run(0, 0, 999, None)]));
        assert_eq!(live(&mut e)[0], 0);
    }

    /// Random writes on random tracks, off-bar events among them, against a list of bars; every
    /// event outside the ranges stays, but at the end of a range only what brings the state back.
    #[test]
    fn random_writes_match_a_list_of_bars() {
        let mut x = 7u32;
        let mut rnd = |n: u32| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (x >> 16) % n
        };
        for round in 0..300 {
            let mut e = engine();
            for _ in 0..rnd(60) {
                let i = 1 + rnd(4) as usize;
                let tick = match rnd(3) {
                    0 => 24 * rnd(40 * 32),
                    1 => 768 * rnd(999),
                    _ => 768 * rnd(40),
                };
                let ctrl = rnd(4) as u8;
                let tr = &mut e.seq.track_mut(i);
                tr.track.quant[..2].fill(1);
                put(tr, tick as i32, ctrl, rnd(2) as u8);
            }
            for _ in 0..4 {
                let old: Vec<_> = (1..5).map(|i| e.seq.events(i).to_vec()).collect();
                let mut want: Vec<Cells> = old.iter().map(|l| cells(l)).collect();
                let mut runs = vec![];
                for row in 0..4 {
                    let mut at = 0;
                    for _ in 0..rnd(5) {
                        let start = at + rnd(3) as u16 * rnd(8) as u16;
                        let end = (start + 1 + rnd(6) as u16).min(BARS);
                        let cell = (rnd(3) > 0).then_some(rnd(4) as u8);
                        runs.push(run(row, start, end, cell));
                        want[row as usize][start as usize..end as usize].fill(cell);
                        at = end;
                    }
                }
                assert!(write(&mut e, &runs));
                for (row, was) in old.iter().enumerate() {
                    let now = e.seq.events(row + 1);
                    assert!(now.windows(2).all(|w| w[0].tick <= w[1].tick));
                    assert_eq!(cells(now), want[row], "round {round}, {runs:?}");
                    let mine = |t: i32| {
                        runs.iter().any(|r| {
                            r.row as usize == row
                                && (r.start as i32 * BAR..r.end as i32 * BAR).contains(&t)
                        })
                    };
                    let outside = |l: &[Event]| -> Vec<Event> {
                        l.iter()
                            .filter(|e| e.ctrl > 1 || !mine(e.tick))
                            .copied()
                            .collect()
                    };
                    let (a, b) = (outside(was), outside(now));
                    assert!(a.iter().all(|e| b.contains(e)));
                    let ends = |t: i32| runs.iter().any(|r| r.end as i32 * BAR == t);
                    assert!(b.iter().all(|e| a.contains(e) || ends(e.tick)));
                    // nothing in a range repeats a value
                    let mut last = [0xFF; 2];
                    for e in now.iter().filter(|e| e.ctrl < 2) {
                        let same = last[e.ctrl as usize] == e.value;
                        assert!(!(same && mine(e.tick) && e.tick > 0), "{e:?}");
                        last[e.ctrl as usize] = e.value;
                    }
                }
            }
        }
    }
}
