//! Following what a prompt names through a video, frame by frame, as Meta's own code does with
//! SAM 3: what is found in each frame is matched with what was followed there from the frames
//! before. The rules are those of Hugging Face's `transformers` (Apache-2.0),
//! `modeling_sam3_video.py`, with the numbers of the model's `config.json`.

use std::collections::{BTreeMap, HashSet};

use anyhow::Result;
use half::f16;

use crate::sam3::tracker::{Followed, Frame, MEMORIES, Memory, POINTERS, Pointer, Tracker};
use crate::sam3::{Instance, MASK_SIDE};

/// The score from which something is taken for found at all.
pub const FOUND: f32 = 0.5;
/// Of two that overlap more than this in one frame, only the better one is taken.
const SAME: f64 = 0.1;
/// The overlap from which something found is not new, but one of those followed.
const KNOWN: f64 = 0.1;
/// The overlap from which something followed counts as found.
const CONFIRMED: f64 = 0.5;
/// The score that something new needs, where others are followed already.
const NEW: f32 = 0.7;
/// The score and overlap with which what was found corrects what was followed.
const SURE: f32 = 0.8;
const CLOSE: f64 = 0.8;
/// Corrections are made in every so many frames.
const CORRECTED_EVERY: usize = 16;
/// How many frames something new is on trial.
const TRIAL: usize = 15;
/// In how many of them it may be not found, or be the same as another, before it is dropped.
const FAILURES: usize = 8;
/// Holes and specks up to this many values are none.
const SPECK: usize = 16;
/// The overlap from which two cannot both be there.
const COVERED: f64 = 0.7;
/// The part that has to be left of a mask where others are stronger.
const LEFT: f64 = 0.3;
/// How many corrected frames are remembered.
const GIVEN: usize = 4;
/// A frame is only remembered if the object was seen better than this in it.
const SEEN: f32 = 0.01;
/// The value where something is certainly not.
const NOT: f32 = -10.0;

/// Where a mask of `MASK_SIDE` rows is positive.
struct Bits(Vec<u64>);

impl Bits {
    fn of(logits: &[f32]) -> Self {
        let word = |part: &[f32]| {
            let bits = part.iter().enumerate();
            bits.fold(0, |word, (i, &v)| word | u64::from(v > 0.0) << i)
        };
        Self(logits.chunks(64).map(word).collect())
    }

    fn area(&self) -> u32 {
        self.0.iter().map(|word| word.count_ones()).sum()
    }

    /// The part of both together that is in both.
    fn overlap(&self, other: &Self) -> f64 {
        let (mut both, mut any) = (0, 0);
        for (a, b) in self.0.iter().zip(&other.0) {
            both += (a & b).count_ones();
            any += (a | b).count_ones();
        }
        f64::from(both) / f64::from(any.max(1))
    }
}

/// Leaves only the best of those that overlap.
fn distinct(mut found: Vec<Instance>) -> Vec<Instance> {
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Bits> = Vec::new();
    found.retain(|instance| {
        let bits = Bits::of(&instance.logits);
        let new = kept.iter().all(|other| other.overlap(&bits) <= SAME);
        if new {
            kept.push(bits);
        }
        new
    });
    found
}

/// Fills small holes and removes specks.
fn tidy(logits: &mut [f32], side: usize) {
    let area = |logits: &[f32]| logits.iter().filter(|&&v| v > 0.0).count();
    for (inside, most, value) in [(false, SPECK, 0.1), (true, SPECK, -0.1)] {
        // Not what is all there is of something small.
        let most = if inside {
            most.min(area(logits) / 2)
        } else {
            most
        };
        for patch in patches(logits, side, inside) {
            if patch.len() <= most {
                patch.into_iter().for_each(|i| logits[i] = value);
            }
        }
    }
}

