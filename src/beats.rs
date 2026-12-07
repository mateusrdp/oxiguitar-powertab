// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors
// Ported in part from Power Tab Editor 2 (github.com/powertab/powertabeditor),
// Copyright (C) Cameron White and the Power Tab Editor contributors,
// GPL-3.0-or-later.

//! Positions and rhythm slashes as OxiGuitar's beats, notes and effects,
//! following Power Tab Editor 2's importer and its Guitar Pro 7 exporter
//! (`powertaboldimporter.cpp`, `gp7/from_pt2.cpp`) where Power Tab's marks
//! need a reading: bends and whammy dives as curves, artificial harmonics
//! as a pitch above the note.
//!
//! A beat keeps the position's index in its system ([`Slot`]): barlines,
//! chord names, tempo markers and the rest are placed by index.

use oxiguitar_model::{
    Accent, BeatTechnique, Bend, BendPoint, Duration, Fade, GraceKind, Harmonic, Note, NoteValue,
    Ottava, Ratio, Slide, StrokeDirection, Trill, Tuplet, Vibrato,
};
use oxiguitar_model::{Beat, BeatKind};

use crate::log::Log;
use crate::ptb::{self, Position, RhythmSlash};

/// A beat at a position index of its system.
#[derive(Clone, Debug)]
pub(crate) struct Slot {
    /// The position's index in its system.
    pub(crate) index: u8,
    pub(crate) beat: Beat,
    /// A fermata is over it.
    pub(crate) fermata: bool,
}

/// A ratio, known to be valid.
fn ratio(num: i64, den: i64) -> Ratio {
    Ratio::new(num, den).unwrap_or(Ratio::ZERO)
}

/// Cents of Power Tab's quarter steps.
fn cents(quarter_steps: u32) -> i32 {
    i32::try_from(quarter_steps).unwrap_or(0) * 50
}

/// A curve through `points`, each an offset in hundredths of the note and
/// a pitch in cents.
fn curve(points: &[(i64, i32)]) -> Bend {
    Bend {
        points: points
            .iter()
            .map(|&(at, cents)| BendPoint {
                offset: ratio(at, 100),
                cents,
            })
            .collect(),
    }
}

/// A note's bend, from its complex symbol: the kind in bits 20 to 23, the
/// bent and released pitches (quarter steps) in the lowest byte. Shapes as
/// Power Tab Editor 2 exports them to Guitar Pro.
fn bend(data: u32) -> Bend {
    let bent = cents((data & 0xf0) >> 4);
    let release = cents(data & 0x0f);
    match (data & 0xf0_0000) >> 20 {
        // Bend and release.
        1 => curve(&[(0, 0), (50, bent), (100, release)]),
        // Pre-bend, pre-bend and hold.
        3 | 5 => curve(&[(0, bent), (100, bent)]),
        // Pre-bend and release.
        4 => curve(&[(0, bent), (50, bent / 2), (100, 0)]),
        // Gradual release.
        6 => curve(&[(0, bent), (100, release)]),
        // Immediate release: the note sounds released.
        7 => curve(&[(0, release), (100, release)]),
        // A bend, or a bend and hold: up quickly, then held.
        _ => curve(&[(0, 0), (10, bent), (100, bent)]),
    }
}

/// A tremolo bar's movement: the kind in the third byte, the pitch
/// (quarter steps) in the lowest. Shapes as Power Tab Editor 2 exports
/// them to Guitar Pro.
fn tremolo_bar(data: u32) -> Bend {
    let pitch = cents(data & 0xff);
    match (data >> 16) & 0xff {
        // Dip, inverted dip: down (up) and back, quickly.
        0 => curve(&[(0, 0), (15, -pitch), (30, 0), (100, 0)]),
        6 => curve(&[(0, 0), (15, pitch), (30, 0), (100, 0)]),
        // Dive and release, dive and hold.
        1 | 2 => curve(&[(0, 0), (50, -pitch / 2), (100, -pitch)]),
        // Release.
        3 => curve(&[(0, pitch), (100, pitch)]),
        // Return and release, return and hold.
        _ => curve(&[(0, 0), (50, pitch / 2), (100, pitch)]),
    }
}

