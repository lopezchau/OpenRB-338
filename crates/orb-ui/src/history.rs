//! The history behind Edit > Undo and Redo (task-386, `docs/ui_spec.md` section 18): the
//! pattern edits, the writes to the song's tracks and the recording passes of the open song, in
//! the order they were made. [`crate::link::Link`] owns it, because everything that makes a step
//! goes through the link in that order.
//!
//! A pattern step holds the pattern before and after. A track step is only an id: its lists are
//! in the engine ([`orb_engine::seq::steps`]), which says later whether the step changed
//! anything ([`History::settle`]). Until then the step is *pending*. It can be undone and redone
//! all the same: the engine takes the commands in order, so the step is finished before its
//! swap, and the swap of a step that changed nothing does nothing. So the history works also
//! while no audio runs and the reports stay out (a web page before its first gesture, a stream
//! that stalled). Only while a recording goes on is nothing undone or redone.
//!
//! **A step that changed nothing leaves no trace**, whatever was done before its report. A new
//! step drops the undone ones, so each step keeps what it dropped ([`Entry::dropped`]) until it
//! is known to be real. When it turns out to be nothing (an empty track step, a drag back to its
//! start), it goes, and what it had dropped goes back to where it would be without it
//! ([`History::remove`]). Only then does the engine forget track steps.
//!
//! **Order.** A recording pass ends in the engine, sometimes by itself (the song end). It is
//! placed where the UI ended it, or, when the engine did, where the UI learns of it. The steps
//! made in between can only be pattern steps, which do not touch the tracks, so either order
//! gives the same song: a write to the tracks ends the pass on both sides first
//! ([`crate::link::Link::track_step`]).
//!
//! **Limits.** [`MAX_STEPS`] and [`MAX_TRACK_STEPS`], undone steps included; the oldest go first.
//! Steps not known to be real yet, and those they dropped, do not count, but the track steps are
//! never more than [`HARD_TRACK_STEPS`] together.

use orb_engine::seq::steps::Report;

/// The steps kept, undone ones included.
pub const MAX_STEPS: usize = 200;
/// The steps among them with track lists (the Initialize commands, recording passes): each
/// holds a pool of 100000 events of 8 bytes in the engine, 800 kB, so 51.2 MB in all.
pub const MAX_TRACK_STEPS: usize = 64;
/// The most track steps with the unreported ones and what they dropped. The engine holds
/// [`orb_engine::seq::steps::STEP_POOLS`] pools, the ones on their way back included.
pub const HARD_TRACK_STEPS: usize = 96;

/// The name of a recording pass's step.
pub const RECORDING: &str = "Recording";

/// One change of one pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternStep {
    pub row: usize,
    pub pattern: u8,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
    /// Duplicate's selection, the pattern before it and after it, which undo and redo select;
    /// `None` once the user selected a pattern ([`History::selected`]).
    pub select: Option<(u8, u8)>,
}

/// What a step changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Pattern(PatternStep),
    /// The song's tracks: the id of the engine's step.
    Tracks(u32),
}

/// One step, named after its command ("Paste Pattern").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub what: &'static str,
    pub change: Change,
}

impl Step {
    fn tracks(&self) -> Option<u32> {
        match self.change {
            Change::Tracks(id) => Some(id),
            Change::Pattern(_) => None,
        }
    }
}

/// A step in the history.
#[derive(Debug)]
struct Entry {
    step: Step,
    /// Steps are numbered in the order they were made.
    seq: u64,
    /// The step is known to change something.
    real: bool,
    /// The undone steps this one dropped, the next to redo last; none once it is real.
    dropped: Vec<Entry>,
}

impl Entry {
    /// Every track step in `list` and in what its steps dropped.
    fn each_track(list: &[Entry], f: &mut impl FnMut(u32)) {
        for e in list {
            if let Some(id) = e.step.tracks() {
                f(id);
            }
            Entry::each_track(&e.dropped, f);
        }
    }

    /// Runs `f` on every entry of `list` and of what they dropped.
    fn each(list: &mut [Entry], f: &mut impl FnMut(&mut Entry)) {
        for e in list {
            f(e);
            Entry::each(&mut e.dropped, f);
        }
    }