/// The connected parts, also across corners, that are positive, or that are not.
fn patches(logits: &[f32], side: usize, positive: bool) -> Vec<Vec<usize>> {
    let mut open: Vec<bool> = logits.iter().map(|&v| (v > 0.0) == positive).collect();
    let mut found = Vec::new();
    for start in 0..open.len() {
        if !std::mem::take(&mut open[start]) {
            continue;
        }
        let mut patch = vec![start];
        let mut next = 0;
        while next < patch.len() {
            let (x, y) = (patch[next] % side, patch[next] / side);
            next += 1;
            for y in y.saturating_sub(1)..(y + 2).min(open.len() / side) {
                for x in x.saturating_sub(1)..(x + 2).min(side) {
                    if std::mem::take(&mut open[y * side + x]) {
                        patch.push(y * side + x);
                    }
                }
            }
        }
        found.push(patch);
    }
    found
}

/// How what was found in a frame and what is followed belong together, both by their number.
#[derive(Debug, Default, PartialEq)]
struct Matches {
    /// Found, but not followed yet.
    new: Vec<usize>,
    /// Followed into this frame, but not found in it.
    missed: Vec<usize>,
    /// For each found, those followed that it could be.
    same: Vec<Vec<usize>>,
    /// Followed, and what was found so clearly that it is the better mask.
    better: BTreeMap<usize, usize>,
}

/// `found` with their scores.
fn matches(found: &[(f32, Bits)], followed: &[Bits]) -> Matches {
    let overlaps: Vec<Vec<f64>> = (found.iter())
        .map(|(_, bits)| followed.iter().map(|other| other.overlap(bits)).collect())
        .collect();
    let mut out = Matches::default();
    for (t, bits) in followed.iter().enumerate() {
        if bits.area() > 0 && !overlaps.iter().any(|row| row[t] >= CONFIRMED) {
            out.missed.push(t);
        }
    }
    for (d, row) in overlaps.iter().enumerate() {
        let score = found[d].0;
        let same: Vec<usize> = (0..row.len()).filter(|&t| row[t] >= KNOWN).collect();
        if same.is_empty() && (score >= NEW || followed.is_empty()) {
            out.new.push(d);
        }
        out.same.push(same);
        // Only where there is no doubt which one it is.
        let mut close = (0..row.len()).filter(|&t| row[t] >= CLOSE);
        if let (Some(t), None) = (close.next(), close.next())
            && score >= SURE
            && overlaps.iter().filter(|row| row[t] >= CLOSE).count() == 1
        {
            out.better.insert(t, d);
        }
    }
    out
}

/// Which masks are covered by another that was seen all along: `hidden` has the frame in which
/// each was last hidden, if ever.
fn covered(masks: &[Bits], hidden: &[Option<usize>]) -> Vec<bool> {
    let mut out = vec![false; masks.len()];
    for a in 0..masks.len() {
        for b in a + 1..masks.len() {
            // Only if both were hidden before: else it is not clear which one is wrong.
            let (Some(when_a), Some(when_b)) = (hidden[a], hidden[b]) else {
                continue;
            };
            if when_a != when_b && masks[a].overlap(&masks[b]) >= COVERED {
                out[if when_a > when_b { a } else { b }] = true;
            }
        }
    }
    out
}

/// Which masks lose most of themselves where others are stronger.
fn weak(masks: &[Vec<f32>]) -> Vec<bool> {
    let size = masks.first().map_or(0, Vec::len);
    let (mut before, mut after) = (vec![0u32; masks.len()], vec![0u32; masks.len()]);
    for i in 0..size {
        let mut best = 0;
        for (m, mask) in masks.iter().enumerate() {
            before[m] += u32::from(mask[i] > 0.0);
            if mask[i] > masks[best][i] {
                best = m;
            }
        }
        after[best] += u32::from(masks[best][i] > 0.0);
    }
    (before.iter().zip(after))
        .map(|(&before, after)| f64::from(after) < LEFT * f64::from(before.max(1)))
        .collect()
}

/// What is remembered of something: `T` for each frame. Frames are counted from the first one
/// that was looked at.
struct Past<T> {
    /// Frames in which its mask was found, not followed.
    given: Vec<(usize, T)>,
    /// The others, with how well it was seen.
    drawn: BTreeMap<usize, (f32, T)>,
}