/// The fade of a volume swell: from its start volume (second byte) to its
/// end volume (lowest byte).
fn swell(data: u32) -> Fade {
    let start = (data >> 8) & 0xff;
    let end = data & 0xff;
    if start <= end { Fade::In } else { Fade::Out }
}

/// The semitones an artificial harmonic sounds above `base`, the fretted
/// note: the key (lowest byte) names the harmonic's note (its variation,
/// the second byte, only spells it), the third byte its octave above the
/// note's own (0, 8va 1, 15ma 2), as Power Tab Editor 2's
/// `getArtificialHarmonicPitch`. Out of reason, an octave.
fn artificial_harmonic(data: u32, base: u8) -> u8 {
    let key = i32::from((data & 0xff) as u8 % 12);
    let octave = i32::from(((data >> 16) & 0xff) as u8).min(2);
    let base = i32::from(base);
    let pitch = (base / 12 + 1 + octave) * 12 + key;
    u8::try_from(pitch - base)
        .ok()
        .filter(|s| (1..=48).contains(s))
        .unwrap_or(12)
}

/// What a beat's notes need from their staff: the open strings, highest
/// first, and the capo, for the harmonics' pitches.
pub(crate) struct Strings<'a> {
    pub(crate) tuning: &'a [u8],
    pub(crate) capo: u8,
}

/// A position as a beat. Its tuplet is set by [`tuplets`].
pub(crate) fn position(pos: &Position, log: &mut Log, place: &str) -> Slot {
    let mut beat = Beat {
        duration: Duration {
            dots: if pos.flag(ptb::POS_DOUBLE_DOTTED) {
                2
            } else {
                u8::from(pos.flag(ptb::POS_DOTTED))
            },
            ..Duration::new(time_value(pos.duration(), log, place))
        },
        ..Beat::default()
    };
    if pos.flag(ptb::POS_ACCIACCATURA) {
        beat.grace = Some(GraceKind::BeforeBeat);
    } else if pos.flag(ptb::POS_APPOGGIATURA) {
        beat.grace = Some(GraceKind::OnBeat);
    }
    let fx = &mut beat.effects;
    // Arrows up roll from the lowest string (a downstroke), as TuxGuitar
    // and Guitar Pro read them.
    if pos.flag(ptb::POS_ARPEGGIO_UP) {
        fx.arpeggio = Some(StrokeDirection::Down);
    } else if pos.flag(ptb::POS_ARPEGGIO_DOWN) {
        fx.arpeggio = Some(StrokeDirection::Up);
    }
    if pos.flag(ptb::POS_PICK_UP) {
        fx.pick_stroke = Some(StrokeDirection::Up);
    } else if pos.flag(ptb::POS_PICK_DOWN) {
        fx.pick_stroke = Some(StrokeDirection::Down);
    }
    if pos.flag(ptb::POS_TAP) {
        fx.technique = Some(BeatTechnique::Tap);
    }
    // Power Tab draws tremolo picking with three strokes: thirty-seconds.
    if pos.flag(ptb::POS_TREMOLO_PICKING) {
        fx.tremolo_picking = Some(NoteValue::ThirtySecond);
    }
    if let Some(data) = ptb::symbol(&pos.complex, ptb::SYMBOL_TREMOLO_BAR) {
        fx.whammy = Some(tremolo_bar(data));
    }
    if let Some(data) = ptb::symbol(&pos.complex, ptb::SYMBOL_VOLUME_SWELL) {
        fx.fade = Some(swell(data));
    }
    if pos.flag(ptb::POS_TRIPLET_FEEL) {
        log.lost(
            "Triplet feel marked on single notes isn't kept (the tempo marker's triplet feel is)",
            place,
        );
    }
    if pos.flag(ptb::POS_REST) || pos.notes.is_empty() {
        beat.kind = BeatKind::Rest;
    } else {
        beat.kind = BeatKind::Notes;
        for note in &pos.notes {
            let (n, ottava) = self::note(note, pos);
            if ottava.is_some() {
                beat.ottava = ottava;
            }
            beat.notes.push(n);
        }
    }
    Slot {
        index: pos.position,
        beat,
        fermata: pos.flag(ptb::POS_FERMATA),
    }
}