    /// Takes the entry `hit` picks out of `list`, or of what its steps dropped.
    fn take(list: &mut Vec<Entry>, hit: &impl Fn(&Entry) -> bool) -> Option<Entry> {
        if let Some(i) = list.iter().position(hit) {
            return Some(list.remove(i));
        }
        list.iter_mut()
            .find_map(|e| Entry::take(&mut e.dropped, hit))
    }
}

/// The history of the open song.
#[derive(Debug, Default)]
pub struct History {
    /// The steps done, the latest last.
    undo: Vec<Entry>,
    /// The steps undone, the next to redo last.
    redo: Vec<Entry>,
    /// The number of the last step made.
    seq: u64,
    /// The last step is a pattern step that the same gesture can go on with.
    open: bool,
    /// The track steps the engine has not reported yet.
    pending: Vec<u32>,
    /// The recording pass going on.
    pass: Option<u32>,
    last_id: u32,
    /// The track steps let go of, for the engine to forget.
    forget: Vec<u32>,
}

impl History {
    /// Whether a recording goes on.
    pub fn recording(&self) -> bool {
        self.pass.is_some()
    }

    /// The step an undo takes back; `None` when there is none or a recording goes on.
    pub fn undo_name(&self) -> Option<&'static str> {
        self.undo
            .last()
            .filter(|_| !self.recording())
            .map(|e| e.step.what)
    }

    /// The step a redo makes again.
    pub fn redo_name(&self) -> Option<&'static str> {
        self.redo
            .last()
            .filter(|_| !self.recording())
            .map(|e| e.step.what)
    }

    /// The numbers of steps to undo and to redo.
    pub fn len(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    /// The numbers of the steps to undo and to redo next (the steps are numbered as they are
    /// made).
    pub fn tops(&self) -> (Option<u64>, Option<u64>) {
        let top = |l: &[Entry]| l.last().map(|e| e.seq);
        (top(&self.undo), top(&self.redo))
    }

    /// Nothing to undo and nothing to redo.
    pub fn is_empty(&self) -> bool {
        self.undo.is_empty() && self.redo.is_empty()
    }

    // ---- the steps ----------------------------------------------------------------------

    /// A pattern was changed. `extend`: by the gesture that made the last step, whose step then
    /// covers this change too. A change that leaves the pattern as it was makes no step, and a
    /// gesture that ends where it began takes its step back.
    pub fn pattern(&mut self, what: &'static str, p: PatternStep, extend: bool) {
        if extend
            && self.open
            && let Some(Entry {
                step:
                    Step {
                        change: Change::Pattern(last),
                        ..
                    },
                seq,
                ..
            }) = self.undo.last_mut()
            && (last.row, last.pattern) == (p.row, p.pattern)
        {
            last.after = p.after;
            if last.after == last.before {
                let seq = *seq;
                self.open = false;
                self.remove(|e| e.seq == seq);
            }
            return;
        }
        if p.before == p.after && p.select.is_none() {
            // the rest of this gesture is a step of its own, not the last step's
            self.close();
            return;
        }
        self.push(what, Change::Pattern(p));
        self.open = true;
    }

    /// A write to the tracks: the id of its step.
    pub fn tracks(&mut self, what: &'static str) -> u32 {
        let id = self.new_id();
        self.push_tracks(what, id);
        id
    }

    /// Record goes on: the id of the pass's step.
    pub fn start_pass(&mut self) -> u32 {
        let id = self.new_id();
        self.pass = Some(id);
        id
    }

    /// Record goes off, or a write to the tracks ends the pass; nothing when none goes on.
    /// Whether one did.
    pub fn end_pass(&mut self) -> bool {
        let Some(id) = self.pass.take() else {
            return false;
        };
        self.push_tracks(RECORDING, id);
        true
    }

    /// Takes the engine's report ([`orb_player::Snapshot::steps`]): the finished steps that
    /// changed nothing go. A step the report is too new to tell of counts as one that changed
    /// something: at worst its undo does nothing.
    pub fn settle(&mut self, report: &Report) {
        for id in std::mem::take(&mut self.pending) {
            if id > report.done {
                self.pending.push(id);
            } else if report.changed(id).unwrap_or(true) {
                self.confirm(|e| e.step.tracks() == Some(id));
            } else {
                self.remove(|e| e.step.tracks() == Some(id));
            }
        }
        if let Some(id) = self.pass.filter(|&id| id <= report.done) {
            // the engine ended the recording (the song end)
            self.pass = None;
            if report.changed(id).unwrap_or(true) {
                self.push(RECORDING, Change::Tracks(id));
                self.confirm(|e| e.step.tracks() == Some(id));
            }
        }
    }

    /// The user selected a pattern: a Duplicate's undo and redo leave the selection alone.
    pub fn selected(&mut self) {
        for l in [&mut self.undo, &mut self.redo] {
            Entry::each(l, &mut |e| {
                if let Change::Pattern(p) = &mut e.step.change {
                    p.select = None;
                }
            });
        }
    }

    // ---- undo and redo ------------------------------------------------------------------

    /// The step to take back, which can then be redone.
    pub fn undo(&mut self) -> Option<Step> {
        self.undo_name()?;
        self.close();
        let e = self.undo.pop()?;
        let s = e.step.clone();
        self.redo.push(e);
        Some(s)
    }

    /// The step to make again, which can then be undone.
    pub fn redo(&mut self) -> Option<Step> {
        self.redo_name()?;
        self.close();
        let e = self.redo.pop()?;
        let s = e.step.clone();
        self.undo.push(e);
        Some(s)
    }

    /// Another song: nothing to undo or redo. The ids go on.
    pub fn clear(&mut self) {
        for l in [
            std::mem::take(&mut self.undo),
            std::mem::take(&mut self.redo),
        ] {
            self.let_go(&l);
        }
        self.pending.clear();
        self.pass = None;
        self.open = false;
    }

    /// The engine was built again with the song as it is (the web's audio restart), without its
    /// track steps: they go, and with them the steps that can only be reached through one.
    pub fn tracks_lost(&mut self) {
        for list in [&mut self.undo, &mut self.redo] {
            if let Some(i) = list.iter().rposition(|e| e.step.tracks().is_some()) {
                list.drain(..=i);
            }
            for e in list {
                e.dropped.clear();
            }
        }
        self.forget.clear();
        self.pending.clear();
        self.pass = None;
        self.open = false;
    }

    /// The track steps the engine is to forget, once.
    pub fn take_forget(&mut self) -> Vec<u32> {
        let f = std::mem::take(&mut self.forget);
        self.pending.retain(|id| !f.contains(id));
        f
    }

    // ---- inside -------------------------------------------------------------------------

    fn new_id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }

    fn push_tracks(&mut self, what: &'static str, id: u32) {
        self.pending.push(id);
        self.push(what, Change::Tracks(id));
    }

    fn push(&mut self, what: &'static str, change: Change) {
        self.close();
        self.seq += 1;
        self.undo.push(Entry {
            step: Step { what, change },
            seq: self.seq,
            real: false,
            dropped: std::mem::take(&mut self.redo),
        });
        self.limit();
    }

    /// The gesture of the last step is over: the step is real.
    fn close(&mut self) {
        if std::mem::take(&mut self.open)
            && let Some(seq) = self.undo.last().map(|e| e.seq)
        {
            self.confirm(|e| e.seq == seq);
        }
    }

    /// The step `hit` picks changed something: what it dropped is gone.
    fn confirm(&mut self, hit: impl Fn(&Entry) -> bool) {
        let mut gone = Vec::new();
        for l in [&mut self.undo, &mut self.redo] {
            Entry::each(l, &mut |e| {
                if hit(e) {
                    e.real = true;
                    gone.append(&mut e.dropped);
                }
            });
        }
        self.let_go(&gone);
        self.limit();
    }

    /// The step `hit` picks changed nothing: it goes, from wherever it is by now, and the undone
    /// steps it dropped go where they would be without it. That is the bottom of the steps to
    /// redo, or, when a step was made after it, what that one dropped: gone if it is real.
    fn remove(&mut self, hit: impl Fn(&Entry) -> bool) {
        let Some(e) =
            Entry::take(&mut self.undo, &hit).or_else(|| Entry::take(&mut self.redo, &hit))
        else {
            return;
        };
        let mut next = u64::MAX;
        for l in [&mut self.undo, &mut self.redo] {
            Entry::each(l, &mut |o| {
                if o.seq > e.seq {
                    next = next.min(o.seq);
                }
            });
        }
        let mut dropped = Some(e.dropped);
        if next == u64::MAX {
            self.redo.splice(0..0, dropped.take().unwrap_or_default());
        }
        for l in [&mut self.undo, &mut self.redo] {
            Entry::each(l, &mut |o| {
                if o.seq == next
                    && !o.real
                    && let Some(d) = dropped.take()
                {
                    o.dropped.splice(0..0, d);
                }
            });
        }
        self.let_go(&dropped.unwrap_or_default());
        self.limit();
    }

    /// The engine is to forget the track steps in `list`.
    fn let_go(&mut self, list: &[Entry]) {
        Entry::each_track(list, &mut |id| self.forget.push(id));
    }

    /// Drops the oldest steps past the limits.
    fn limit(&mut self) {
        loop {
            let real = || self.undo.iter().chain(&self.redo).filter(|e| e.real);
            let mut tracks = 0;
            Entry::each_track(&self.undo, &mut |_| tracks += 1);
            Entry::each_track(&self.redo, &mut |_| tracks += 1);
            let over = real().count() > MAX_STEPS
                || real().filter(|e| e.step.tracks().is_some()).count() > MAX_TRACK_STEPS;
            if !over && tracks <= HARD_TRACK_STEPS {
                return;
            }
            // what a step dropped goes before the step does, when it is the oldest
            let oldest = |e: &Entry| e.dropped.iter().map(|d| d.seq).min().unwrap_or(u64::MAX);
            let first = self.undo.first().map_or(u64::MAX, |e| e.seq);
            let gone = match self.undo.iter_mut().min_by_key(|e| oldest(e)) {
                Some(e) if !over && oldest(e) < first => std::mem::take(&mut e.dropped),
                Some(_) => vec![self.undo.remove(0)],
                None => return,
            };
            self.let_go(&gone);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pattern: u8, before: u8, after: u8) -> PatternStep {
        PatternStep {
            row: 0,
            pattern,
            before: vec![before],
            after: vec![after],
            select: None,
        }
    }

    /// The report up to `done` with the steps `ids` kept.
    fn report(done: u32, ids: &[u32]) -> Report {
        let kept = ids.iter().fold(0, |k, id| k | 1 << (done - id));
        Report { done, kept }
    }

    /// A gesture is one step; back at its start it is none and the undone steps are back.
    #[test]
    fn a_gesture_is_one_step() {
        let mut h = History::default();
        h.pattern("a", p(0, 0, 1), false);
        h.pattern("b", p(0, 1, 2), false);
        assert_eq!(h.undo().unwrap().what, "b");
        assert_eq!(h.redo_name(), Some("b"));
        h.pattern("c", p(0, 1, 5), true);
        assert_eq!((h.len(), h.redo_name()), ((2, 0), None), "not a's gesture");
        h.pattern("c", p(0, 5, 6), true);
        assert_eq!(h.len(), (2, 0));
        h.pattern("c", p(0, 6, 1), true);
        assert_eq!((h.undo_name(), h.redo_name()), (Some("a"), Some("b")));
        // the gesture goes on: a step of its own again
        h.pattern("c", p(0, 1, 7), true);
        assert_eq!(h.undo_name(), Some("c"));
        let s = h.undo().unwrap();
        assert_eq!(s.change, Change::Pattern(p(0, 1, 7)));
        // a change of nothing keeps the steps to redo
        h.pattern("d", p(0, 1, 1), false);
        assert_eq!(h.redo_name(), Some("c"));
        // a gesture whose first write changes nothing does not join the step before it
        h.pattern("e", p(0, 1, 8), false);
        h.pattern("f", p(0, 8, 8), false);
        h.pattern("f", p(0, 8, 9), true);
        h.pattern("f", p(0, 9, 10), true);
        assert_eq!(h.undo().unwrap().change, Change::Pattern(p(0, 8, 10)));
        assert_eq!(h.undo_name(), Some("e"));
    }

    /// Nothing is undone while a recording goes on or is not reported; an empty one leaves no
    /// step and keeps the steps to redo.
    #[test]
    fn a_pass_settles() {
        let mut h = History::default();
        h.pattern("a", p(0, 0, 1), false);
        h.pattern("b", p(0, 1, 2), false);
        h.undo();
        let id = h.start_pass();
        assert_eq!((h.undo_name(), h.redo_name()), (None, None));
        assert!(h.undo().is_none() && h.redo().is_none());
        assert!(h.end_pass());
        assert_eq!(h.undo_name(), Some(RECORDING), "not reported yet");
        h.settle(&report(id, &[]));
        assert_eq!((h.undo_name(), h.redo_name()), (Some("a"), Some("b")));
        // a kept one drops them
        let id = h.start_pass();
        h.end_pass();
        h.settle(&report(id, &[id]));
        assert_eq!((h.undo_name(), h.redo_name()), (Some(RECORDING), None));
        // the engine ends one by itself, after an edit made meanwhile
        let id = h.start_pass();
        h.pattern("c", p(0, 1, 3), false);
        h.settle(&report(id, &[id, id - 1]));
        assert!(!h.end_pass(), "the late record off");
        assert_eq!(h.undo_name(), Some(RECORDING));
        h.undo();
        assert_eq!(h.undo_name(), Some("c"));
    }

    /// A write during a recording stands between the two halves of it, whichever is empty.
    #[test]
    fn a_write_splits_a_pass() {
        for (keep, names) in [
            (vec![1, 2, 3], vec![RECORDING, "init", RECORDING]),
            (vec![2, 3], vec![RECORDING, "init"]),
            (vec![1, 2], vec!["init", RECORDING]),
        ] {
            let mut h = History::default();
            h.start_pass();
            h.end_pass();
            assert_eq!(h.tracks("init"), 2);
            h.start_pass();
            h.settle(&report(
                2,
                &keep[..keep.iter().filter(|&&k| k <= 2).count()],
            ));
            assert_eq!(h.undo_name(), None);
            h.end_pass();
            h.settle(&report(3, &keep));
            let got: Vec<_> = std::iter::from_fn(|| h.undo().map(|s| s.what)).collect();
            assert_eq!(got, names);
        }
    }

    #[test]
    fn the_limits_drop_the_oldest_steps() {
        let mut h = History::default();
        for i in 0..MAX_STEPS + 5 {
            h.pattern("a", p(0, i as u8, i as u8 + 1), false);
        }
        h.close();
        assert_eq!(h.len(), (MAX_STEPS, 0));
        let mut h = History::default();
        h.pattern("first", p(0, 0, 1), false);
        for _ in 0..MAX_TRACK_STEPS + 1 {
            let id = h.tracks("t");
            h.settle(&report(id, &[id]));
        }
        assert_eq!(h.len(), (MAX_TRACK_STEPS, 0));
        assert_eq!(
            h.take_forget(),
            [1],
            "the first track step, after \"first\""
        );
        // undone steps count, and a new step lets go of them
        for _ in 0..MAX_TRACK_STEPS {
            h.undo();
        }
        let id = h.tracks("t");
        h.settle(&report(id, &[id]));
        assert_eq!(h.len(), (1, 0));
        assert_eq!(h.take_forget().len(), MAX_TRACK_STEPS);
    }

    /// Clearing lets go of every track step, the recording that still goes on too.
    #[test]
    fn a_clear_forgets_the_track_steps() {
        let mut h = History::default();
        let a = h.tracks("t");
        h.settle(&report(a, &[a]));
        let b = h.tracks("t");
        h.settle(&report(b, &[b, a]));
        h.undo();
        h.start_pass();
        h.clear();
        assert!(h.is_empty() && !h.recording());
        let mut f = h.take_forget();
        f.sort();
        assert_eq!(f, [a, b]);
    }

    /// Without reports (no audio runs) the steps are undone and redone all the same, however
    /// many; the reports then take out the empty ones, wherever they are.
    #[test]
    fn unreported_steps_can_be_undone() {
        let mut h = History::default();
        h.pattern("a", p(0, 0, 1), false);
        let ids: Vec<u32> = (0..40).map(|_| h.tracks("t")).collect();
        for _ in 0..41 {
            assert!(h.undo().is_some());
        }
        assert_eq!(h.len(), (0, 41));
        for _ in 0..21 {
            h.redo();
        }
        assert_eq!(h.len(), (21, 20));
        // every other one changed nothing
        let odd: Vec<u32> = ids.iter().copied().filter(|i| i % 2 == 1).collect();
        h.settle(&report(ids[39], &odd));
        assert_eq!(h.len(), (11, 10));
        assert!(h.take_forget().is_empty());
        // a report that no longer reaches a step leaves it, a recording as any other, and it
        // is not waited for any more
        let old = h.tracks("t");
        let none = |id| Report {
            done: id + 200,
            kept: 0,
        };
        h.settle(&none(old));
        assert_eq!(h.len(), (12, 0));
        assert!(h.pending.is_empty());
        let old = h.start_pass();
        h.settle(&none(old));
        assert_eq!((h.len(), h.undo_name()), ((13, 0), Some(RECORDING)));
    }

    /// The review's case: an undone step, an empty one, and an undo before its report.
    #[test]
    fn an_empty_step_undone_before_its_report_leaves_no_trace() {
        let mut h = History::default();
        h.pattern("a", p(0, 0, 1), false);
        h.pattern("b", p(0, 1, 2), false);
        h.undo();
        let first = h.tracks("t");
        h.undo();
        h.undo();
        let second = h.tracks("t");
        assert_eq!(h.len(), (1, 0));
        h.settle(&report(second, &[]));
        assert_eq!((h.undo_name(), h.redo_name()), (None, Some("a")));
        h.redo();
        assert_eq!(h.redo_name(), Some("b"));
        assert_eq!(second, first + 1);
        assert!(h.take_forget().is_empty());
    }

    /// The engine's side of the track steps, as `orb_engine::seq::steps` does it, on a song
    /// whose tracks are one number.
    #[derive(Default)]
    struct Engine {
        tracks: u32,
        /// The value a step's undo or redo brings.
        steps: std::collections::HashMap<u32, u32>,
        report: Report,
        queue: std::collections::VecDeque<Cmd>,
    }

    enum Cmd {
        /// A step that sets the tracks to the value.
        Write(u32, u32),
        Swap(u32),
        Forget(u32),
    }

    impl Engine {
        /// Runs the first `n` commands waiting.
        fn run(&mut self, n: usize) {
            for c in self.queue.drain(..n) {
                match c {
                    Cmd::Write(id, v) => {
                        let changed = v != self.tracks;
                        if changed {
                            self.steps.insert(id, self.tracks);
                        }
                        self.tracks = v;
                        self.report.kept = self.report.kept << 1 | u128::from(changed);
                        self.report.done = id;
                    }
                    Cmd::Swap(id) => {
                        if let Some(v) = self.steps.get_mut(&id) {
                            std::mem::swap(v, &mut self.tracks);
                        }
                    }
                    Cmd::Forget(id) => {
                        self.steps.remove(&id);
                    }
                }
            }
        }
    }

    #[derive(Default)]
    struct Song {
        h: History,
        e: Engine,
        patterns: [u8; 2],
    }

    impl Song {
        fn forget(&mut self) {
            let f = self.h.take_forget();
            self.e.queue.extend(f.into_iter().map(Cmd::Forget));
        }

        fn apply(&mut self, s: Option<Step>, back: bool) {
            match s.expect("a step").change {
                Change::Tracks(id) => self.e.queue.push_back(Cmd::Swap(id)),
                Change::Pattern(s) => {
                    let v = &mut self.patterns[s.pattern as usize];
                    let (from, to) = if back {
                        (&s.after, &s.before)
                    } else {
                        (&s.before, &s.after)
                    };
                    assert_eq!(*v, from[0], "the pattern the step left");
                    *v = to[0];
                }
            }
        }

        /// One edit: 0 a track write, 1 a pattern, 2 the same gesture going on, 3 a recording,
        /// 4 a recording with a write in it.
        fn edit(&mut self, op: u32, v: u32) {
            let write = |s: &mut Song, v: u32| {
                let id = s.h.tracks("write");
                s.e.queue.push_back(Cmd::Write(id, v));
            };
            let pass = |s: &mut Song, v: u32| {
                let id = s.h.start_pass();
                s.e.queue.push_back(Cmd::Write(id, v));
                s.h.end_pass();
            };
            match op {
                0 => write(self, v),
                1 | 2 => {
                    let i = (v & 1) as usize;
                    let to = (v >> 1) as u8;
                    self.h
                        .pattern("pattern", p(i as u8, self.patterns[i], to), op == 2);
                    self.patterns[i] = to;
                }
                3 => pass(self, v),
                _ => {
                    pass(self, v);
                    write(self, v / 2);
                    pass(self, v);
                }
            }
            self.forget();
        }

        /// The engine runs `n` commands and reports.
        fn report(&mut self, n: usize) {
            self.e.run(n);
            self.h.settle(&self.e.report.clone());
            self.forget();
        }
    }

    /// Random edits, undos and redos with late reports give, once all is reported, the history
    /// and the song of the same sequence with every report at once. There, an undo or redo of
    /// a step that changed nothing is none.
    #[test]
    fn late_reports_give_the_history_of_immediate_ones() {
        let (mut undone_empty, mut redos) = (0, 0);
        for seed in 1..=4000u32 {
            let mut x = seed.wrapping_mul(0x9E37_79B9) | 1;
            let mut rnd = |n: u32| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x % n
            };
            let (mut late, mut now) = (Song::default(), Song::default());
            // some sequences are reported often, some hardly ever
            let every = [2, 6, 30, 1000][(seed % 4) as usize];
            for i in 0..80 {
                let op = rnd(13);
                match op {
                    0..=4 => {
                        let v = rnd(4);
                        late.edit(op, v);
                        now.edit(op, v);
                    }
                    5..=8 if late.h.tops().0.is_some() => {
                        let top = late.h.tops().0;
                        let s = late.h.undo();
                        late.apply(s, true);
                        if now.h.tops().0 == top {
                            let s = now.h.undo();
                            now.apply(s, true);
                        } else {
                            undone_empty += 1;
                        }
                    }
                    9..=12 if late.h.tops().1.is_some() => {
                        let top = late.h.tops().1;
                        let s = late.h.redo();
                        late.apply(s, false);
                        if now.h.tops().1 == top {
                            let s = now.h.redo();
                            now.apply(s, false);
                            redos += 1;
                        }
                    }
                    _ => {}
                }
                now.report(now.e.queue.len());
                now.e.run(now.e.queue.len());
                if rnd(every) == 0 {
                    let n = rnd(late.e.queue.len() as u32 + 1);
                    late.report(n as usize);
                }
                if i % 27 == 26 || i == 79 {
                    late.report(late.e.queue.len());
                    late.e.run(late.e.queue.len());
                    let seqs = |h: &History| {
                        let l = |l: &[Entry]| l.iter().map(|e| e.seq).collect::<Vec<_>>();
                        (l(&h.undo), l(&h.redo))
                    };
                    assert_eq!(seqs(&late.h), seqs(&now.h), "seed {seed}, op {i}");
                    assert_eq!(late.e.tracks, now.e.tracks, "seed {seed}, op {i}");
                    assert_eq!(late.patterns, now.patterns, "seed {seed}, op {i}");
                    assert_eq!(late.e.steps, now.e.steps, "seed {seed}, op {i}");
                }
            }
        }
        assert!(
            undone_empty > 1000 && redos > 1000,
            "{undone_empty} {redos}"
        );
    }

    /// However many steps are not reported, the engine is asked for a bounded number of pools.
    #[test]
    fn unreported_steps_are_bounded() {
        let mut h = History::default();
        let mut held = std::collections::BTreeSet::new();
        for i in 0..1000 {
            held.insert(h.tracks("t"));
            if i % 3 == 0 {
                h.undo();
            }
            for id in h.take_forget() {
                assert!(held.remove(&id), "forgotten once");
            }
            assert!(held.len() <= HARD_TRACK_STEPS);
        }
        assert!(h.pending.len() <= HARD_TRACK_STEPS);
    }

    /// After an audio restart the steps this side of the nearest track step stay.
    #[test]
    fn lost_tracks_leave_the_pattern_steps_after_them() {
        let mut h = History::default();
        h.pattern("a", p(0, 0, 1), false);
        let id = h.tracks("t");
        h.settle(&report(id, &[id]));
        for (w, b) in [("b", 1), ("c", 2), ("d", 3)] {
            h.pattern(w, p(0, b, b + 1), false);
        }
        let id = h.tracks("u");
        h.settle(&report(id, &[id, 1]));
        for _ in 0..3 {
            h.undo();
        }
        h.tracks_lost();
        assert_eq!(h.len(), (1, 2));
        assert_eq!((h.undo_name(), h.redo_name()), (Some("b"), Some("c")));
    }

    #[test]
    fn a_selection_ends_the_duplicates_selections() {
        let mut h = History::default();
        let mut d = p(1, 0, 1);
        d.select = Some((0, 1));
        h.pattern("Duplicate Pattern", d.clone(), false);
        assert_eq!(h.undo().unwrap().change, Change::Pattern(d));
        h.selected();
        assert_eq!(h.redo().unwrap().change, Change::Pattern(p(1, 0, 1)));
    }
}
