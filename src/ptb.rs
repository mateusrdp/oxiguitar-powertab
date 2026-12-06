// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors
// Ported in part from Power Tab Editor 2 (github.com/powertab/powertabeditor),
// Copyright (C) Cameron White and the Power Tab Editor contributors,
// GPL-3.0-or-later.

//! A Power Tab file as it is stored: the header, then two scores (guitar
//! and bass), each a list of guitars, chord diagrams, floating texts,
//! guitar-ins, tempo markers, dynamics, alternate endings and systems
//! (lines of music, each with barlines and staves of positions and notes).
//!
//! Ported from Power Tab Editor 2's reader (`source/formats/powertab_old/
//! powertabdocument/`, GPL-3.0-or-later, Cameron White and contributors,
//! itself from Brad Larsen's Power Tab Editor 1.7): the same fields in the
//! same order, the bit fields kept as stored and read by the methods below.
//! Files of versions 1.0 and 1.0.2 store a few things differently; they are
//! turned into 1.7's form while reading, as Power Tab Editor 2 does.
//!
//! The fonts and page settings after the two scores are not read: nothing
//! in OxiGuitar's score holds them. [`write`] writes a file back in 1.7's
//! form, as Power Tab Editor 2's `Serialize` functions do, with Power Tab
//! Editor's default fonts and settings.

use crate::out::Out;
use crate::stream::{Result, Stream};

/// "ptab", the first four bytes of every Power Tab file.
pub(crate) const MARKER: &[u8; 4] = b"ptab";

/// The file versions: 1.0, 1.0.2, 1.5 and 1.7.
pub(crate) const VERSION_1_0: u16 = 1;
pub(crate) const VERSION_1_0_2: u16 = 2;
pub(crate) const VERSION_1_5: u16 = 3;
pub(crate) const VERSION_1_7: u16 = 4;

/// A whole file.
#[derive(Debug, Default)]
pub(crate) struct Document {
    pub(crate) header: Header,
    /// The guitar score, then the bass score.
    pub(crate) scores: [Score; 2],
}

/// The song's or lesson's texts.
#[derive(Debug, Default)]
pub(crate) struct Header {
    /// A lesson rather than a song.
    pub(crate) lesson: bool,
    pub(crate) title: String,
    pub(crate) artist: String,
    /// The album, film or bootleg the song was released on.
    pub(crate) release: String,
    pub(crate) composer: String,
    pub(crate) lyricist: String,
    pub(crate) arranger: String,
    pub(crate) guitar_transcriber: String,
    pub(crate) bass_transcriber: String,
    pub(crate) copyright: String,
    pub(crate) lyrics: String,
    pub(crate) guitar_notes: String,
    pub(crate) bass_notes: String,
    /// A lesson's subtitle.
    pub(crate) subtitle: String,
}

/// One of the two scores.
#[derive(Debug, Default)]
pub(crate) struct Score {
    pub(crate) guitars: Vec<Guitar>,
    pub(crate) chord_diagrams: Vec<ChordDiagram>,
    pub(crate) floating_texts: Vec<FloatingText>,
    pub(crate) guitar_ins: Vec<GuitarIn>,
    pub(crate) tempo_markers: Vec<TempoMarker>,
    pub(crate) dynamics: Vec<Dynamic>,
    pub(crate) alternate_endings: Vec<SystemSymbol>,
    pub(crate) systems: Vec<System>,
}

/// A guitar (a player): its sound and its tuning.
#[derive(Debug, Default)]
pub(crate) struct Guitar {
    /// Its number in the score, from 0: the bit guitar-ins name it by.
    pub(crate) number: u8,
    pub(crate) description: String,
    /// General MIDI program.
    pub(crate) preset: u8,
    pub(crate) initial_volume: u8,
    /// 0 (left) to 127 (right), 64 the middle.
    pub(crate) pan: u8,
    pub(crate) capo: u8,
    pub(crate) tuning: Tuning,
}

/// A tuning: open-string pitches, highest string first.
#[derive(Debug, Default)]
pub(crate) struct Tuning {
    pub(crate) data: u8,
    pub(crate) notes: Vec<u8>,
}

impl Tuning {
    /// Semitones the standard notation is written above the sound.
    pub(crate) fn notation_offset(&self) -> i8 {
        let value = ((self.data & 0x7e) >> 1) as i8;
        if self.data & 0x80 != 0 { -value } else { value }
    }
}

/// A chord name: tonic, formula, modifications and bass note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChordName {
    pub(crate) key: u16,
    pub(crate) formula: u8,
    pub(crate) modifications: u16,
    pub(crate) extra: u8,
}

impl ChordName {
    /// The tonic: a key from 0 (C) to 11 (B) and its variation (0 down,
    /// 1 as is, 2 up).
    pub(crate) fn tonic(self) -> (u8, u8) {
        (
            ((self.key & 0xf00) >> 8) as u8,
            ((self.key & 0x3000) >> 12) as u8,
        )
    }

    /// The bass note, as [`ChordName::tonic`].
    pub(crate) fn bass(self) -> (u8, u8) {
        ((self.key & 0xf) as u8, ((self.key & 0x30) >> 4) as u8)
    }

    pub(crate) fn no_chord(self) -> bool {
        self.formula & 0x10 != 0
    }

