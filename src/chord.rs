// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors
// Ported in part from Power Tab Editor 2 (github.com/powertab/powertabeditor),
// Copyright (C) Cameron White and the Power Tab Editor contributors,
// GPL-3.0-or-later.

//! Chord names as text, from Power Tab's chord names: a tonic, a formula
//! (major, minor, seventh …), modifications (sus4, add9, b5 …) and a bass
//! note, as Power Tab Editor 2's `ChordName::buildDescription` writes them,
//! with `#` for a raised step where it writes `+`, so that OxiGuitar's
//! chord tools read the name.

use crate::ptb::ChordName;

/// The letters, from C.
const LETTERS: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];

/// The note a Power Tab key names: its letter (0 for C … 6 for B) and its
/// alteration (-2 to 2). Keys 0 to 11 are C, C#, D, Eb, E, F, F#, G, Ab, A,
/// Bb and B; the variation spells it with the letter above (up, 2) or
/// below (down, 0) instead, as Power Tab Editor 2's `convertKey`: the up
/// variation of D is E double flat, the down one C double sharp.
pub(crate) fn spell(key: u8, variation: u8) -> (u8, i8) {
    // Each key's letter and alteration as written by default.
    const DEFAULT: [(u8, i8); 12] = [
        (0, 0),
        (0, 1),
        (1, 0),
        (2, -1),
        (2, 0),
        (3, 0),
        (3, 1),
        (4, 0),
        (5, -1),
        (5, 0),
        (6, -1),
        (6, 0),
    ];
    let (letter, alter) = DEFAULT[usize::from(key % 12)];
    // The semitones above C of each letter.
    const NATURAL: [i8; 7] = [0, 2, 4, 5, 7, 9, 11];
    let pitch = NATURAL[usize::from(letter)] + alter;
    let respelled = |letter: u8| {
        let mut alter = pitch - NATURAL[usize::from(letter)];
        // Across the octave: B sharp is C, C flat is B.
        if alter > 6 {
            alter -= 12;
        } else if alter < -6 {
            alter += 12;
        }
        (letter, alter)
    };
    match variation {
        2 => respelled((letter + 1) % 7),
        0 => respelled((letter + 6) % 7),
        _ => (letter, alter),
    }
}

/// The note's name: a letter and its accidentals.
fn note_name(key: u8, variation: u8) -> String {
    let (letter, alter) = spell(key, variation);
    let accidentals = match alter {
        -2 => "bb",
        -1 => "b",
        1 => "#",
        2 => "x",
        _ => "",
    };
    format!("{}{accidentals}", LETTERS[usize::from(letter)])
}

/// The chord's name, such as "F#maj7add9#11/Bb" or "(Am)".
pub(crate) fn name(chord: ChordName) -> String {
    // Major, minor, augmented, diminished, power chord, 6, m6, 7, maj7, m7,
    // augmented 7th, diminished 7th, minor-major 7th, half-diminished.
    const FORMULAS: [&str; 14] = [
        "", "m", "+", "°", "5", "6", "m6", "7", "maj7", "m7", "+7", "°7", "m/maj7", "m7b5",
    ];
    // The modifications in the order they are written, by their bit:
    // sus2, sus4, add2, add4, add6, add9, add11, b13, #11, b9, #9, b5, #5.
    const MODIFICATIONS: [(u16, &str); 13] = [
        (0x4000, "sus2"),
        (0x8000, "sus4"),
        (0x08, "add2"),
        (0x10, "add4"),
        (0x20, "add6"),
        (0x40, "add9"),
        (0x80, "add11"),
        (0x2000, "b13"),
        (0x1000, "#11"),
        (0x400, "b9"),
        (0x800, "#9"),
        (0x100, "b5"),
        (0x200, "#5"),
    ];
    let mut out = String::new();
    if chord.no_chord() {
        out.push_str("N.C.");
        if !chord.brackets() {
            return out;
        }
    }
    if chord.brackets() {
        out.push('(');
    }
    let (tonic, tonic_variation) = chord.tonic();
    out.push_str(&note_name(tonic, tonic_variation));
    let mut formula = FORMULAS
        .get(usize::from(chord.formula & 0x0f))
        .copied()
        .unwrap_or("")
        .to_owned();
    // An extension replaces the seventh: 9, maj9, m11, 13 …
    let m = chord.modifications;
    for (bit, number) in [(0x04, "13"), (0x02, "11"), (0x01, "9")] {
        if m & bit != 0 {
            formula = formula.replacen('7', number, 1);
            break;
        }
    }
    out.push_str(&formula);
    for (bit, text) in MODIFICATIONS {
        if m & bit != 0 {
            out.push_str(text);
        }
    }
    let bass = chord.bass();
    if bass != (tonic, tonic_variation) && spell(bass.0, bass.1) != spell(tonic, tonic_variation) {
        out.push('/');
        out.push_str(&note_name(bass.0, bass.1));
    }
    if chord.brackets() {
        out.push(')');
    }
    out
}

