// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors
// Ported in part from Power Tab Editor 2 (github.com/powertab/powertabeditor),
// Copyright (C) Cameron White and the Power Tab Editor contributors,
// GPL-3.0-or-later.

//! The guitar score and the bass score joined into one. Power Tab keeps
//! them apart, each with its own systems, bars and repeats; OxiGuitar's
//! tracks share one row of bars.
//!
//! When both have the same bars (as many, with the same time signatures,
//! repeats and endings), the bass score's tracks are simply added. When
//! they repeat differently, both are first written out as they play
//! (OxiGuitar's own playing order: repeats, endings and jumps), so that
//! each bar of one meets the bar the other plays with it; that is Power Tab
//! Editor 2's `ScoreMerger` idea, done once for the whole score. A score
//! that is still shorter gets rests to the end.

use oxiguitar_model::{Bar, MasterBar, Score, Voice};
use oxiguitar_play::order::playing_order;

use crate::convert::Part;
use crate::log::Log;
use crate::time;

/// The two scores as one: the guitar score's bars, header and tempo, and
/// every track of both.
pub(crate) fn join(guitar: Part, bass: Part, log: &mut Log) -> Score {
    if bass.score.tracks.is_empty() {
        return guitar.score;
    }
    if guitar.score.tracks.is_empty() {
        return bass.score;
    }
    let (mut guitar, mut bass) = (guitar, bass);
    if !same_repeats(&guitar.score.master_bars, &bass.score.master_bars) {
        log.note(
            "The guitar and bass scores repeat differently: the song is written out in full, as it plays",
            "the whole score",
        );
        unfold(&mut guitar.score);
        unfold(&mut bass.score);
        let (g, b) = (guitar.score.master_bars.len(), bass.score.master_bars.len());
        if g != b {
            log.note(
                "The guitar and bass scores have different lengths: the shorter one rests to the end",
                format!("bar {}", g.min(b) + 1),
            );
            pad(&mut guitar.score, &bass.score.master_bars);
            pad(&mut bass.score, &guitar.score.master_bars);
        }
    }
    if out_of_time(&guitar.score.master_bars, &bass.score.master_bars) {
        log.note(
            "The bass score's time signatures differ from the guitar score's: the guitar score's are kept",
            "the whole score",
        );
    }
    let mut out = guitar.score;
    if !guitar.tempo_set && bass.tempo_set {
        out.initial_tempo = bass.score.initial_tempo;
        out.tempo_label = bass.score.tempo_label;
    }
    for (mine, theirs) in out.master_bars.iter_mut().zip(&bass.score.master_bars) {
        if mine.marker.is_none() {
            mine.marker.clone_from(&theirs.marker);
        }
        if mine.tempo_changes.is_empty() {
            mine.tempo_changes.clone_from(&theirs.tempo_changes);
        }
    }
    out.tracks.extend(bass.score.tracks);
    out
}

/// Some bar of one has another time signature than the same bar of the
/// other.
fn out_of_time(a: &[MasterBar], b: &[MasterBar]) -> bool {
    a.iter()
        .zip(b)
        .any(|(a, b)| a.time_signature != b.time_signature)
}

/// The two rows of bars line up as they are: as many, repeating alike.
fn same_repeats(a: &[MasterBar], b: &[MasterBar]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.repeat_start == b.repeat_start
                && a.repeat_end == b.repeat_end
                && a.alternate_endings == b.alternate_endings
                && a.directions == b.directions
        })
}

/// Writes a score out as it plays: a bar for every bar played, with no
/// repeats, endings or jumps left.
fn unfold(score: &mut Score) {
    let order = playing_order(&score.master_bars);
    score.master_bars = order
        .iter()
        .map(|v| MasterBar {
            repeat_start: false,
            repeat_end: None,
            alternate_endings: 0,
            directions: Vec::new(),
            ..score.master_bars[v.bar].clone()
        })
        .collect();
    for track in &mut score.tracks {
        for staff in &mut track.staves {
            staff.bars = order.iter().map(|v| staff.bars[v.bar].clone()).collect();
        }
    }
}

/// Lengthens a score to `to`'s bars, its tracks resting in the bars added.
fn pad(score: &mut Score, to: &[MasterBar]) {
    let from = score.master_bars.len();
    if to.len() <= from {
        return;
    }
    score
        .master_bars
        .extend(to[from..].iter().map(|m| MasterBar {
            repeat_start: false,
            repeat_end: None,
            alternate_endings: 0,
            directions: Vec::new(),
            marker: None,
            ..m.clone()
        }));
    for track in &mut score.tracks {
        for staff in &mut track.staves {
            let clef = staff.bars.last().map(|b| b.clef).unwrap_or_default();
            staff.bars.extend(to[from..].iter().map(|m| Bar {
                clef,
                voices: vec![Voice {
                    beats: time::rests(m.time_signature),
                }],
                ..Bar::default()
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::Part;
    use oxiguitar_model::{Staff, Track};

    fn part(bars: &[bool]) -> Part {
        // `bars`: whether each bar closes a repeat.
        let mut score = Score::new();
        let mut staff = Staff::default();
        for &repeat in bars {
            score.master_bars.push(MasterBar {
                repeat_end: repeat.then_some(2),
                ..MasterBar::default()
            });
            staff.bars.push(Bar::default());
        }
        score.tracks.push(Track {
            staves: vec![staff],
            ..Track::default()
        });
        Part {
            score,
            tempo_set: false,
        }
    }

    #[test]
    fn alike_scores_are_side_by_side() {
        let mut log = Log::default();
        let s = join(part(&[false, true]), part(&[false, true]), &mut log);
        assert_eq!(s.master_bars.len(), 2);
        assert_eq!(s.tracks.len(), 2);
        assert!(log.into_entries().is_empty());
    }

    #[test]
    fn scores_that_repeat_differently_are_written_out() {
        let mut log = Log::default();
        // Two bars repeated against four bars: both play four.
        let s = join(part(&[false, true]), part(&[false; 4]), &mut log);
        assert_eq!(s.master_bars.len(), 4);
        assert!(s.master_bars.iter().all(|m| m.repeat_end.is_none()));
        assert!(s.check_structure().is_ok());
        // Three against four: the guitar rests in the last.
        let mut log = Log::default();
        let s = join(part(&[false; 3]), part(&[false, true]), &mut log);
        assert_eq!(s.master_bars.len(), 4);
        assert!(s.check_structure().is_ok());
        assert_eq!(log.into_entries().len(), 2);
    }
}