    pub(crate) fn brackets(self) -> bool {
        self.formula & 0x20 != 0
    }
}

/// A chord diagram of the score.
#[derive(Debug, Default)]
pub(crate) struct ChordDiagram {
    pub(crate) name: ChordName,
    pub(crate) top_fret: u8,
    /// Fret per string, highest string first; 0xfe for a muted string.
    pub(crate) frets: Vec<u8>,
}

/// Text placed anywhere on the page.
#[derive(Debug, Default)]
pub(crate) struct FloatingText {
    pub(crate) text: String,
    pub(crate) rect: Rect,
}

/// A rectangle on the page.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Rect {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

/// Which guitars play a staff, and the rhythm slashes, from a position on.
#[derive(Debug, Default)]
pub(crate) struct GuitarIn {
    pub(crate) system: u16,
    pub(crate) staff: u8,
    pub(crate) position: u8,
    pub(crate) data: u16,
}

impl GuitarIn {
    /// The guitars put on the staff, a bit each (bit 0 is guitar 0).
    pub(crate) fn staff_guitars(&self) -> u8 {
        (self.data >> 8) as u8
    }

    /// The guitars put on the rhythm slashes.
    pub(crate) fn slash_guitars(&self) -> u8 {
        (self.data & 0xff) as u8
    }
}

/// A tempo marker.
#[derive(Debug, Default)]
pub(crate) struct TempoMarker {
    pub(crate) symbol: SystemSymbol,
    pub(crate) description: String,
}

/// The tempo marker kinds.
pub(crate) const TEMPO_STANDARD: u8 = 1;
pub(crate) const TEMPO_LISTESSO: u8 = 2;
pub(crate) const TEMPO_ALTERATION: u8 = 3;

impl TempoMarker {
    pub(crate) fn kind(&self) -> u8 {
        ((self.symbol.data & 0x1800_0000) >> 27) as u8
    }

    /// The beat the speed counts: 0 half, 1 dotted half, 2 quarter … 9
    /// dotted thirty-second.
    pub(crate) fn beat_type(&self) -> u8 {
        ((self.symbol.data & 0x0780_0000) >> 23) as u8
    }

    /// 0 none, 1 eighths, 2 sixteenths, 3 and 4 off again.
    pub(crate) fn triplet_feel(&self) -> u8 {
        ((self.symbol.data & 0x7_0000) >> 16) as u8
    }

    pub(crate) fn beats_per_minute(&self) -> u16 {
        (self.symbol.data & 0xffff) as u16
    }
}

/// A dynamic: a staff's volume, the rhythm slashes' volume, or both.
#[derive(Debug, Default)]
pub(crate) struct Dynamic {
    pub(crate) system: u16,
    pub(crate) staff: u8,
    pub(crate) position: u8,
    pub(crate) data: u16,
}

/// A volume that isn't set.
pub(crate) const VOLUME_NOT_SET: u8 = 0xff;

impl Dynamic {
    pub(crate) fn staff_volume(&self) -> u8 {
        (self.data >> 8) as u8
    }

    pub(crate) fn slash_volume(&self) -> u8 {
        (self.data & 0xff) as u8
    }
}

/// Something at a position of a system: an alternate ending, or the place
/// of a tempo marker.
#[derive(Debug, Default)]
pub(crate) struct SystemSymbol {
    pub(crate) system: u16,
    pub(crate) position: u8,
    pub(crate) data: u32,
}

impl SystemSymbol {
    /// An alternate ending's numbers, a bit each (bit 0 is ending 1), up to 8.
    pub(crate) fn ending_numbers(&self) -> u16 {
        ((self.data >> 16) & 0xff) as u16
    }
}

/// A line of music.
#[derive(Debug, Default)]
pub(crate) struct System {
    pub(crate) rect: Rect,
    pub(crate) position_spacing: u8,
    /// The barline the system starts with, at position 0.
    pub(crate) start_bar: Barline,
    /// The barline it ends with, after its last position.
    pub(crate) end_bar: Barline,
    pub(crate) directions: Vec<Direction>,
    pub(crate) chord_texts: Vec<ChordText>,
    pub(crate) rhythm_slashes: Vec<RhythmSlash>,
    pub(crate) staves: Vec<Staff>,
    /// The barlines inside the system.
    pub(crate) barlines: Vec<Barline>,
}

/// A barline, with the key and time signatures and rehearsal sign that
/// start at it.
#[derive(Clone, Debug)]
pub(crate) struct Barline {
    pub(crate) position: u8,
    pub(crate) data: u8,
    pub(crate) key: u8,
    pub(crate) time: TimeSignature,
    pub(crate) rehearsal_letter: i8,
    pub(crate) rehearsal_text: String,
}

/// A rehearsal sign that isn't set.
pub(crate) const NO_REHEARSAL_SIGN: i8 = 0x7f;

impl Default for Barline {
    /// A plain barline at position 0, in C major, 4/4, with no rehearsal
    /// sign.
    fn default() -> Self {
        Barline {
            position: 0,
            data: 0,
            key: 0,
            time: TimeSignature::default(),
            rehearsal_letter: NO_REHEARSAL_SIGN,
            rehearsal_text: String::new(),
        }
    }
}