/// What to look at of the past: with how many frames ago, 0 for frames in which it was found.
struct Recalled<'a, T> {
    memories: Vec<(usize, &'a T)>,
    /// With how many frames ago, in parts of the most it could be.
    pointers: Vec<(f64, &'a T)>,
}

impl<T> Past<T> {
    fn new(frame: usize, first: T) -> Self {
        Self {
            given: vec![(frame, first)],
            drawn: BTreeMap::new(),
        }
    }

    fn give(&mut self, frame: usize, entry: T) {
        // What was followed until now may have been wrong.
        self.drawn.retain(|&f, _| f + MEMORIES < frame);
        self.given.push((frame, entry));
        // Only the last ones are looked at.
        self.given.drain(..self.given.len().saturating_sub(GIVEN));
    }

    fn draw(&mut self, frame: usize, seen: f32, entry: T) {
        self.drawn.insert(frame, (seen, entry));
        // More than are ever looked at, even after a correction.
        while self.drawn.len() > POINTERS + 2 * MEMORIES {
            let badly = self
                .drawn
                .iter()
                .find(|(_, d)| d.0 <= SEEN)
                .map(|(&f, _)| f);
            let first = badly.unwrap_or(*self.drawn.keys().next().expect("is not empty"));
            self.drawn.remove(&first);
        }
    }

    /// For looking at `frame`, one of a video of `count`.
    fn recall(&self, frame: usize, count: usize) -> Recalled<'_, T> {
        let most = count.min(POINTERS);
        let parts = most.saturating_sub(1).max(1) as f64;
        // Frames in which it was hardly seen are skipped, but for the last one.
        let well = self
            .drawn
            .iter()
            .rev()
            .filter(|(_, (seen, _))| *seen > SEEN);
        let mut frames: Vec<usize> = well.map(|(&f, _)| f).take(most.saturating_sub(1)).collect();
        if frames.first() != Some(&(frame - 1)) {
            // The place in the row is the time given to the network: upstream puts the last frame
            // there even if there is nothing to remember of it.
            frames.insert(0, frame - 1);
        }
        let at = |rank: usize| {
            let entry = self.drawn.get(frames.get(rank - 1)?)?;
            Some((rank, &entry.1))
        };
        let given = self.given.iter();
        let drawn = (1..most.min(frames.len())).filter_map(at);
        Recalled {
            memories: (given.clone().map(|(_, entry)| (0, entry)))
                .chain((1..MEMORIES).rev().filter_map(at))
                .collect(),
            pointers: (given.map(|(f, entry)| ((frame - f) as f64 / parts, entry)))
                .chain(drawn.map(|(rank, entry)| (rank as f64 / parts, entry)))
                .collect(),
        }
    }
}

/// How something new does while it is on trial.
struct Trial {
    since: usize,
    missed: usize,
    /// In how many frames it was the same as another that was there earlier.
    twice: BTreeMap<usize, usize>,
}

impl Trial {
    fn new(since: usize) -> Self {
        Self {
            since,
            missed: 0,
            twice: BTreeMap::new(),
        }
    }

    fn failed(&self, frame: usize) -> bool {
        let failures = self.twice.values().copied().max().unwrap_or(0);
        self.since + TRIAL > frame && failures.max(self.missed) >= FAILURES
    }
}

/// Something that is followed.
struct Thing {
    number: usize,
    past: Past<(Memory, Pointer)>,
    trial: Trial,
    /// The frame in which it was last not to be seen.
    hidden: Option<usize>,
}

/// A mask, of which only the part is kept that has something.
pub struct Mask {
    pub number: usize,
    /// How surely it is that, from 0 to 1.
    pub score: f32,
    /// Columns and rows, from the first to the one after the last.
    columns: (usize, usize),
    rows: (usize, usize),
    values: Vec<f16>,
}

impl Mask {
    fn new(number: usize, score: f32, logits: &[f32]) -> Option<Self> {
        let on = |(i, &v): (usize, &f32)| (v > 0.0).then_some((i % MASK_SIDE, i / MASK_SIDE));
        let mut places = logits.iter().enumerate().filter_map(on);
        let (x, y) = places.next()?;
        let ((x0, x1), (y0, y1)) = places.fold(((x, x), (y, y)), |(c, r), (x, y)| {
            ((c.0.min(x), c.1.max(x)), (r.0.min(y), r.1.max(y)))
        });
        // With what is next to it, which says where between them the edge is.
        let around = |a: usize, b: usize| (a.saturating_sub(1), (b + 2).min(MASK_SIDE));
        let (columns, rows) = (around(x0, x1), around(y0, y1));
        let row = |y: usize| &logits[y * MASK_SIDE..][columns.0..columns.1];
        let values = (rows.0..rows.1).flat_map(row);
        Some(Self {
            number,
            score,
            columns,
            rows,
            values: values.map(|&v| f16::from_f32(v)).collect(),
        })
    }