fn time_value(duration: u8, log: &mut Log, place: &str) -> NoteValue {
    crate::time::value(duration).unwrap_or_else(|| {
        log.note(
            "A note with no valid duration is read as a quarter note",
            place,
        );
        NoteValue::Quarter
    })
}

/// A note as stored: its string (1 the highest) and fret, its effects and
/// the position's effects that OxiGuitar keeps on notes. The harmonics'
/// pitches wait for the tuning ([`place_harmonics`]).
fn note(note: &ptb::Note, pos: &Position) -> (Note, Option<Ottava>) {
    let mut n = Note::fretted(note.string() + 1, note.fret());
    n.tie = note.flag(ptb::NOTE_TIED);
    let fx = &mut n.effects;
    fx.dead = note.flag(ptb::NOTE_MUTED);
    fx.ghost = note.flag(ptb::NOTE_GHOST);
    let nowhere = note.flag(ptb::NOTE_NOWHERE);
    if note.flag(ptb::NOTE_HAMMER_ON) && nowhere {
        // A hammer-on from nowhere: the left hand taps the note.
        fx.left_hand_tap = true;
    } else if note.flag(ptb::NOTE_HAMMER_ON) || note.flag(ptb::NOTE_PULL_OFF) {
        // On the note it starts from, as OxiGuitar's: a pull-off to nowhere
        // pulls off to whatever comes next on the string.
        fx.hammer_pull = true;
    }
    if note.flag(ptb::NOTE_NATURAL_HARMONIC) {
        fx.harmonic = Some(Harmonic::Natural);
    }
    if let Some(data) = ptb::symbol(&note.complex, ptb::SYMBOL_TAPPED_HARMONIC) {
        fx.harmonic = Some(Harmonic::Tapped {
            fret: (data & 0xff) as u8,
        });
    }
    if let Some(data) = ptb::symbol(&note.complex, ptb::SYMBOL_SLIDE) {
        // Slides into the note in the third byte, out of it in the second.
        match (data >> 16) & 0xff {
            1 => fx.slides.push(Slide::InFromBelow),
            2 => fx.slides.push(Slide::InFromAbove),
            _ => {}
        }
        match (data >> 8) & 0xff {
            1 => fx.slides.push(Slide::Shift),
            2 => fx.slides.push(Slide::Legato),
            3 => fx.slides.push(Slide::OutDown),
            4 => fx.slides.push(Slide::OutUp),
            _ => {}
        }
    }
    if let Some(data) = ptb::symbol(&note.complex, ptb::SYMBOL_BEND) {
        fx.bend = Some(bend(data));
    }
    if let Some(data) = ptb::symbol(&note.complex, ptb::SYMBOL_TRILL) {
        fx.trill = Some(Trill {
            fret: ((data >> 16) & 0xff) as u8,
            speed: NoteValue::Sixteenth,
        });
    }
    // Position marks OxiGuitar keeps on each note.
    if pos.flag(ptb::POS_WIDE_VIBRATO) {
        fx.vibrato = Some(Vibrato::Wide);
    } else if pos.flag(ptb::POS_VIBRATO) {
        fx.vibrato = Some(Vibrato::Slight);
    }
    fx.palm_mute = pos.flag(ptb::POS_PALM_MUTING);
    fx.let_ring = pos.flag(ptb::POS_LET_RING);
    fx.staccato = pos.flag(ptb::POS_STACCATO);
    if pos.flag(ptb::POS_SFORZANDO) {
        fx.accent = Some(Accent::Heavy);
    } else if pos.flag(ptb::POS_MARCATO) {
        fx.accent = Some(Accent::Normal);
    }
    let ottava = if note.flag(ptb::NOTE_8VA) {
        Some(Ottava::Alta8)
    } else if note.flag(ptb::NOTE_15MA) {
        Some(Ottava::Alta15)
    } else if note.flag(ptb::NOTE_8VB) {
        Some(Ottava::Bassa8)
    } else if note.flag(ptb::NOTE_15MB) {
        Some(Ottava::Bassa15)
    } else {
        None
    };
    (n, ottava)
}