pub(crate) const KEY_SHOWN: u8 = 0x10;
pub(crate) const KEY_MINOR: u8 = 0x40;

/// The barline kinds.
pub(crate) const BAR_DOUBLE: u8 = 1;
pub(crate) const BAR_REPEAT_START: u8 = 3;
pub(crate) const BAR_REPEAT_END: u8 = 4;
pub(crate) const BAR_DOUBLE_FINE: u8 = 5;

impl Barline {
    /// 0 plain, 1 double, 2 free time, 3 repeat start, 4 repeat end, 5
    /// double bar fine.
    pub(crate) fn kind(&self) -> u8 {
        (self.data & 0xe0) >> 5
    }

    /// How many times a repeat end plays its section, in all.
    pub(crate) fn repeat_count(&self) -> u8 {
        self.data & 0x1f
    }

    /// The rehearsal sign's letter, if it has one.
    pub(crate) fn rehearsal_letter(&self) -> Option<char> {
        u8::try_from(self.rehearsal_letter)
            .ok()
            .map(char::from)
            .filter(char::is_ascii_uppercase)
    }

    /// Sharps (positive) or flats (negative).
    pub(crate) fn key_fifths(&self) -> i8 {
        let n = (self.key & 0x0f) as i8;
        if n > 7 { -(n - 7) } else { n }
    }

    pub(crate) fn key_minor(&self) -> bool {
        self.key & KEY_MINOR != 0
    }

    /// The key signature is shown here: it starts here. One that isn't
    /// shown repeats the key in force.
    pub(crate) fn key_shown(&self) -> bool {
        self.key & KEY_SHOWN != 0
    }
}

/// A time signature.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TimeSignature {
    pub(crate) data: u32,
    /// The beats the metronome counts in a bar.
    pub(crate) pulses: u8,
}

impl Default for TimeSignature {
    /// 4/4, as Power Tab Editor's default.
    fn default() -> Self {
        TimeSignature {
            data: 0x1a01_8000,
            pulses: 4,
        }
    }
}

impl TimeSignature {
    fn common(self) -> bool {
        self.data & 0x40_0000 != 0
    }

    fn cut(self) -> bool {
        self.data & 0x80_0000 != 0
    }

    /// The time signature is shown here: it starts here. One that isn't
    /// shown repeats the time in force.
    pub(crate) fn shown(self) -> bool {
        self.data & 0x10_0000 != 0
    }

    pub(crate) fn beats(self) -> u8 {
        if self.common() {
            4
        } else if self.cut() {
            2
        } else {
            ((self.data & 0xf800_0000) >> 27) as u8 + 1
        }
    }

    pub(crate) fn beat_value(self) -> u8 {
        if self.common() {
            4
        } else if self.cut() {
            2
        } else {
            1 << ((self.data & 0x0700_0000) >> 24)
        }
    }
}

/// A navigation sign or jump at a position.
#[derive(Debug, Default)]
pub(crate) struct Direction {
    pub(crate) position: u8,
    /// Each symbol's kind in the high byte.
    pub(crate) symbols: Vec<u16>,
}

/// A chord name above a position.
#[derive(Debug, Default)]
pub(crate) struct ChordText {
    pub(crate) position: u8,
    pub(crate) name: ChordName,
}

/// A rhythm slash: a strummed rhythm above the staves, played with the
/// chord named above it (or a single note).
#[derive(Debug, Default)]
pub(crate) struct RhythmSlash {
    pub(crate) position: u8,
    pub(crate) beaming: u8,
    pub(crate) data: u32,
}

impl RhythmSlash {
    pub(crate) fn duration(&self) -> u8 {
        1 << ((self.data & 0xe0_0000) >> 21).min(6)
    }

    pub(crate) fn flag(&self, flag: u32) -> bool {
        self.data & flag != 0
    }

    /// A single note's string (0 the highest) and fret.
    pub(crate) fn single_note(&self) -> Option<(u8, u8)> {
        self.flag(SLASH_SINGLE_NOTE).then_some((
            ((self.data & 0x0700_0000) >> 24) as u8,
            ((self.data & 0xf800_0000) >> 27) as u8,
        ))
    }

    pub(crate) fn triplet(&self) -> u8 {
        self.beaming & 0xe0
    }
}

pub(crate) const SLASH_DOTTED: u32 = 0x01;
pub(crate) const SLASH_DOUBLE_DOTTED: u32 = 0x02;
pub(crate) const SLASH_REST: u32 = 0x04;
pub(crate) const SLASH_TIED: u32 = 0x08;
pub(crate) const SLASH_MUTED: u32 = 0x10;
pub(crate) const SLASH_STACCATO: u32 = 0x20;
pub(crate) const SLASH_SINGLE_NOTE: u32 = 0x40;
pub(crate) const SLASH_PICK_UP: u32 = 0x80;
pub(crate) const SLASH_PICK_DOWN: u32 = 0x100;
pub(crate) const SLASH_ARPEGGIO_UP: u32 = 0x200;
pub(crate) const SLASH_ARPEGGIO_DOWN: u32 = 0x400;
pub(crate) const SLASH_MARCATO: u32 = 0x2000;
pub(crate) const SLASH_SFORZANDO: u32 = 0x4000;
pub(crate) const SLASH_IN_FROM_ABOVE: u32 = 0x8000;
pub(crate) const SLASH_IN_FROM_BELOW: u32 = 0x1_0000;
pub(crate) const SLASH_OUT_DOWN: u32 = 0x2_0000;
pub(crate) const SLASH_OUT_UP: u32 = 0x4_0000;
pub(crate) const SLASH_TRIPLET_START: u8 = 0x20;
pub(crate) const SLASH_TRIPLET_END: u8 = 0x80;