/// The Power Tab key (0 for C … 11 for B) and variation of a note name
/// such as "F#" or "Ebb": the variation says which letter spells it, as
/// [`spell`] reads it back. The rest of `text` after the name.
fn parse_note(text: &str) -> Option<(u8, u8, &str)> {
    const NATURAL: [i8; 7] = [0, 2, 4, 5, 7, 9, 11];
    let mut chars = text.chars();
    let first = chars.next()?;
    let letter = LETTERS.iter().position(|&l| l == first)? as u8;
    let mut rest = chars.as_str();
    let mut alter = 0i8;
    loop {
        if let Some(r) = rest
            .strip_prefix('#')
            .or_else(|| rest.strip_prefix('\u{266f}'))
        {
            alter += 1;
            rest = r;
        } else if let Some(r) = rest.strip_prefix('x') {
            alter += 2;
            rest = r;
        } else if let Some(r) = rest
            .strip_prefix('b')
            .or_else(|| rest.strip_prefix('\u{266d}'))
            // "b" before a digit is an alteration of the chord ("C7b9"),
            // not of the note: only taken right after the letter.
            .filter(|_| alter <= 0)
        {
            alter -= 1;
            rest = r;
        } else {
            break;
        }
        if alter.abs() > 2 {
            return None;
        }
    }
    let key = (NATURAL[usize::from(letter)] + alter).rem_euclid(12) as u8;
    let variation = (0..3u8).find(|&v| spell(key, v) == (letter, alter))?;
    Some((key, variation, rest))
}

