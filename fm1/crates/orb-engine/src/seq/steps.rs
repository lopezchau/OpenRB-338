//! orb's own, not the original's (which has no undo): the steps of the UI's Undo and Redo that
//! change the track events (task-386, `docs/ui_spec.md` section 18).
//!
//! A step is an id and a [`Pool`]. The UI thread makes the pool, with its whole capacity, so
//! nothing here allocates; the pool takes the track lists as they were before the change.
//! Undo and redo are the same act, [`Sequencer::swap_step`]: the song's lists and the step's
//! change places, so after an undo the step holds the lists from after the change. The UI undoes
//! the last step and redoes the first undone one, so the lists it gets are always, node for
//! node, those it left (a stop's prune in between included).
//!
//! What makes a step:
//! - **a write**: [`Sequencer::begin_step`], the change (Edit's Initialize commands, any other
//!   write of the UI's to the tracks), [`Sequencer::end_step`];
//! - **a recording pass**: from [`Sequencer::begin_pass`] with record on in song mode to the record
//!   off, which every way out of recording goes through ([`Sequencer::set_record`]; the song end
//!   calls it too). All the merges in between, one per loop round and the last one at record off,
//!   are in it.
//!
//! A write during a pass ends the pass before the write, so two steps never overlap: the UI
//! begins another pass after the write.
//!
//! Each step is reported once, in the order of the ids, which only go up ([`Report`]). A step
//! that changed nothing is not kept, and a swap of it does nothing. Pools let go of wait in
//! [`Steps::spent`] for the caller to take to the UI thread ([`Sequencer::take_spent`]).

#[allow(unused_imports)]
use alloc::{boxed::Box, format, string::{String, ToString}, vec, vec::Vec};
use super::{Event, Pool, Sequencer, TRACKS};
use crate::frame::Devices;

/// The pools a sequencer holds at most, the ones waiting in [`Sequencer::take_spent`]
/// included. [`Sequencer::step_room`] says whether one more fits.
pub const STEP_POOLS: usize = 128;

/// What became of the last steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The id of the last step finished, 0 before any. The ids go up, so every step up to it is
    /// finished.
    pub done: u32,
    /// Bit `i`: step `done - i` changed the tracks and is kept.
    pub kept: u128,
}

impl Report {
    /// Whether step `id` changed the tracks: `None` when it is not finished, or so long ago
    /// that the report no longer tells.
    pub fn changed(&self, id: u32) -> Option<bool> {
        let back = self.done.checked_sub(id)?;
        Some(self.kept.checked_shr(back)? & 1 != 0)
    }

    pub(super) fn add(&mut self, id: u32, changed: bool) {
        let up = id.saturating_sub(self.done);
        self.kept = self.kept.checked_shl(up).unwrap_or(0) | u128::from(changed);
        self.done = id;
    }
}

/// A step as the UI thread sends it: its id (not 0, above every id before it) and an empty
/// pool for the lists.
#[derive(Debug)]
pub struct TrackStep {
    pub id: u32,
    pub pool: Box<Pool>,
}

impl TrackStep {
    /// Step `id` with a new pool ([`Pool::new`] allocates: not in the audio callback).
    pub fn new(id: u32) -> Self {
        TrackStep {
            id,
            pool: Box::new(Pool::new()),
        }
    }
}

/// The steps of one song.
#[derive(Debug)]
pub(super) struct Steps {
    /// The kept steps, undone ones included, in no order of meaning.
    kept: Vec<TrackStep>,
    /// The recording pass going on.
    pass: Option<TrackStep>,
    /// The write going on.
    write: Option<TrackStep>,
    /// Steps let go of, whose pools the UI thread drops.
    spent: Vec<TrackStep>,
    report: Report,
}

impl Default for Steps {
    fn default() -> Self {
        Steps {
            kept: Vec::with_capacity(STEP_POOLS),
            pass: None,
            write: None,
            spent: Vec::with_capacity(STEP_POOLS),
            report: Report::default(),
        }
    }
}

impl Clone for Steps {
    /// A copy of a song has no steps.
    fn clone(&self) -> Self {
        Steps::default()
    }
}