/// A staff: a clef, a tablature of some strings, and two voices.
#[derive(Debug, Default)]
pub(crate) struct Staff {
    pub(crate) data: u8,
    pub(crate) voices: [Vec<Position>; 2],
}

impl Staff {
    pub(crate) fn bass_clef(&self) -> bool {
        (self.data & 0xf0) >> 4 == 1
    }

    pub(crate) fn string_count(&self) -> u8 {
        self.data & 0x0f
    }
}

/// A position of a voice: a note, chord or rest, with its duration and
/// effects.
#[derive(Debug, Default)]
pub(crate) struct Position {
    pub(crate) position: u8,
    pub(crate) beaming: u16,
    pub(crate) data: u32,
    pub(crate) complex: Vec<u32>,
    pub(crate) notes: Vec<Note>,
}

pub(crate) const POS_DOTTED: u32 = 0x01;
pub(crate) const POS_DOUBLE_DOTTED: u32 = 0x02;
pub(crate) const POS_REST: u32 = 0x04;
pub(crate) const POS_VIBRATO: u32 = 0x08;
pub(crate) const POS_WIDE_VIBRATO: u32 = 0x10;
pub(crate) const POS_ARPEGGIO_UP: u32 = 0x20;
pub(crate) const POS_ARPEGGIO_DOWN: u32 = 0x40;
pub(crate) const POS_PICK_UP: u32 = 0x80;
pub(crate) const POS_PICK_DOWN: u32 = 0x100;
pub(crate) const POS_STACCATO: u32 = 0x200;
pub(crate) const POS_MARCATO: u32 = 0x400;
pub(crate) const POS_SFORZANDO: u32 = 0x800;
pub(crate) const POS_TREMOLO_PICKING: u32 = 0x1000;
pub(crate) const POS_PALM_MUTING: u32 = 0x2000;
pub(crate) const POS_TAP: u32 = 0x4000;
pub(crate) const POS_APPOGGIATURA: u32 = 0x8000;
pub(crate) const POS_ACCIACCATURA: u32 = 0x1_0000;
pub(crate) const POS_TRIPLET_FEEL: u32 = 0x6_0000;
pub(crate) const POS_LET_RING: u32 = 0x8_0000;
pub(crate) const POS_FERMATA: u32 = 0x10_0000;
pub(crate) const POS_GROUP_START: u32 = 0x20_0000;
pub(crate) const POS_GROUP_MIDDLE: u32 = 0x40_0000;
pub(crate) const POS_GROUP_END: u32 = 0x80_0000;

/// The kinds of a position's complex symbols.
pub(crate) const SYMBOL_VOLUME_SWELL: u8 = b'a';
pub(crate) const SYMBOL_TREMOLO_BAR: u8 = b'c';
pub(crate) const SYMBOL_MULTIBAR_REST: u8 = b'j';

/// The kinds of a note's complex symbols.
pub(crate) const SYMBOL_SLIDE: u8 = b'd';
pub(crate) const SYMBOL_BEND: u8 = b'e';
pub(crate) const SYMBOL_TAPPED_HARMONIC: u8 = b'f';
pub(crate) const SYMBOL_TRILL: u8 = b'g';
pub(crate) const SYMBOL_ARTIFICIAL_HARMONIC: u8 = b'h';

/// The complex symbol of kind `kind` among `symbols`: its kind is the
/// highest byte.
pub(crate) fn symbol(symbols: &[u32], kind: u8) -> Option<u32> {
    symbols.iter().copied().find(|s| (s >> 24) as u8 == kind)
}

impl Position {
    pub(crate) fn flag(&self, flag: u32) -> bool {
        self.data & flag != 0
    }

    /// 1 whole, 2 half … 64 sixty-fourth.
    pub(crate) fn duration(&self) -> u8 {
        (self.data >> 24) as u8
    }

    /// An irregular group's notes played and the notes they are played in
    /// the time of.
    pub(crate) fn group(&self) -> (u8, u8) {
        (
            ((self.beaming & 0x78) >> 3) as u8 + 1,
            (self.beaming & 0x07) as u8 + 1,
        )
    }

    /// A multibar rest's bar count.
    pub(crate) fn multibar_rest(&self) -> Option<u8> {
        symbol(&self.complex, SYMBOL_MULTIBAR_REST).map(|s| (s & 0xff) as u8)
    }
}

/// A note: a string and fret, with its effects.
#[derive(Debug, Default)]
pub(crate) struct Note {
    pub(crate) string_data: u8,
    pub(crate) simple: u16,
    pub(crate) complex: Vec<u32>,
}

