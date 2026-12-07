// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Note values, and the rests that fill a bar no one plays.

use oxiguitar_model::{Beat, BeatKind, Duration, NoteValue, Ratio, TimeSignature};

/// The note value of a Power Tab duration (1 whole, 2 half … 64
/// sixty-fourth).
pub(crate) fn value(duration: u8) -> Option<NoteValue> {
    Some(match duration {
        1 => NoteValue::Whole,
        2 => NoteValue::Half,
        4 => NoteValue::Quarter,
        8 => NoteValue::Eighth,
        16 => NoteValue::Sixteenth,
        32 => NoteValue::ThirtySecond,
        64 => NoteValue::SixtyFourth,
        _ => return None,
    })
}

/// Rests that together last a bar of `time`, longest first, in the values
/// Power Tab has (whole to sixty-fourth): a whole rest in 4/4, a dotted
/// half in 3/4, a half and an eighth in 5/8, a dotted whole, a whole and a
/// quarter in 11/4. Time signatures count in powers of two, so a bar is always
/// made of plain or dotted values.
pub(crate) fn rests(time: TimeSignature) -> Vec<Beat> {
    const VALUES: [NoteValue; 7] = [
        NoteValue::Whole,
        NoteValue::Half,
        NoteValue::Quarter,
        NoteValue::Eighth,
        NoteValue::Sixteenth,
        NoteValue::ThirtySecond,
        NoteValue::SixtyFourth,
    ];
    let mut left = time.bar_length().unwrap_or(Ratio::ONE);
    let mut out = Vec::new();
    while left > Ratio::ZERO {
        let Some(value) = VALUES.iter().copied().find(|v| v.length() <= left) else {
            break;
        };
        let dotted = Duration {
            dots: 1,
            ..Duration::new(value)
        };
        let duration = match dotted.length() {
            Some(l) if l <= left => dotted,
            _ => Duration::new(value),
        };
        let Some(next) = duration.length().and_then(|l| left.checked_sub(l)) else {
            break;
        };
        left = next;
        out.push(Beat {
            kind: BeatKind::Rest,
            duration,
            ..Beat::default()
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lengths(beats: &[Beat]) -> Vec<(NoteValue, u8)> {
        beats
            .iter()
            .map(|b| (b.duration.value, b.duration.dots))
            .collect()
    }

    #[test]
    fn rests_fill_the_bar() {
        let t = |numerator, denominator| TimeSignature {
            numerator,
            denominator,
        };
        assert_eq!(lengths(&rests(t(4, 4))), [(NoteValue::Whole, 0)]);
        assert_eq!(lengths(&rests(t(3, 4))), [(NoteValue::Half, 1)]);
        assert_eq!(
            lengths(&rests(t(5, 8))),
            [(NoteValue::Half, 0), (NoteValue::Eighth, 0)]
        );
        assert_eq!(
            lengths(&rests(t(11, 4))),
            [
                (NoteValue::Whole, 1),
                (NoteValue::Whole, 0),
                (NoteValue::Quarter, 0)
            ]
        );
        assert!(rests(t(4, 4)).iter().all(|b| b.kind == BeatKind::Rest));
    }
}