impl PartialEq for Steps {
    /// Not the song's state.
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Steps {
    fn held(&self) -> usize {
        self.kept.len()
            + self.spent.len()
            + usize::from(self.pass.is_some())
            + usize::from(self.write.is_some())
    }

    /// Reports `s`, kept or not.
    fn finish(&mut self, s: TrackStep, changed: bool) {
        self.report.add(s.id, changed);
        if changed {
            // within the capacity: `Sequencer::step_room`
            self.kept.push(s);
        } else {
            self.spent.push(s);
        }
    }
}

/// The events of `list` that a stop's prune keeps ([`super::Track::prune`]).
fn pruned(list: &[Event]) -> impl Iterator<Item = &Event> {
    let mut last = [0xFFu8; 128];
    list.iter().filter(move |e| {
        let c = e.ctrl as usize & 127;
        let keep = e.value != last[c] || e.tick == 0;
        last[c] = e.value;
        keep
    })
}

impl Sequencer {
    /// Whether one more step's pool fits. The callback takes a [`TrackStep`] only then.
    pub fn step_room(&self) -> bool {
        self.steps.held() < STEP_POOLS
    }

    /// What became of the last steps.
    pub fn steps_report(&self) -> Report {
        self.steps.report
    }

    /// Before a write to the tracks: ends a recording pass, then `s` takes the track lists.
    /// [`Sequencer::end_step`] follows the write.
    pub fn begin_step(&mut self, mut s: TrackStep) {
        self.end_pass();
        s.pool.copy_tracks_from(&self.pool);
        self.steps.write = Some(s);
    }

    /// After the write: the step is kept when a track differs.
    pub fn end_step(&mut self) {
        if let Some(s) = self.steps.write.take() {
            let changed = (0..TRACKS).any(|i| s.pool[i] != self.pool[i]);
            self.steps.finish(s, changed);
        }
    }

    /// The recording from here to the record off is step `s` (a pass going on ends first).
    /// While nothing records (record is off, or pattern mode) the step ends at once, empty.
    pub fn begin_pass(&mut self, mut s: TrackStep) {
        self.end_pass();
        if self.song_mode() && self.globals.byte2 != 0 {
            s.pool.copy_tracks_from(&self.pool);
            self.steps.pass = Some(s);
        } else {
            self.steps.finish(s, false);
        }
    }

    /// The recording pass ends. It is kept when the tracks differ in more than events that
    /// repeat their controller's value, which change nothing and which the next stop removes.
    pub(super) fn end_pass(&mut self) {
        if let Some(s) = self.steps.pass.take() {
            let changed = (0..TRACKS).any(|i| !pruned(&s.pool[i]).eq(pruned(&self.pool[i])));
            self.steps.finish(s, changed);
        }
    }

    /// Undoes or redoes step `id`: its lists and the song's change places. In song mode every
    /// controller whose value at the position differs between the two is applied, so a knob
    /// moved by hand and not recorded stays. False, and nothing done, for an unknown step or
    /// while record is on.
    pub fn swap_step(&mut self, id: u32, devices: &mut Devices) -> bool {
        if self.globals.byte2 != 0 {
            return false;
        }
        let Some(s) = self.steps.kept.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        core::mem::swap(&mut self.pool, &mut *s.pool);
        let t = super::trunc(self.pos);
        let song_mode = self.globals.song_mode != 0;
        for tr in &mut self.tracks {
            let (was, _) = tr.state_at(&s.pool, t);
            let now = tr.chase(&self.pool, t);
            if song_mode {
                let d = devices.device_mut(tr.device);
                for (c, (&v, &w)) in now.iter().zip(&was).enumerate() {
                    if v != 0xFF && v != w {
                        d.set_param(c as u8, v);
                    }
                }
            }
        }
        self.revision += 1;
        true
    }

    /// Lets go of step `id` (it left the UI's history); nothing for an unknown one.
    pub fn forget_step(&mut self, id: u32) {
        if let Some(i) = self.steps.kept.iter().position(|s| s.id == id) {
            let s = self.steps.kept.swap_remove(i);
            self.steps.spent.push(s);
        }
    }

    /// A pool let go of, for the UI thread to drop.
    pub fn take_spent(&mut self) -> Option<Box<Pool>> {
        self.steps.spent.pop().map(|s| s.pool)
    }

    /// The steps held, for tests.
    pub fn steps_held(&self) -> usize {
        self.steps.kept.len()
    }
}