pub(crate) const NOTE_TIED: u16 = 0x01;
pub(crate) const NOTE_MUTED: u16 = 0x02;
pub(crate) const NOTE_HAMMER_ON: u16 = 0x08;
pub(crate) const NOTE_PULL_OFF: u16 = 0x10;
pub(crate) const NOTE_NOWHERE: u16 = 0x20;
pub(crate) const NOTE_NATURAL_HARMONIC: u16 = 0x40;
pub(crate) const NOTE_GHOST: u16 = 0x80;
pub(crate) const NOTE_8VA: u16 = 0x100;
pub(crate) const NOTE_15MA: u16 = 0x200;
pub(crate) const NOTE_8VB: u16 = 0x400;
pub(crate) const NOTE_15MB: u16 = 0x800;

impl Note {
    /// The string, 0 for the highest.
    pub(crate) fn string(&self) -> u8 {
        (self.string_data & 0xe0) >> 5
    }

    pub(crate) fn fret(&self) -> u8 {
        self.string_data & 0x1f
    }

    pub(crate) fn flag(&self, flag: u16) -> bool {
        self.simple & flag != 0
    }
}

/// Reads a whole file.
pub(crate) fn read(data: &[u8]) -> Result<Document> {
    let mut s = Stream::new(data);
    if s.bytes(4).ok() != Some(&MARKER[..]) {
        return Err("not a Power Tab file: it doesn't start with \"ptab\"".to_owned());
    }
    let version = s.u16()?;
    if !(VERSION_1_0..=VERSION_1_7).contains(&version) {
        return Err(format!(
            "a Power Tab file of an unknown version ({version}): versions 1.0 to 1.7 are read"
        ));
    }
    let header = read_header(&mut s, version)?;
    let guitar = read_score(&mut s, version)?;
    let bass = read_score(&mut s, version)?;
    Ok(Document {
        header,
        scores: [guitar, bass],
    })
}

fn read_header(s: &mut Stream<'_>, version: u16) -> Result<Header> {
    let mut h = Header::default();
    if version == VERSION_1_7 {
        let file_type = s.u8()?;
        match file_type {
            0 => {
                let _content_type = s.u8()?;
                h.title = s.string()?;
                h.artist = s.string()?;
                match s.u8()? {
                    // Public audio: its kind, title, year and whether live.
                    0 => {
                        let _kind = s.u8()?;
                        h.release = s.string()?;
                        let _year = s.u16()?;
                        let _live = s.u8()?;
                    }
                    // Public video: title and whether live.
                    1 => {
                        h.release = s.string()?;
                        let _live = s.u8()?;
                    }
                    // Bootleg: title, month, day, year.
                    2 => {
                        h.release = s.string()?;
                        s.bytes(6)?;
                    }
                    _ => {}
                }
                // 0: the author is known; 1: traditional.
                if s.u8()? == 0 {
                    h.composer = s.string()?;
                    h.lyricist = s.string()?;
                }
                h.arranger = s.string()?;
                h.guitar_transcriber = s.string()?;
                h.bass_transcriber = s.string()?;
                h.copyright = s.string()?;
                h.lyrics = s.string()?;
                h.guitar_notes = s.string()?;
                h.bass_notes = s.string()?;
            }
            1 => {
                h.lesson = true;
                h.title = s.string()?;
                h.subtitle = s.string()?;
                let _style = s.u16()?;
                let _level = s.u8()?;
                h.composer = s.string()?;
                h.guitar_notes = s.string()?;
                h.copyright = s.string()?;
            }
            other => return Err(format!("an unknown kind of Power Tab file ({other})")),
        }
        return Ok(h);
    }
    // Versions 1.0 to 1.5: a song, always.
    h.title = s.string()?;
    h.artist = s.string()?;
    let _released_on = s.u8()?;
    h.release = s.string()?;
    let _live = s.u8()?;
    h.composer = s.string()?;
    h.lyricist = s.string()?;
    h.arranger = s.string()?;
    if version != VERSION_1_5 {
        h.guitar_transcriber = s.string()?;
    }
    let _year = s.u16()?;
    if s.u8()? == 1 {
        // Traditional: no author.
        h.composer.clear();
        h.lyricist.clear();
    }
    h.copyright = s.string()?;
    h.lyrics = s.string()?;
    if version != VERSION_1_5 {
        h.guitar_notes = s.string()?;
    }
    Ok(h)
}

fn read_score(s: &mut Stream<'_>, version: u16) -> Result<Score> {
    Ok(Score {
        guitars: s.list(read_guitar)?,
        chord_diagrams: s.list(|s| {
            Ok(ChordDiagram {
                name: read_chord_name(s, version)?,
                top_fret: s.u8()?,
                frets: s.small_list(Stream::u8)?,
            })
        })?,
        floating_texts: s.list(|s| {
            let text = s.string()?;
            let rect = read_rect(s)?;
            let _flags = s.u8()?;
            read_font(s)?;
            Ok(FloatingText { text, rect })
        })?,
        guitar_ins: s.list(|s| {
            Ok(GuitarIn {
                system: s.u16()?,
                staff: s.u8()?,
                position: s.u8()?,
                data: s.u16()?,
            })
        })?,
        tempo_markers: s.list(|s| read_tempo_marker(s, version))?,
        dynamics: s.list(|s| {
            let system = s.u16()?;
            let staff = s.u8()?;
            let position = s.u8()?;
            let data = if version <= VERSION_1_0_2 {
                // Only the staff's volume: the rhythm slashes' isn't set.
                (u16::from(s.u8()?) << 8) | u16::from(VOLUME_NOT_SET)
            } else {
                s.u16()?
            };
            Ok(Dynamic {
                system,
                staff,
                position,
                data,
            })
        })?,
        alternate_endings: s.list(read_system_symbol)?,
        systems: s.list(|s| read_system(s, version))?,
    })
}

