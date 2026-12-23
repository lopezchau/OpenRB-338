//! Comparing a render with its reference: the first differing sample, located in time and in
//! bars, for the corpus golden test (`tests/corpus_golden.rs`) and `orb compare`.
//!
//! The pass criterion is a byte-exact WAV (task-013): the whole file, header included. Both
//! sides here are interleaved int16 stereo, so the header can only differ in the frame count,
//! which [`Difference::Length`] reports.

#[allow(unused_imports)]
use alloc::{boxed::Box, format, string::{String, ToString}, vec, vec::Vec};
use crate::frame::export::ExportRange;
use crate::song::TICKS_PER_BAR;

/// The output sample rate.
pub const RATE: u32 = 44100;

/// The first place where a render and its reference differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difference {
    /// The first differing sample: its frame, its channel (0 left, 1 right) and both values.
    Sample {
        frame: usize,
        channel: usize,
        got: i16,
        want: i16,
    },
    /// Every common sample is equal, but the frame counts differ.
    Length { got: usize, want: usize },
}

/// The first difference of `got` and `want` (interleaved stereo), or `None` when they are equal.
pub fn first_difference(got: &[i16], want: &[i16]) -> Option<Difference> {
    if let Some(i) = got.iter().zip(want).position(|(a, b)| a != b) {
        return Some(Difference::Sample {
            frame: i / 2,
            channel: i % 2,
            got: got[i],
            want: want[i],
        });
    }
    (got.len() != want.len()).then_some(Difference::Length {
        got: got.len() / 2,
        want: want.len() / 2,
    })
}

/// The time of `frame` from the start of the export, in seconds.
pub fn seconds(frame: usize) -> f64 {
    frame as f64 / RATE as f64
}

/// The song position of `frame` of an export of `range`, in bars counted from 0 as in the file
/// (a bar is four beats, 768 ticks): the loop start plus the frame's time at the song's tempo.
/// The tempo is the song's global one (BPM * 1000; ReBirth has no tempo automation), and the
/// shuffle, which moves the steps but not the bars, is ignored.
pub fn bar(range: ExportRange, frame: usize) -> f64 {
    let beats = seconds(frame) * (range.tempo as f64 / 1000.0) / 60.0;
    range.loop_start as f64 / TICKS_PER_BAR as f64 + beats / 4.0
}

/// One line describing `d` for an export of `range`: the frame, its time and bar, and for a
/// sample difference the channel and both values (`orb` the render, `ref` the reference).
pub fn describe(d: Difference, range: ExportRange) -> String {
    match d {
        Difference::Sample {
            frame,
            channel,
            got,
            want,
        } => format!(
            "first difference at frame {frame} ({:.6} s, bar {:.3}), channel {} ({}): orb {got}, \
             ref {want}",
            seconds(frame),
            bar(range, frame),
            channel,
            if channel == 0 { "left" } else { "right" },
        ),
        Difference::Length { got, want } => format!(
            "equal up to frame {} ({:.6} s, bar {:.3}), but orb has {got} frames and ref {want}",
            got.min(want),
            seconds(got.min(want)),
            bar(range, got.min(want)),
        ),
    }
}