/// Fits a converted beat to its staff's strings: notes on strings the
/// tuning doesn't have are dropped (and counted), and artificial harmonics
/// get their pitch above the note. `source` is the position read, whose
/// artificial harmonics are in its notes' symbols.
pub(crate) fn fit(
    beat: &mut Beat,
    source: Option<&Position>,
    strings: &Strings<'_>,
    log: &mut Log,
    place: &str,
) {
    let count = strings.tuning.len();
    if let Some(pos) = source {
        for (n, stored) in beat.notes.iter_mut().zip(&pos.notes) {
            let Some(data) = ptb::symbol(&stored.complex, ptb::SYMBOL_ARTIFICIAL_HARMONIC) else {
                continue;
            };
            let Some(open) = strings.tuning.get(usize::from(stored.string())) else {
                continue;
            };
            let base = open
                .saturating_add(strings.capo)
                .saturating_add(stored.fret());
            n.effects.harmonic = Some(Harmonic::Artificial {
                semitones: artificial_harmonic(data, base),
            });
        }
    }
    let before = beat.notes.len();
    beat.notes
        .retain(|n| n.string().is_some_and(|s| usize::from(s) <= count));
    if beat.notes.len() != before {
        log.lost(
            "Notes on strings the guitar's tuning doesn't have are left out",
            place,
        );
        if beat.notes.is_empty() && beat.kind == BeatKind::Notes {
            beat.kind = BeatKind::Rest;
        }
    }
}

/// Sets the tuplets of a voice's beats (in position order) from its
/// positions' irregular groups: a group's first position holds how many
/// notes are played in the time of how many, and the group runs to the
/// position marked as its end.
pub(crate) fn tuplets(positions: &[&Position], slots: &mut [Slot]) {
    let mut open: Option<Tuplet> = None;
    for (pos, slot) in positions.iter().zip(slots.iter_mut()) {
        if pos.flag(ptb::POS_GROUP_START) {
            let (notes, in_time_of) = pos.group();
            open = (notes != in_time_of).then_some(Tuplet { notes, in_time_of });
        }
        if let Some(t) = open {
            slot.beat.duration.tuplets = vec![t];
        }
        if pos.flag(ptb::POS_GROUP_END) {
            open = None;
        }
    }
}