fn read_guitar(s: &mut Stream<'_>) -> Result<Guitar> {
    let number = s.u8()?;
    let description = s.string()?;
    let preset = s.u8()?;
    let initial_volume = s.u8()?;
    let pan = s.u8()?;
    // Reverb, chorus, tremolo and phaser.
    s.bytes(4)?;
    let capo = s.u8()?;
    let _tuning_name = s.string()?;
    let data = s.u8()?;
    let notes = s.small_list(Stream::u8)?;
    Ok(Guitar {
        number,
        description,
        preset,
        initial_volume,
        pan,
        capo,
        tuning: Tuning { data, notes },
    })
}

fn read_rect(s: &mut Stream<'_>) -> Result<Rect> {
    Ok(Rect {
        left: s.i32()?,
        top: s.i32()?,
        right: s.i32()?,
        bottom: s.i32()?,
    })
}

/// A font setting: name, size, weight, italic, underline, strikeout and
/// colour, none of them kept.
fn read_font(s: &mut Stream<'_>) -> Result<()> {
    s.string()?;
    s.bytes(4 + 4 + 3 + 4)?;
    Ok(())
}

fn read_system_symbol(s: &mut Stream<'_>) -> Result<SystemSymbol> {
    Ok(SystemSymbol {
        system: s.u16()?,
        position: s.u8()?,
        data: s.u32()?,
    })
}

fn read_tempo_marker(s: &mut Stream<'_>, version: u16) -> Result<TempoMarker> {
    let mut symbol = read_system_symbol(s)?;
    let description = s.string()?;
    if version <= VERSION_1_0_2 {
        // A standard marker with its beat type numbered as 1.0 did: its
        // eighth (0, 1) and half (4, 5) beats were swapped.
        let old = symbol.data;
        let mut beat = (old >> 24) as u8;
        beat = match beat {
            0 => 4,
            1 => 5,
            4 => 0,
            5 => 1,
            b => b,
        };
        let feel = ((old >> 16) & 0xff) as u8;
        let bpm = old & 0xffff;
        symbol.data = (u32::from(TEMPO_STANDARD) << 27)
            | ((u32::from(beat) & 0xf) << 23)
            | ((u32::from(feel) & 0x7) << 16)
            | bpm;
    }
    Ok(TempoMarker {
        symbol,
        description,
    })
}

fn read_chord_name(s: &mut Stream<'_>, version: u16) -> Result<ChordName> {
    if version > VERSION_1_0_2 {
        return Ok(ChordName {
            key: s.u16()?,
            formula: s.u8()?,
            modifications: s.u16()?,
            extra: s.u8()?,
        });
    }
    // 1.0: both keys in a byte, sharps or flats in the formula's flags.
    let key = s.u8()?;
    let formula = s.u8()?;
    let modifications = s.u16()?;
    let extra = s.u8()?;
    let variation = |key: u8, sharp: bool| -> u8 {
        if sharp && matches!(key, 3 | 8 | 10) {
            0
        } else if !sharp && matches!(key, 1 | 6) {
            2
        } else {
            1
        }
    };
    let tonic = (key >> 4) & 0xf;
    let bass = key & 0xf;
    let tonic_variation = variation(tonic, formula & 0x80 != 0);
    let bass_variation = variation(bass, formula & 0x40 != 0);
    Ok(ChordName {
        key: (u16::from(tonic_variation) << 12)
            | (u16::from(tonic) << 8)
            | (u16::from(bass_variation) << 4)
            | u16::from(bass),
        formula,
        modifications,
        extra,
    })
}

fn read_barline(s: &mut Stream<'_>, version: u16) -> Result<Barline> {
    if version <= VERSION_1_0_2 {
        let position = s.u8()?;
        let symbol = s.u16()?;
        let key = (symbol >> 8) as u8;
        return Ok(Barline {
            position,
            data: (symbol & 0xff) as u8,
            key: old_key(key),
            ..Barline::default()
        });
    }
    Ok(Barline {
        position: s.u8()?,
        data: s.u8()?,
        key: s.u8()?,
        time: TimeSignature {
            data: s.u32()?,
            pulses: s.u8()?,
        },
        rehearsal_letter: s.i8()?,
        rehearsal_text: s.string()?,
    })
}

/// A key signature as 1.0 stored it (type in the high nibble: odd for
/// major; accidentals in the low one) in 1.7's form.
fn old_key(key: u8) -> u8 {
    let kind = (key >> 4) & 0xf;
    if kind == 0 {
        return 0;
    }
    let minor = if kind % 2 == 1 { 0 } else { KEY_MINOR };
    KEY_SHOWN | minor | (key & 0x0f)
}