    /// Positive where it is, `MASK_SIDE` rows of as many values.
    pub fn logits(&self) -> Vec<f32> {
        let mut out = vec![NOT; MASK_SIDE * MASK_SIDE];
        let width = self.columns.1 - self.columns.0;
        for (y, row) in (self.rows.0..).zip(self.values.chunks(width)) {
            let line = &mut out[y * MASK_SIDE + self.columns.0..];
            line.iter_mut().zip(row).for_each(|(o, v)| *o = v.to_f32());
        }
        out
    }
}

/// Follows what one prompt names in one direction.
pub struct Video {
    things: Vec<Thing>,
    /// How many frames were looked at, and how many the video has.
    frame: usize,
    count: usize,
    /// The number of the first thing, and of the next one.
    next: usize,
    dropped: HashSet<usize>,
    frames: Vec<Vec<Mask>>,
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// How well something was seen: 0 if it was not there.
fn seen(followed: &Followed) -> f32 {
    (2.0 * sigmoid(followed.score) - 1.0).max(0.0) * followed.quality
}

impl Video {
    /// For a video of `count` frames, whose things are numbered from `first`.
    pub fn new(count: usize, first: usize) -> Self {
        Self {
            things: Vec::new(),
            frame: 0,
            count,
            next: first,
            dropped: HashSet::new(),
            frames: Vec::new(),
        }
    }

    /// How many things are followed at the moment.
    pub fn followed(&self) -> usize {
        self.things.len()
    }

    /// Goes on to the next frame, which is the `place`th of the video, with what was found in it
    /// (with a score above [`FOUND`]).
    pub fn step(
        &mut self,
        tracker: &Tracker,
        image: &Frame,
        place: usize,
        found: Vec<Instance>,
    ) -> Result<()> {
        let now = self.frame;
        self.frame += 1;
        let found = distinct(found);
        let mut followed = Vec::new();
        for thing in &self.things {
            let past = thing.past.recall(now, self.count);
            let memories: Vec<_> = past.memories.iter().map(|(n, e)| (*n, &e.0)).collect();
            let pointers: Vec<_> = past.pointers.iter().map(|(n, e)| (*n, &e.1)).collect();
            let mut new = tracker.follow(image, &memories, &pointers)?;
            tidy(&mut new.logits, MASK_SIDE);
            followed.push(new);
        }
        let bits: Vec<Bits> = followed.iter().map(|f| Bits::of(&f.logits)).collect();
        let instances: Vec<_> = (found.iter())
            .map(|i| (i.score, Bits::of(&i.logits)))
            .collect();
        let matches = matches(&instances, &bits);
        self.judge(&matches);
        let failed: Vec<bool> = (self.things.iter())
            .map(|thing| thing.trial.failed(now))
            .collect();

        let hidden: Vec<_> = self.things.iter().map(|thing| thing.hidden).collect();
        let covered = covered(&bits, &hidden);
        for (t, thing) in self.things.iter_mut().enumerate() {
            if covered[t] {
                followed[t].logits.fill(NOT);
            }
            if covered[t] || bits[t].area() == 0 {
                thing.hidden = Some(now);
            }
        }
        let mut masks: Vec<Mask> = (self.things.iter().zip(&followed))
            .filter_map(|(thing, f)| Mask::new(thing.number, sigmoid(f.score), &f.logits))
            .collect();

        // What is remembered of the frame.
        let logits: Vec<Vec<f32>> = (followed.iter_mut())
            .map(|f| std::mem::take(&mut f.logits))
            .collect();
        let weak = weak(&logits);
        for (t, mut logits) in logits.into_iter().enumerate() {
            if failed[t] {
                continue;
            }
            if weak[t] {
                logits.iter_mut().for_each(|v| *v = v.min(NOT));
            }
            let memory = tracker.remember(image, &logits, false);
            let past = &mut self.things[t].past;
            let better = matches.better.get(&t).copied();
            match better
                .filter(|_| place.is_multiple_of(CORRECTED_EVERY) && followed[t].score > SURE)
            {
                Some(d) => {
                    let pointer = tracker.describe(image, &found[d].logits)?;
                    past.give(now, (memory, pointer));
                }
                None => {
                    let pointer = followed[t].pointer.clone();
                    past.draw(now, seen(&followed[t]), (memory, pointer));
                }
            }
        }
        let mut failed = failed.into_iter();
        self.things.retain(|thing| {
            let keep = !failed.next().expect("one for each");
            if !keep {
                self.dropped.insert(thing.number);
            }
            keep
        });

        for d in matches.new {
            let Instance { score, logits } = &found[d];
            let entry = (
                tracker.remember(image, logits, true),
                tracker.describe(image, logits)?,
            );
            let mut tidied = logits.clone();
            tidy(&mut tidied, MASK_SIDE);
            masks.extend(Mask::new(self.next, *score, &tidied));
            self.things.push(Thing {
                number: self.next,
                past: Past::new(now, entry),
                trial: Trial::new(now),
                hidden: None,
            });
            self.next += 1;
        }
        self.frames.push(masks);
        Ok(())
    }