/// The rhythm slashes of a system as beats, slashed, in position order.
/// Each plays the chord named above it, from the score's chord diagram of
/// that name (`chord_frets` gives its frets, highest string first, `None`
/// for a muted one), or its own single note. `chords` gives the chord name
/// in force at each slash; until the chord changes, a slash plays what the
/// slash before it played, single notes included, as in Power Tab Editor
/// 2.
pub(crate) fn slashes(
    slashes: &[&RhythmSlash],
    mut chord_at: impl FnMut(&RhythmSlash) -> Option<(usize, Vec<Option<u8>>)>,
    last: &mut (Option<usize>, Vec<Note>),
    log: &mut Log,
    place: &str,
) -> Vec<Slot> {
    let mut out = Vec::with_capacity(slashes.len());
    let mut triplet = false;
    for slash in slashes {
        let mut beat = Beat {
            slash: true,
            duration: Duration {
                dots: if slash.flag(ptb::SLASH_DOUBLE_DOTTED) {
                    2
                } else {
                    u8::from(slash.flag(ptb::SLASH_DOTTED))
                },
                ..Duration::new(time_value(slash.duration(), log, place))
            },
            ..Beat::default()
        };
        if slash.triplet() & ptb::SLASH_TRIPLET_START != 0 {
            triplet = true;
        }
        if triplet {
            beat.duration.tuplets = vec![Tuplet::TRIPLET];
        }
        if slash.triplet() & ptb::SLASH_TRIPLET_END != 0 {
            triplet = false;
        }
        if slash.flag(ptb::SLASH_REST) {
            beat.kind = BeatKind::Rest;
        } else {
            let chord = chord_at(slash);
            let notes = if let Some((string, fret)) = slash.single_note() {
                vec![Note::fretted(string + 1, fret)]
            } else {
                match &chord {
                    Some((id, _)) if last.0 == Some(*id) => last
                        .1
                        .iter()
                        .cloned()
                        .map(|mut n| {
                            n.effects = Default::default();
                            n.tie = false;
                            n
                        })
                        .collect(),
                    Some((_, frets)) => frets
                        .iter()
                        .enumerate()
                        .filter_map(|(s, f)| {
                            f.map(|f| Note::fretted(u8::try_from(s + 1).unwrap_or(u8::MAX), f))
                        })
                        .collect(),
                    None => Vec::new(),
                }
            };
            *last = (chord.as_ref().map(|c| c.0), notes.clone());
            beat.kind = if notes.is_empty() {
                BeatKind::Rest
            } else {
                BeatKind::Notes
            };
            beat.notes = notes;
            for n in &mut beat.notes {
                n.tie = slash.flag(ptb::SLASH_TIED);
                let fx = &mut n.effects;
                fx.dead = slash.flag(ptb::SLASH_MUTED);
                fx.staccato = slash.flag(ptb::SLASH_STACCATO);
                if slash.flag(ptb::SLASH_SFORZANDO) {
                    fx.accent = Some(Accent::Heavy);
                } else if slash.flag(ptb::SLASH_MARCATO) {
                    fx.accent = Some(Accent::Normal);
                }
                if slash.flag(ptb::SLASH_IN_FROM_BELOW) {
                    fx.slides.push(Slide::InFromBelow);
                } else if slash.flag(ptb::SLASH_IN_FROM_ABOVE) {
                    fx.slides.push(Slide::InFromAbove);
                }
                if slash.flag(ptb::SLASH_OUT_DOWN) {
                    fx.slides.push(Slide::OutDown);
                } else if slash.flag(ptb::SLASH_OUT_UP) {
                    fx.slides.push(Slide::OutUp);
                }
            }
        }
        let fx = &mut beat.effects;
        if slash.flag(ptb::SLASH_PICK_UP) {
            fx.pick_stroke = Some(StrokeDirection::Up);
        } else if slash.flag(ptb::SLASH_PICK_DOWN) {
            fx.pick_stroke = Some(StrokeDirection::Down);
        }
        if slash.flag(ptb::SLASH_ARPEGGIO_UP) {
            fx.arpeggio = Some(StrokeDirection::Down);
        } else if slash.flag(ptb::SLASH_ARPEGGIO_DOWN) {
            fx.arpeggio = Some(StrokeDirection::Up);
        }
        out.push(Slot {
            index: slash.position,
            beat,
            fermata: false,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bends_are_curves_in_cents() {
        // Bend and hold, three quarter steps: 150 cents.
        let b = bend((2 << 20) | (3 << 4));
        assert_eq!(b.points.last().map(|p| p.cents), Some(150));
        assert_eq!(b.points[0].cents, 0);
        // A pre-bend starts bent.
        assert_eq!(bend((3 << 20) | (4 << 4)).points[0].cents, 200);
    }

    #[test]
    fn whammy_dives_go_down() {
        // Dive and release, six quarter steps.
        let w = tremolo_bar((1 << 16) | 6);
        assert_eq!(w.points.last().map(|p| p.cents), Some(-300));
    }

    #[test]
    fn swells() {
        assert_eq!(swell((13 << 8) | 104), Fade::In);
        assert_eq!(swell((104 << 8) | 13), Fade::Out);
    }

    #[test]
    fn artificial_harmonics_sound_above_the_note() {
        // E 4 fretted (64); harmonic E (key 4) loco: an octave up.
        assert_eq!(artificial_harmonic(4 | (1 << 8), 64), 12);
        // B (key 11) loco above E 4: 19 semitones (an octave and a fifth).
        assert_eq!(artificial_harmonic(11 | (1 << 8), 64), 19);
        // Always a sensible interval.
        for data in [0, 0xffff_ffff, 0x00ff_00ff] {
            assert!((1..=48).contains(&artificial_harmonic(data, 127)));
        }
    }
}