fn read_system(s: &mut Stream<'_>, version: u16) -> Result<System> {
    let rect = read_rect(s)?;
    let mut system = System {
        rect,
        ..System::default()
    };
    if version <= VERSION_1_0_2 {
        let key = s.u8()?;
        let end_bar = s.u16()?;
        system.position_spacing = s.u8()?;
        s.bytes(3)?;
        system.start_bar.key = old_key(key);
        // The end bar's kind in the high byte, its repeat count in the low.
        system.end_bar.data = (((end_bar >> 8) as u8) << 5) | ((end_bar & 0x1f) as u8);
    } else {
        system.end_bar.data = s.u8()?;
        system.position_spacing = s.u8()?;
        s.bytes(3)?;
        system.start_bar = read_barline(s, version)?;
    }
    system.directions = s.list(|s| {
        Ok(Direction {
            position: s.u8()?,
            symbols: s.small_list(Stream::u16)?,
        })
    })?;
    system.chord_texts = s.list(|s| {
        Ok(ChordText {
            position: s.u8()?,
            name: read_chord_name(s, version)?,
        })
    })?;
    system.rhythm_slashes = s.list(|s| {
        Ok(RhythmSlash {
            position: s.u8()?,
            beaming: s.u8()?,
            data: s.u32()?,
        })
    })?;
    system.staves = s.list(|s| read_staff(s))?;
    system.barlines = s.list(|s| read_barline(s, version))?;
    if version <= VERSION_1_0_2 {
        // 1.0 kept the start bar's data in a barline at position 0.
        if system.barlines.first().is_some_and(|b| b.position == 0) {
            let first = system.barlines.remove(0);
            system.start_bar = Barline {
                key: if first.key == 0 {
                    system.start_bar.key
                } else {
                    first.key
                },
                ..first
            };
        }
    }
    Ok(system)
}

fn read_staff(s: &mut Stream<'_>) -> Result<Staff> {
    let data = s.u8()?;
    // Spacing above and below the staves and of the symbols.
    s.bytes(4)?;
    let first = s.list(read_position)?;
    let second = s.list(read_position)?;
    Ok(Staff {
        data,
        voices: [first, second],
    })
}

fn read_position(s: &mut Stream<'_>) -> Result<Position> {
    Ok(Position {
        position: s.u8()?,
        beaming: s.u16()?,
        data: s.u32()?,
        complex: s.small_list(Stream::u32)?,
        notes: s.list(|s| {
            Ok(Note {
                string_data: s.u8()?,
                simple: s.u16()?,
                complex: s.small_list(Stream::u32)?,
            })
        })?,
    })
}

/// Writes `doc` as a Power Tab Editor 1.7 file: a song, with Power Tab
/// Editor's default fonts, tablature line spacing and fades. Texts are in
/// Windows-1252 (the caller names what it can't hold).
pub(crate) fn write(doc: &Document) -> Vec<u8> {
    let mut o = Out::new();
    o.bytes(MARKER);
    o.u16(VERSION_1_7);
    let h = &doc.header;
    // A song.
    o.u8(0);
    // What it holds: a guitar score (1), a bass score (2).
    let [guitar, bass] = &doc.scores;
    o.u8(u8::from(!guitar.guitars.is_empty()) | (u8::from(!bass.guitars.is_empty()) << 1));
    o.string(&h.title);
    o.string(&h.artist);
    if h.release.is_empty() {
        // Not released.
        o.u8(3);
    } else {
        // Released on an album: its title, no year, not live.
        o.u8(0);
        o.u8(2);
        o.string(&h.release);
        o.u16(0);
        o.u8(0);
    }
    // The author is known.
    o.u8(0);
    o.string(&h.composer);
    o.string(&h.lyricist);
    o.string(&h.arranger);
    o.string(&h.guitar_transcriber);
    o.string(&h.bass_transcriber);
    o.string(&h.copyright);
    o.string(&h.lyrics);
    o.string(&h.guitar_notes);
    o.string(&h.bass_notes);
    for score in &doc.scores {
        write_score(&mut o, score);
    }
    // The chord names', tablature numbers' and lyrics' fonts.
    for face in ["Arial", "Times New Roman", "Times New Roman"] {
        write_font(&mut o, face);
    }
    // Tablature line spacing, fade in and fade out.
    o.i32(9);
    o.u32(0);
    o.u32(0);
    o.into_bytes()
}

/// A font as Power Tab Editor 1.7 saves its defaults: 8 points, normal
/// weight, black.
fn write_font(o: &mut Out, face: &str) {
    o.string(face);
    o.i32(8);
    o.i32(400);
    o.bytes(&[0, 0, 0]);
    o.u32(0);
}

fn write_rect(o: &mut Out, r: &Rect) {
    o.i32(r.left);
    o.i32(r.top);
    o.i32(r.right);
    o.i32(r.bottom);
}

fn write_chord_name(o: &mut Out, c: &ChordName) {
    o.u16(c.key);
    o.u8(c.formula);
    o.u16(c.modifications);
    o.u8(c.extra);
}

fn write_symbol(o: &mut Out, s: &SystemSymbol) {
    o.u16(s.system);
    o.u8(s.position);
    o.u32(s.data);
}