/// The chord name a text names, when it is one Power Tab can hold: a
/// tonic, one of its fourteen formulas (extended to 9, 11 or 13), its
/// modifications (sus2, sus4, add2 … #5) and a bass note, in brackets or
/// not, or "N.C.". The names [`name`] writes, and the usual spellings
/// besides ("dim", "aug", "min", "-", "M7", "m(maj7)", "sus").
pub(crate) fn parse(text: &str) -> Option<ChordName> {
    let text = text.trim();
    let (text, brackets) = match text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(inner) => (inner.trim(), true),
        None => (text, false),
    };
    let flags = if brackets { 0x20 } else { 0 };
    if text == "N.C." || text == "NC" {
        return Some(ChordName {
            key: 0x1101,
            formula: 0x10 | flags,
            modifications: 0,
            extra: 0,
        });
    }
    let (tonic, tonic_variation, mut rest) = parse_note(text)?;
    // Formulas and extensions, longest first: (text, formula, extension).
    const FORMULAS: [(&str, u8, u16); 34] = [
        ("m(maj7)", 12, 0),
        ("m/maj7", 12, 0),
        ("mmaj7", 12, 0),
        ("m7b5", 13, 0),
        ("maj13", 8, 0x04),
        ("maj11", 8, 0x02),
        ("maj9", 8, 0x01),
        ("maj7", 8, 0),
        ("dim7", 11, 0),
        ("aug7", 10, 0),
        ("m13", 9, 0x04),
        ("m11", 9, 0x02),
        ("m9", 9, 0x01),
        ("m7", 9, 0),
        ("m6", 6, 0),
        ("M7", 8, 0),
        ("°7", 11, 0),
        ("+7", 10, 0),
        ("dim", 3, 0),
        ("aug", 2, 0),
        ("min", 1, 0),
        ("13", 7, 0x04),
        ("11", 7, 0x02),
        ("9", 7, 0x01),
        ("7", 7, 0),
        ("6", 5, 0),
        ("5", 4, 0),
        ("°", 3, 0),
        ("+", 2, 0),
        ("m", 1, 0),
        ("-", 1, 0),
        ("maj", 0, 0),
        ("M", 0, 0),
        ("", 0, 0),
    ];
    let (formula, mut modifications) = FORMULAS.iter().find_map(|&(t, f, m)| {
        let r = rest.strip_prefix(t)?;
        // "m" must not be the start of "maj".
        (!(t == "m" && r.starts_with("aj"))).then(|| {
            rest = r;
            (f, m)
        })
    })?;
    const MODIFICATIONS: [(&str, u16); 18] = [
        ("sus2", 0x4000),
        ("sus4", 0x8000),
        ("sus", 0x8000),
        ("add2", 0x08),
        ("add4", 0x10),
        ("add6", 0x20),
        ("add9", 0x40),
        ("add11", 0x80),
        ("b13", 0x2000),
        ("#11", 0x1000),
        ("+11", 0x1000),
        ("b9", 0x400),
        ("#9", 0x800),
        ("+9", 0x800),
        ("b5", 0x100),
        ("#5", 0x200),
        ("+5", 0x200),
        ("-5", 0x100),
    ];
    let mut bass = (tonic, tonic_variation);
    loop {
        rest = rest.trim_start_matches(['(', ')', ',', ' ']);
        if rest.is_empty() {
            break;
        }
        if let Some(r) = rest.strip_prefix('/') {
            let (key, variation, r) = parse_note(r)?;
            bass = (key, variation);
            rest = r;
            continue;
        }
        // Longest first, so add11 isn't read as add1 and 1.
        let mut matched: Vec<&(&str, u16)> = MODIFICATIONS
            .iter()
            .filter(|(t, _)| rest.starts_with(t))
            .collect();
        matched.sort_by_key(|(t, _)| std::cmp::Reverse(t.len()));
        let &(t, bit) = *matched.first()?;
        modifications |= bit;
        rest = &rest[t.len()..];
    }
    Some(ChordName {
        key: (u16::from(tonic_variation) << 12)
            | (u16::from(tonic) << 8)
            | (u16::from(bass.1) << 4)
            | u16::from(bass.0),
        formula: formula | flags,
        modifications,
        extra: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(tonic: (u8, u8), bass: (u8, u8), formula: u8, modifications: u16) -> ChordName {
        ChordName {
            key: (u16::from(tonic.1) << 12)
                | (u16::from(tonic.0) << 8)
                | (u16::from(bass.1) << 4)
                | u16::from(bass.0),
            formula,
            modifications,
            extra: 0,
        }
    }

    #[test]
    fn variations_spell_the_key_with_the_next_letter() {
        assert_eq!(spell(2, 1), (1, 0), "D");
        assert_eq!(spell(2, 2), (2, -2), "E double flat");
        assert_eq!(spell(2, 0), (0, 2), "C double sharp");
        assert_eq!(spell(1, 2), (1, -1), "D flat");
        assert_eq!(spell(0, 0), (6, 1), "B sharp");
        assert_eq!(spell(11, 2), (0, -1), "C flat");
    }

    #[test]
    fn names_read_back() {
        for name in [
            "Am",
            "G9",
            "Asus2",
            "C/F",
            "(F#maj7add9#11/Bb)",
            "N.C.",
            "Ebm7b5",
            "Bb7b9",
            "Dm/maj7",
            "C+",
            "C°7",
            "F#m11",
            "Gadd9",
            "D5",
            "Cmaj13",
            "E7#9",
        ] {
            let c = parse(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(self::name(c), name);
        }
        // The usual other spellings.
        assert_eq!(parse("Cdim").map(self::name).as_deref(), Some("C°"));
        assert_eq!(
            parse("Cm(maj7)").map(self::name).as_deref(),
            Some("Cm/maj7")
        );
        assert_eq!(parse("C7sus").map(self::name).as_deref(), Some("C7sus4"));
        assert_eq!(
            parse("Cmaj7(#11)").map(self::name).as_deref(),
            Some("Cmaj7#11")
        );
        assert_eq!(parse("Cmin").map(self::name).as_deref(), Some("Cm"));
        // What Power Tab can't hold.
        for name in ["", "H7", "C7alt", "Cmaj7#13", "X"] {
            assert!(parse(name).is_none(), "{name}");
        }
    }

    #[test]
    fn names() {
        // Power Tab Editor 2's chordtext.ptb: F# maj7 add9 #11 over B flat,
        // in brackets.
        let c = ChordName {
            formula: 8 | 0x20,
            ..chord((6, 1), (10, 1), 0, 0x40 | 0x1000)
        };
        assert_eq!(name(c), "(F#maj7add9#11/Bb)");
        assert_eq!(name(chord((9, 1), (9, 1), 1, 0)), "Am");
        assert_eq!(name(chord((7, 1), (7, 1), 7, 0x01)), "G9");
        assert_eq!(name(chord((9, 1), (9, 1), 0, 0x4000)), "Asus2");
        assert_eq!(name(chord((0, 1), (5, 1), 0, 0)), "C/F");
        let nc = ChordName {
            formula: 0x10,
            ..chord((0, 1), (0, 1), 0, 0)
        };
        assert_eq!(name(nc), "N.C.");
    }
}