    /// Notes what speaks against the things that are followed.
    fn judge(&mut self, matches: &Matches) {
        for &t in &matches.missed {
            self.things[t].trial.missed += 1;
        }
        for same in &matches.same {
            let Some(&first) = same.iter().min_by_key(|&&t| self.things[t].trial.since) else {
                continue;
            };
            let number = self.things[first].number;
            for &t in same.iter().filter(|&&t| t != first) {
                *self.things[t].trial.twice.entry(number).or_default() += 1;
            }
        }
    }

    /// The masks in each frame that was looked at, without those of things that turned out to be
    /// none, and the number of the next thing.
    pub fn finish(mut self) -> (Vec<Vec<Mask>>, usize) {
        for masks in &mut self.frames {
            masks.retain(|mask| !self.dropped.contains(&mask.number));
        }
        (self.frames, self.next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mask with a rectangle of these columns and rows.
    fn mask(x: std::ops::Range<usize>, y: std::ops::Range<usize>) -> Vec<f32> {
        (0..MASK_SIDE * MASK_SIDE)
            .map(|i| {
                let on = x.contains(&(i % MASK_SIDE)) && y.contains(&(i / MASK_SIDE));
                if on { 5.0 } else { -5.0 }
            })
            .collect()
    }

    fn bits(x: std::ops::Range<usize>) -> Bits {
        Bits::of(&mask(x, 10..20))
    }

    #[test]
    fn overlaps_are_measured() {
        assert_eq!(bits(0..100).area(), 1000);
        assert_eq!(bits(0..100).overlap(&bits(50..150)), 1.0 / 3.0);
        assert_eq!(bits(0..0).overlap(&bits(0..0)), 0.0);
    }

    #[test]
    fn only_the_best_of_the_same_is_kept() {
        let found = |score, x| Instance {
            score,
            logits: mask(x, 10..20),
        };
        let all = vec![found(0.6, 0..100), found(0.9, 0..90), found(0.7, 95..195)];
        let scores: Vec<f32> = distinct(all).iter().map(|i| i.score).collect();
        assert_eq!(scores, [0.9, 0.7]);
    }

    #[test]
    fn holes_and_specks_are_removed() {
        let mut logits = mask(10..30, 10..30);
        let at = |x: usize, y: usize| y * MASK_SIDE + x;
        // A hole of 16, one of 17, a speck.
        for i in 0..16 {
            logits[at(12 + i % 4, 12 + i / 4)] = -5.0;
        }
        for i in 0..17 {
            logits[at(12 + i, 25)] = -5.0;
        }
        logits[at(100, 100)] = 5.0;
        tidy(&mut logits, MASK_SIDE);
        assert_eq!(logits[at(12, 12)], 0.1);
        assert_eq!(logits[at(12, 25)], -5.0);
        assert_eq!(logits[at(100, 100)], -0.1);
        // What is small altogether stays.
        let mut small = mask(5..7, 5..7);
        tidy(&mut small, MASK_SIDE);
        assert_eq!(Bits::of(&small).area(), 4);
    }

    #[test]
    fn found_and_followed_are_matched() {
        let followed = [bits(0..100), bits(150..200), bits(0..0)];
        let found = [
            (0.9, bits(5..100)),
            (0.75, bits(220..240)),
            (0.6, bits(250..270)),
        ];
        let got = matches(&found, &followed);
        assert_eq!(got.new, [1]);
        // What cannot be seen is not missed.
        assert_eq!(got.missed, [1]);
        assert_eq!(got.same, [vec![0], vec![], vec![]]);
        assert_eq!(got.better, BTreeMap::from([(0, 0)]));
        // Where nothing is followed yet, a lower score will do.
        assert_eq!(matches(&found, &[]).new, [0, 1, 2]);
        // Two followed that are the same: neither is corrected.
        let twice = matches(&found[..1], &[bits(0..100), bits(2..100)]);
        assert_eq!(twice.same, [vec![0, 1]]);
        assert!(twice.better.is_empty());
    }

    #[test]
    fn the_one_hidden_last_is_covered() {
        let masks = [bits(0..100), bits(5..100), bits(150..200)];
        let which = |hidden: [Option<usize>; 3]| covered(&masks, &hidden);
        assert_eq!(which([Some(3), Some(7), None]), [false, true, false]);
        assert_eq!(which([Some(9), Some(7), Some(8)]), [true, false, false]);
        assert_eq!(which([None, Some(7), None]), [false; 3]);
    }

    #[test]
    fn weak_masks_are_those_mostly_under_others() {
        let mut faint = mask(0..110, 10..20);
        faint.iter_mut().for_each(|v| *v *= 0.5);
        let masks = [faint, mask(0..100, 10..20)];
        assert_eq!(weak(&masks), [true, false]);
        assert!(weak(&[]).is_empty());
    }

    #[test]
    fn the_past_is_recalled_in_order() {
        let mut past = Past::new(0, 0);
        assert_eq!(past.recall(1, 100).memories, [(0, &0)]);
        for frame in 1..10 {
            // In frame 8 it was not there.
            past.draw(frame, if frame == 8 { 0.0 } else { 0.9 }, frame);
        }
        let now = past.recall(10, 100);
        let expected = [
            (0, &0),
            (6, &3),
            (5, &4),
            (4, &5),
            (3, &6),
            (2, &7),
            (1, &9),
        ];
        assert_eq!(now.memories, expected);
        assert_eq!(now.pointers[0], (10.0 / 15.0, &0));
        assert_eq!(now.pointers[1], (1.0 / 15.0, &9));
        // The last frame counts, however badly it was seen.
        past.draw(10, 0.0, 10);
        let now = past.recall(11, 100);
        assert_eq!(now.memories[5..], [(2, &9), (1, &10)]);

        past.give(16, 16);
        let now = past.recall(17, 100);
        assert_eq!(now.memories[..2], [(0, &0), (0, &16)]);
        // What was close to the correction is forgotten.
        let before = [(6, &3), (5, &4), (4, &5), (3, &6), (2, &7)];
        assert_eq!(now.memories[2..], before);
    }

    #[test]
    fn what_fails_its_trial_is_dropped() {
        let mut trial = Trial::new(10);
        trial.missed = 7;
        assert!(!trial.failed(20));
        trial.missed = 8;
        assert!(trial.failed(24));
        assert!(!trial.failed(25));
        let mut twin = Trial::new(10);
        twin.twice = BTreeMap::from([(0, 5), (1, 5)]);
        assert!(!twin.failed(20));
        twin.twice.insert(1, 8);
        assert!(twin.failed(20));
    }

    #[test]
    fn masks_are_kept_without_what_is_empty() {
        let logits = mask(10..20, 280..288);
        let kept = Mask::new(3, 0.5, &logits).unwrap();
        assert_eq!((kept.columns, kept.rows), ((9, 21), (279, 288)));
        let back = kept.logits();
        assert!((back.iter().zip(&logits)).all(|(a, b)| (*a > 0.0) == (*b > 0.0)));
        assert!(Mask::new(3, 0.5, &mask(0..0, 0..0)).is_none());
    }
}