fn write_score(o: &mut Out, score: &Score) {
    o.list("CGuitar", &score.guitars, |o, g| {
        o.u8(g.number);
        o.string(&g.description);
        o.u8(g.preset);
        o.u8(g.initial_volume);
        o.u8(g.pan);
        // Reverb, chorus, tremolo and phaser.
        o.bytes(&[0, 0, 0, 0]);
        o.u8(g.capo);
        // The tuning's name, its notation offset and sharps, its notes.
        o.string("");
        o.u8(g.tuning.data);
        o.small_list(&g.tuning.notes, Out::u8);
    });
    o.list("CChordDiagram", &score.chord_diagrams, |o, d| {
        write_chord_name(o, &d.name);
        o.u8(d.top_fret);
        o.small_list(&d.frets, Out::u8);
    });
    o.list("CFloatingText", &score.floating_texts, |o, t| {
        o.string(&t.text);
        write_rect(o, &t.rect);
        // Aligned left.
        o.u8(1);
        write_font(o, "Times New Roman");
    });
    o.list("CGuitarIn", &score.guitar_ins, |o, g| {
        o.u16(g.system);
        o.u8(g.staff);
        o.u8(g.position);
        o.u16(g.data);
    });
    o.list("CTempoMarker", &score.tempo_markers, |o, t| {
        write_symbol(o, &t.symbol);
        o.string(&t.description);
    });
    o.list("CDynamic", &score.dynamics, |o, d| {
        o.u16(d.system);
        o.u8(d.staff);
        o.u8(d.position);
        o.u16(d.data);
    });
    o.list("CSectionSymbol", &score.alternate_endings, write_symbol);
    o.list("CSection", &score.systems, write_system);
}

fn write_barline(o: &mut Out, b: &Barline) {
    o.u8(b.position);
    o.u8(b.data);
    o.u8(b.key);
    o.u32(b.time.data);
    o.u8(b.time.pulses);
    o.i8(b.rehearsal_letter);
    o.string(&b.rehearsal_text);
}

fn write_system(o: &mut Out, system: &System) {
    write_rect(o, &system.rect);
    o.u8(system.end_bar.data);
    o.u8(system.position_spacing);
    // Rhythm slash spacing above and below, extra spacing.
    o.bytes(&[0, 0, 0]);
    write_barline(o, &system.start_bar);
    o.list("CDirection", &system.directions, |o, d| {
        o.u8(d.position);
        o.small_list(&d.symbols, Out::u16);
    });
    o.list("CChordText", &system.chord_texts, |o, c| {
        o.u8(c.position);
        write_chord_name(o, &c.name);
    });
    o.list("CRhythmSlash", &system.rhythm_slashes, |o, r| {
        o.u8(r.position);
        o.u8(r.beaming);
        o.u32(r.data);
    });
    o.list("CStaff", &system.staves, |o, staff| {
        o.u8(staff.data);
        // Power Tab Editor's default spacing above and below the staves.
        o.bytes(&[9, 9, 0, 0]);
        for voice in &staff.voices {
            o.list("CPosition", voice, |o, p| {
                o.u8(p.position);
                o.u16(p.beaming);
                o.u32(p.data);
                o.small_list(&p.complex, Out::u32);
                o.list("CLineData", &p.notes, |o, n| {
                    o.u8(n.string_data);
                    o.u16(n.simple);
                    o.small_list(&n.complex, Out::u32);
                });
            });
        }
    });
    o.list("CMusicBar", &system.barlines, write_barline);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_signatures() {
        assert_eq!(TimeSignature::default().beats(), 4);
        assert_eq!(TimeSignature::default().beat_value(), 4);
        // 5/8: four (five less one) in the top bits, 3 (2 to the 3rd) below.
        let t = TimeSignature {
            data: (4 << 27) | (3 << 24),
            pulses: 5,
        };
        assert_eq!((t.beats(), t.beat_value()), (5, 8));
        let cut = TimeSignature {
            data: 0x80_0000,
            pulses: 2,
        };
        assert_eq!((cut.beats(), cut.beat_value()), (2, 2));
    }

    #[test]
    fn keys() {
        let key = |key| Barline {
            key,
            ..Barline::default()
        };
        assert_eq!(key(2).key_fifths(), 2);
        assert_eq!(key(9).key_fifths(), -2);
        assert!(key(0x42).key_minor());
        // 1.0's form: type 1 is major, 2 minor.
        assert_eq!(old_key(0x13), KEY_SHOWN | 3);
        assert_eq!(old_key(0x29), KEY_SHOWN | KEY_MINOR | 9);
        assert_eq!(old_key(0x05), 0);
    }

    #[test]
    fn notation_offsets_have_a_sign() {
        let t = |data| Tuning {
            data,
            notes: Vec::new(),
        };
        assert_eq!(t(0x04).notation_offset(), 2);
        assert_eq!(t(0x84).notation_offset(), -2);
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/powertab-editor");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "ptb") {
                continue;
            }
            let first = read(&std::fs::read(&path).unwrap()).unwrap();
            let written = write(&first);
            let second = read(&written).unwrap();
            assert_eq!(
                format!("{first:?}"),
                format!("{second:?}"),
                "{}",
                path.display()
            );
            assert_eq!(write(&second), written, "{}", path.display());
        }
    }

    #[test]
    fn what_is_not_a_power_tab_file() {
        assert!(read(b"").is_err());
        assert!(read(b"FICHIER GUITAR PRO").is_err());
        assert!(read(b"ptab\x09\x00").is_err(), "an unknown version");
        assert!(read(b"ptab\x04\x00").is_err(), "it ends");
    }
}
