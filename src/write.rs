// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors
// Ported in part from Power Tab Editor 2 (github.com/powertab/powertabeditor),
// Copyright (C) Cameron White and the Power Tab Editor contributors,
// GPL-3.0-or-later.

//! OxiGuitar's score as a Power Tab file, the reverse of reading: what
//! [`crate::convert`] and [`crate::merge`] read back is what was written,
//! wherever Power Tab can hold it.
//!
//! - **Tracks to staves.** A Power Tab score holds three staves a system,
//!   and the file two scores (guitar and bass): so six tracks. Each track
//!   is a guitar on a staff of its own from the start (one guitar-in a
//!   staff), guitars and other instruments in the guitar score and basses
//!   in the bass score while each has room, then wherever there is room.
//!   Both scores get the same bars, repeats, endings and directions, so
//!   they are read back side by side.
//! - **Bars to systems.** Up to four bars a system (or Design Mode's count),
//!   as many as fit the page's width at Power Tab's narrowest readable
//!   spacing, and never more positions than a system holds (256). A bar
//!   that closes a repeat and one that opens the next are split between two
//!   systems, since one barline can't be both.
//! - **Beats to positions.** In each bar, every moment some beat of the
//!   score starts gets a position, shared by every staff and voice, so
//!   beats played together line up; grace notes get theirs just before.
//!   A barline takes a position of its own between bars.
//!
//! Everything Power Tab can't hold is named, once a kind, before anything
//! is written.

use std::borrow::Cow;
use std::collections::BTreeMap;

use oxiguitar_model::{
    Accent, Bar, Beat, BeatKind, BeatTechnique, Bend, Clef, Direction, Dynamic, Fade, GraceKind,
    Harmonic, KeyMode, MasterBar, Note, NotePlace, NoteValue, Ottava, Ratio, Score, Slide,
    StrokeDirection, TimeSignature, TripletFeel, Tuplet, Vibrato, Voice,
};

use crate::chord;
use crate::log::Log;
use crate::out;
use crate::ptb::{self, Barline, Document, Position, Rect, Staff, System};
use crate::time;

/// Staves a system of one score holds.
const STAVES: usize = 3;
/// Bars a system holds unless Design Mode says otherwise.
const BARS_PER_SYSTEM: usize = 4;
/// The width positions share on a system, in Power Tab's page units: a
/// system is 700 wide (50 to 750), less the clef and signatures.
const WIDTH: usize = 640;
/// The narrowest spacing a system is filled to before a new one starts.
const MIN_SPACING: usize = 8;
/// Positions a system holds (they are numbered in a byte).
const POSITIONS: usize = 256;
/// Strings and frets a Power Tab note can be on.
const MAX_STRINGS: usize = 7;
const MAX_FRET: u8 = 29;

/// Where a track goes: a score (0 guitar, 1 bass) and a staff of it.
#[derive(Clone, Copy, Debug)]
struct Seat {
    track: usize,
    score: usize,
    staff: usize,
}

/// A moment of a bar a position stands for: when, and for a grace note
/// how many grace notes before the beat it is (-1 the last).
type Key = (Ratio, i32);

/// "bar 3, track 2", as places read when writing.
fn place(bar: usize, track: usize) -> String {
    format!("bar {}, track {}", bar + 1, track + 1)
}

/// Writes `score` as a Power Tab file, with what it can't hold.
pub(crate) fn write(score: &Score) -> (Vec<u8>, Log) {
    let mut log = Log::default();
    let seats = seats(score, &mut log);
    let mut doc = Document {
        header: header(score, &mut log),
        ..Document::default()
    };
    // The moments of each bar, per score.
    let keys: [Vec<Vec<Key>>; 2] =
        [0, 1].map(|s| bar_keys(score, seats.iter().filter(|seat| seat.score == s)));
    let systems = systems(score, &keys);
    for (which, (out, keys)) in doc.scores.iter_mut().zip(&keys).enumerate() {
        let mine: Vec<Seat> = seats.iter().copied().filter(|s| s.score == which).collect();
        if mine.is_empty() {
            continue;
        }
        // Tempo once, in the first score that has a track.
        let tempo = seats.first().is_some_and(|s| s.score == which);
        *out = write_score(score, &mine, keys, &systems, tempo, &mut log);
    }
    (ptb::write(&doc), log)
}

/// Which track goes on which staff of which score; tracks there is no room
/// for, drum tracks and second staves are named.
fn seats(score: &Score, log: &mut Log) -> Vec<Seat> {
    let mut used = [0usize; 2];
    let mut out = Vec::new();
    for (t, track) in score.tracks.iter().enumerate() {
        if track.instrument.percussion {
            log.lost(
                "Drum tracks aren't kept: Power Tab has no drums",
                format!("track {}", t + 1),
            );
            continue;
        }
        if track.staves.len() > 1 {
            log.lost(
                "Only a track's first staff is kept (a piano's second staff is left out)",
                format!("track {}", t + 1),
            );
        }
        let first = usize::from(track.instrument.is_bass());
        let Some(which) = [first, 1 - first].into_iter().find(|&s| used[s] < STAVES) else {
            log.lost(
                "Power Tab holds six tracks (three staves in each of its two scores): the others are left out",
                format!("track {}", t + 1),
            );
            continue;
        };
        out.push(Seat {
            track: t,
            score: which,
            staff: used[which],
        });
        used[which] += 1;
    }
    out
}

/// The texts of the header: the notices the reader makes of the arranger
/// and the lyrics go back to their places; other notices join the notes.
fn header(score: &Score, log: &mut Log) -> ptb::Header {
    let info = &score.info;
    let mut arranger = String::new();
    let mut lyrics: Vec<&str> = Vec::new();
    let mut notes: Vec<&str> = Vec::new();
    if !info.instructions.is_empty() {
        notes.push(&info.instructions);
    }
    let mut in_lyrics = false;
    for line in &info.notices {
        if in_lyrics {
            lyrics.push(line);
        } else if line == "Lyrics:" {
            in_lyrics = true;
        } else if let Some(name) = line.strip_prefix("Arranged by ") {
            arranger = name.to_owned();
        } else {
            notes.push(line);
        }
    }
    let mut lyrics = lyrics.join("\n");
    if lyrics.is_empty()
        && let Some(track) = score.tracks.iter().find(|t| !t.lyrics.is_empty())
    {
        lyrics = track
            .lyrics
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        log.lost(
            "Lyrics are kept as the song's text, not under the notes",
            "the whole score",
        );
    }
    if !info.subtitle.is_empty() {
        log.lost(
            "The subtitle isn't kept: a Power Tab song has none",
            "the header",
        );
    }
    let header = ptb::Header {
        title: info.title.clone(),
        artist: info.artist.clone(),
        release: info.album.clone(),
        composer: info.music.clone(),
        lyricist: info.words.clone(),
        arranger,
        guitar_transcriber: info.transcriber.clone(),
        copyright: info.copyright.clone(),
        lyrics,
        guitar_notes: notes.join("\n"),
        ..ptb::Header::default()
    };
    let texts = [
        &header.title,
        &header.artist,
        &header.release,
        &header.composer,
        &header.lyricist,
        &header.arranger,
        &header.guitar_transcriber,
        &header.copyright,
        &header.lyrics,
        &header.guitar_notes,
    ];
    if texts.iter().any(|t| !out::encodes(t))
        || score
            .tracks
            .iter()
            .any(|t| !out::encodes(&t.name) || t.chords.iter().any(|c| !out::encodes(&c.name)))
    {
        log.lost(
            "Characters Power Tab's Western code page lacks are written as \"?\"",
            "the texts",
        );
    }
    header
}

/// The voices of a staff bar written: the first always, the second when it
/// has notes (Power Tab has two). A first voice of empty beats only (Guitar
/// Pro's empty bar) is written as rests filling the bar.
fn voices(bar: &Bar, time: TimeSignature) -> Vec<(usize, Cow<'_, Voice>)> {
    bar.voices
        .iter()
        .enumerate()
        .take(2)
        .filter(|(i, v)| *i == 0 || v.beats.iter().any(|b| b.kind == BeatKind::Notes))
        .map(|(i, v)| {
            if i == 0 && v.beats.iter().all(|b| b.kind == BeatKind::Empty) {
                (
                    i,
                    Cow::Owned(Voice {
                        beats: time::rests(time),
                    }),
                )
            } else {
                (i, Cow::Borrowed(v))
            }
        })
        .collect()
}

/// Each beat of a voice with its moment.
fn voice_keys(voice: &Voice) -> Vec<Key> {
    let mut at = Ratio::ZERO;
    let mut onsets = Vec::with_capacity(voice.beats.len());
    for beat in &voice.beats {
        onsets.push(at);
        if beat.grace.is_none() {
            at = beat
                .duration
                .length()
                .and_then(|l| at.checked_add(l))
                .unwrap_or(at);
        }
    }
    // Grace notes stand just before the beat they lead to: counted back
    // from it.
    let mut out = vec![(Ratio::ZERO, 0); voice.beats.len()];
    let mut back = 0;
    for i in (0..voice.beats.len()).rev() {
        if voice.beats[i].grace.is_some() {
            back -= 1;
            out[i] = (onsets[i], back);
        } else {
            back = 0;
            out[i] = (onsets[i], 0);
        }
    }
    out
}

/// The moments of every bar of a score, in order, one position each: the
/// moments any of its tracks' written voices has a beat at.
fn bar_keys<'a>(score: &Score, seats: impl Iterator<Item = &'a Seat> + Clone) -> Vec<Vec<Key>> {
    (0..score.master_bars.len())
        .map(|b| {
            let mut keys: Vec<Key> = seats
                .clone()
                .filter_map(|s| score.tracks[s.track].staves.first()?.bars.get(b))
                .flat_map(|bar| {
                    voices(bar, score.master_bars[b].time_signature)
                        .into_iter()
                        .flat_map(|(_, v)| voice_keys(&v))
                })
                .collect();
            keys.sort();
            keys.dedup();
            if keys.is_empty() {
                keys.push((Ratio::ZERO, 0));
            }
            keys.truncate(POSITIONS - 1);
            keys
        })
        .collect()
}

/// A system: its bars, and where each starts.
struct Layout {
    /// The bars, as a range of master bars.
    bars: std::ops::Range<usize>,
    /// The first position of each bar, per score.
    starts: [Vec<usize>; 2],
    /// Positions it uses, per score.
    used: [usize; 2],
}

/// Bars grouped into systems; see the module's notes.
fn systems(score: &Score, keys: &[Vec<Vec<Key>>; 2]) -> Vec<Layout> {
    let bars = &score.master_bars;
    let slots = |b: usize| keys.iter().map(|k| k[b].len()).max().unwrap_or(1);
    let mut out: Vec<Layout> = Vec::new();
    let mut b = 0;
    while b < bars.len() {
        let limit = score
            .layout
            .get(out.len())
            .map(|&n| usize::from(n))
            .filter(|&n| n > 0)
            .unwrap_or(BARS_PER_SYSTEM);
        let start = b;
        let mut used = slots(b);
        b += 1;
        while b < bars.len() && b - start < limit {
            let more = used + 1 + slots(b);
            let splits_repeat = bars[b - 1].repeat_end.is_some() && bars[b].repeat_start;
            if more > POSITIONS || more * MIN_SPACING > WIDTH || splits_repeat {
                break;
            }
            used = more;
            b += 1;
        }
        let mut layout = Layout {
            bars: start..b,
            starts: [Vec::new(), Vec::new()],
            used: [0, 0],
        };
        for (s, k) in keys.iter().enumerate() {
            let mut at = 0;
            for bar_keys in &k[start..b] {
                layout.starts[s].push(at);
                at += bar_keys.len() + 1;
            }
            layout.used[s] = at.saturating_sub(1);
        }
        out.push(layout);
    }
    out
}

/// The system and position of master bar `bar`'s moment `key` in a score.
fn position_of(
    systems: &[Layout],
    keys: &[Vec<Key>],
    score: usize,
    bar: usize,
    key: Key,
) -> Option<(usize, u8)> {
    let si = systems.iter().position(|s| s.bars.contains(&bar))?;
    Some((si, position_in(&systems[si], keys, score, bar, key)?))
}

/// The position of the first moment at or after `at` in a bar (or its last).
fn position_at(
    systems: &[Layout],
    keys: &[Vec<Key>],
    score: usize,
    bar: usize,
    at: Ratio,
) -> Option<(usize, u8)> {
    let key = keys[bar]
        .iter()
        .copied()
        .find(|k| k.0 >= at && k.1 == 0)
        .or_else(|| keys[bar].last().copied())?;
    position_of(systems, keys, score, bar, key)
}

/// A staff's height on Power Tab's page, by its strings, measured from
/// Power Tab Editor's own files (a six-string staff with its notation
/// takes 127 units, each string fewer 17 less).
fn staff_height(strings: usize) -> i32 {
    127 - 17 * (6 - strings.min(7) as i32)
}

/// One score of the file: its guitars, systems and everything placed by
/// position.
fn write_score(
    score: &Score,
    seats: &[Seat],
    keys: &[Vec<Key>],
    systems: &[Layout],
    tempo: bool,
    log: &mut Log,
) -> ptb::Score {
    let which = seats[0].score;
    let mut out = ptb::Score::default();
    for (n, seat) in seats.iter().enumerate() {
        out.guitars.push(guitar(score, seat, n as u8, log));
        // Each guitar on its staff from the start.
        out.guitar_ins.push(ptb::GuitarIn {
            system: 0,
            staff: seat.staff as u8,
            position: 0,
            data: (1u16 << n) << 8,
        });
    }
    let bars = &score.master_bars;
    let mut top = 20;
    for (si, layout) in systems.iter().enumerate() {
        let height = 12
            + seats
                .iter()
                .map(|s| staff_height(out.guitars[s.staff].tuning.notes.len()))
                .sum::<i32>();
        let used = layout.used[which].max(1);
        let mut system = System {
            rect: Rect {
                left: 50,
                top,
                right: 750,
                bottom: top + height,
            },
            position_spacing: (WIDTH / used).clamp(3, 20) as u8,
            ..System::default()
        };
        top += height + 26;
        for (k, b) in layout.bars.clone().enumerate() {
            let at = layout.starts[which][k];
            let mut barline = barline(bars, b, k == 0, log);
            barline.position = u8::try_from(at.saturating_sub(1)).unwrap_or(u8::MAX);
            if k == 0 {
                barline.position = 0;
                system.start_bar = barline;
            } else {
                system.barlines.push(barline);
            }
            // Directions, on the bar's first position.
            let symbols: Vec<u16> = bars[b]
                .directions
                .iter()
                .map(|&d| u16::from(direction_number(d)) << 8)
                .collect();
            if !symbols.is_empty() {
                system.directions.push(ptb::Direction {
                    position: at as u8,
                    symbols,
                });
            }
            // An alternate ending where a run of them starts.
            let mask = bars[b].alternate_endings;
            let starts_run =
                b == 0 || bars[b - 1].alternate_endings != mask || bars[b - 1].repeat_end.is_some();
            if mask != 0 && starts_run {
                if mask > 0xff {
                    log.lost("Alternate endings past the eighth aren't kept", place(b, 0));
                }
                out.alternate_endings.push(ptb::SystemSymbol {
                    system: si as u16,
                    position: at as u8,
                    data: u32::from(mask & 0xff) << 16,
                });
            }
        }
        // The end bar closes the system's last bar.
        let last = layout.bars.end - 1;
        system.end_bar.data = closing(&bars[last]);
        for seat in seats {
            system.staves.push(staff(score, seat, layout, keys, log));
        }
        out.systems.push(system);
    }
    if tempo {
        out.tempo_markers = tempo_markers(score, which, keys, systems, log);
    }
    marks(score, seats, keys, systems, &mut out, log);
    out
}

/// A track's guitar: its name, sound, mix, capo and tuning.
fn guitar(score: &Score, seat: &Seat, number: u8, log: &mut Log) -> ptb::Guitar {
    let track = &score.tracks[seat.track];
    let staff = track.staves.first();
    let count = staff.map_or(0, |s| s.tuning.len());
    if count > MAX_STRINGS {
        log.lost(
            "Power Tab has at most seven strings: the lowest others, and their notes, are left out",
            format!("track {}", seat.track + 1),
        );
    }
    if count < 3 {
        log.lost(
            "Tracks with fewer than three strings are written with a guitar's six",
            format!("track {}", seat.track + 1),
        );
    }
    let notes = open_strings(score, seat.track);
    if track.mix.mute || track.mix.solo {
        log.lost(
            "Mute and solo aren't kept",
            format!("track {}", seat.track + 1),
        );
    }
    let offset = staff.map_or(0, |s| s.transposition).clamp(-12, 12);
    // The notation offset's sign, its size, and sharps (bit 0).
    let data = (if offset < 0 { 0x80 } else { 0 }) | ((offset.unsigned_abs() & 0x3f) << 1) | 1;
    ptb::Guitar {
        number,
        description: track.name.clone(),
        preset: track.instrument.midi_program.min(127),
        initial_volume: (track.mix.volume.clamp(0.0, 1.0) * 127.0).round() as u8,
        pan: (track.mix.pan.clamp(-1.0, 1.0) * 64.0 + 64.0)
            .round()
            .clamp(0.0, 127.0) as u8,
        capo: staff.map_or(0, |s| s.capo),
        tuning: ptb::Tuning { data, notes },
    }
}

/// The open strings a track is written with, highest first: its own, up
/// to Power Tab's seven; a guitar's six for a staff with fewer than three
/// (a voice, a keyboard), whose notes are then placed on them by pitch.
fn open_strings(score: &Score, track: usize) -> Vec<u8> {
    let tuning = score.tracks[track]
        .staves
        .first()
        .map_or(&[][..], |s| &s.tuning[..]);
    if tuning.len() < 3 {
        return vec![64, 59, 55, 50, 45, 40];
    }
    tuning.iter().take(MAX_STRINGS).map(|p| p.0).collect()
}

/// What closes a bar: a repeat end with its count, a double bar, or a
/// plain barline (kind in the top three bits).
fn closing(bar: &MasterBar) -> u8 {
    match bar.repeat_end {
        Some(count) => (ptb::BAR_REPEAT_END << 5) | count.clamp(2, 31),
        None if bar.double_bar => ptb::BAR_DOUBLE << 5,
        None => 0,
    }
}

/// The barline bar `b` opens with: what closes the bar before (inside a
/// system) or a repeat start, its key and time signatures (shown where
/// they change, the key on every system), and its rehearsal sign.
fn barline(bars: &[MasterBar], b: usize, starts_system: bool, log: &mut Log) -> Barline {
    let bar = &bars[b];
    let before = b.checked_sub(1).map(|p| &bars[p]);
    let mut data = 0;
    if !starts_system && let Some(before) = before {
        data = closing(before);
    }
    if data == 0 && bar.repeat_start {
        data = ptb::BAR_REPEAT_START << 5;
    }
    let key = bar.key_signature;
    let fifths = key.fifths.clamp(-7, 7);
    let accidentals = if fifths < 0 {
        7 + fifths.unsigned_abs()
    } else {
        fifths as u8
    };
    let key_changes = before.is_none_or(|p| p.key_signature != key);
    let key_data = accidentals
        | if key.mode == KeyMode::Minor {
            ptb::KEY_MINOR
        } else {
            0
        }
        | if key_changes || starts_system {
            ptb::KEY_SHOWN
        } else {
            0
        };
    let time = bar.time_signature;
    let time_changes = before.is_none_or(|p| p.time_signature != time);
    let beats = time.numerator.clamp(1, 32);
    let value = time.denominator.max(1);
    let power = value.trailing_zeros().min(7) as u8;
    if 1u8 << power != value || beats != time.numerator {
        log.lost(
            "Time signatures Power Tab can't hold (over 32 beats, beats that aren't a power of two) are written as the nearest it can",
            place(b, 0),
        );
    }
    if bar.free_time {
        log.lost("Free time isn't kept", place(b, 0));
    }
    // Beamed in groups of three eighths in compound time, else by
    // Power Tab's default (stored less one).
    let beaming: u32 = if value >= 8 && beats.is_multiple_of(3) {
        let groups = u32::from((beats / 3).min(4));
        (0..groups).fold(0, |acc, g| acc | (2 << (15 - 5 * g)))
    } else {
        3 << 15
    };
    let time = ptb::TimeSignature {
        data: (u32::from(beats - 1) << 27)
            | (u32::from(power) << 24)
            | if time_changes { 0x10_0000 } else { 0 }
            | beaming,
        pulses: beats,
    };
    let (letter, text) = match &bar.marker {
        Some(m) => {
            let letter = m
                .letter
                .chars()
                .next()
                .map(|c| c.to_ascii_uppercase())
                .filter(char::is_ascii_uppercase)
                .unwrap_or_else(|| {
                    // Power Tab's signs are lettered in order: this one's
                    // letter is its place among them.
                    let n = bars[..b].iter().filter(|m| m.marker.is_some()).count() % 26;
                    char::from(b'A' + n as u8)
                });
            (letter as i8, m.text.clone())
        }
        None => (ptb::NO_REHEARSAL_SIGN, String::new()),
    };
    Barline {
        position: 0,
        data,
        key: key_data,
        time,
        rehearsal_letter: letter,
        rehearsal_text: text,
    }
}

/// Power Tab's number of a direction.
fn direction_number(d: Direction) -> u8 {
    use Direction as D;
    match d {
        D::Coda => 0x00,
        D::DoubleCoda => 0x01,
        D::Segno => 0x02,
        D::SegnoSegno => 0x03,
        D::Fine => 0x04,
        D::DaCapo => 0x05,
        D::DalSegno => 0x06,
        D::DalSegnoSegno => 0x07,
        D::ToCoda => 0x08,
        D::ToDoubleCoda => 0x09,
        D::DaCapoAlCoda => 0x0a,
        D::DaCapoAlDoubleCoda => 0x0b,
        D::DalSegnoAlCoda => 0x0c,
        D::DalSegnoAlDoubleCoda => 0x0d,
        D::DalSegnoSegnoAlCoda => 0x0e,
        D::DalSegnoSegnoAlDoubleCoda => 0x0f,
        D::DaCapoAlFine => 0x10,
        D::DalSegnoAlFine => 0x11,
        D::DalSegnoSegnoAlFine => 0x12,
    }
}

/// A track's staff in one system: its clef and strings, and its two
/// voices' positions.
fn staff(score: &Score, seat: &Seat, layout: &Layout, keys: &[Vec<Key>], log: &mut Log) -> Staff {
    let track = &score.tracks[seat.track];
    let Some(source) = track.staves.first() else {
        return Staff {
            data: 6,
            ..Staff::default()
        };
    };
    let open = open_strings(score, seat.track);
    let strings = open.len();
    let first = source.bars.get(layout.bars.start);
    let bass = first.is_some_and(|b| matches!(b.clef, Clef::Bass | Clef::Bass8vb));
    if layout
        .bars
        .clone()
        .filter_map(|b| source.bars.get(b))
        .any(|b| b.clef != first.map_or(b.clef, |f| f.clef))
    {
        log.lost(
            "A clef change inside a line of music isn't kept",
            place(layout.bars.start, seat.track),
        );
    }
    let mut staff = Staff {
        data: (u8::from(bass) << 4) | strings as u8,
        ..Staff::default()
    };
    let which = seat.score;
    for b in layout.bars.clone() {
        let Some(bar) = source.bars.get(b) else {
            continue;
        };
        if bar
            .voices
            .iter()
            .skip(2)
            .any(|v| v.beats.iter().any(|b| b.kind == BeatKind::Notes))
        {
            log.lost("Voices past the second aren't kept", place(b, seat.track));
        }
        if bar.simile.is_some() {
            log.lost(
                "Simile signs are written out as the bars they repeat",
                place(b, seat.track),
            );
        }
        let fermatas: Vec<Ratio> = score.master_bars[b]
            .fermatas
            .iter()
            .map(|f| f.position)
            .collect();
        for (vi, voice) in voices(bar, score.master_bars[b].time_signature) {
            let voice = voice.as_ref();
            let voice_keys = voice_keys(voice);
            let groups = tuplet_groups(voice);
            for (i, beat) in voice.beats.iter().enumerate() {
                let at = place(b, seat.track);
                let Some(index) = position_in(layout, keys, which, b, voice_keys[i]) else {
                    log.lost("Beats past a line's 256 positions are left out", at);
                    continue;
                };
                let next = next_frets(voice, i, &source.bars, b, vi);
                let fermata = beat.grace.is_none() && fermatas.contains(&voice_keys[i].0);
                staff.voices[vi].push(position(
                    beat,
                    index,
                    groups[i],
                    fermata,
                    &next,
                    &open,
                    source.capo,
                    log,
                    &at,
                ));
            }
        }
    }
    staff
}

/// The position of master bar `bar`'s moment `key` in its system `layout`.
fn position_in(
    layout: &Layout,
    keys: &[Vec<Key>],
    score: usize,
    bar: usize,
    key: Key,
) -> Option<u8> {
    let rank = keys[bar].iter().position(|&k| k == key)?;
    u8::try_from(layout.starts[score][bar - layout.bars.start] + rank).ok()
}

/// The fret of the next note on each string after beat `i` of a voice,
/// looking on into the next bars: whether a legato note hammers on or
/// pulls off.
fn next_frets(voice: &Voice, i: usize, bars: &[Bar], b: usize, vi: usize) -> BTreeMap<u8, u8> {
    let mut out = BTreeMap::new();
    let later = voice.beats[i + 1..].iter().chain(
        bars[b + 1..]
            .iter()
            .take(2)
            .filter_map(|bar| bar.voices.get(vi))
            .flat_map(|v| &v.beats),
    );
    for beat in later {
        for note in &beat.notes {
            if let NotePlace::Fretted { string, fret } = note.place {
                out.entry(string).or_insert(fret);
            }
        }
        if out.len() >= MAX_STRINGS {
            break;
        }
    }
    out
}

/// Where each beat of a voice stands in an irregular group: start, middle,
/// end, with its tuplet. A group closes when its beats add up to a plain
/// length (a power of two of a whole note's fraction), as tuplets do.
#[derive(Clone, Copy, Debug, Default)]
struct Group {
    tuplet: Option<Tuplet>,
    start: bool,
    end: bool,
}

fn tuplet_groups(voice: &Voice) -> Vec<Group> {
    let mut out = vec![Group::default(); voice.beats.len()];
    let mut open: Option<(Tuplet, Ratio)> = None;
    for (i, beat) in voice.beats.iter().enumerate() {
        let tuplet = beat.duration.tuplets.first().copied();
        if beat.grace.is_some() {
            if let Some((t, _)) = open {
                out[i].tuplet = Some(t);
            }
            continue;
        }
        let Some(t) = tuplet else {
            if let Some(last) = out[..i]
                .iter_mut()
                .rev()
                .find(|g| g.tuplet.is_some())
                .filter(|_| open.is_some())
            {
                last.end = true;
            }
            open = None;
            continue;
        };
        let len = beat.duration.length().unwrap_or(Ratio::ZERO);
        let (sum, start) = match open {
            Some((o, sum)) if o == t => (sum.checked_add(len).unwrap_or(sum), false),
            _ => (len, true),
        };
        out[i] = Group {
            tuplet: Some(t),
            start,
            end: false,
        };
        // A plain length: its denominator a power of two.
        let den = sum.denom();
        if den > 0 && den & (den - 1) == 0 {
            out[i].end = true;
            open = None;
        } else {
            open = Some((t, sum));
        }
    }
    if open.is_some()
        && let Some(last) = out.iter_mut().rev().find(|g| g.tuplet.is_some())
    {
        last.end = true;
    }
    out
}

/// Power Tab's duration of a note value (1 whole … 64 sixty-fourth).
fn duration_code(value: NoteValue) -> Option<u8> {
    Some(match value {
        NoteValue::Whole => 1,
        NoteValue::Half => 2,
        NoteValue::Quarter => 4,
        NoteValue::Eighth => 8,
        NoteValue::Sixteenth => 16,
        NoteValue::ThirtySecond => 32,
        NoteValue::SixtyFourth => 64,
        _ => return None,
    })
}

/// Power Tab's volume of a dynamic.
pub(crate) fn volume(d: Dynamic) -> u8 {
    match d {
        Dynamic::PPP => 13,
        Dynamic::PP => 26,
        Dynamic::P => 39,
        Dynamic::MP => 52,
        Dynamic::MF => 65,
        Dynamic::F => 78,
        Dynamic::FF => 91,
        Dynamic::FFF => 104,
    }
}

/// Quarter steps of `cents`, in `max`.
fn quarter_steps(cents: i32, max: u32) -> u32 {
    ((cents.unsigned_abs() + 25) / 50).min(max)
}

/// A bend as Power Tab's: its kind and pitches in quarter steps, from the
/// curve's start, end and peak (the shapes the reader makes come back as
/// themselves).
fn bend(b: &Bend, log: &mut Log, at: &str) -> u32 {
    let (Some(first), Some(last)) = (b.points.first(), b.points.last()) else {
        return 0;
    };
    let (first, last) = (first.cents, last.cents);
    let peak = b.points.iter().map(|p| p.cents).max().unwrap_or(0);
    if b.points.len() > 3 || b.points.iter().any(|p| p.cents < 0) {
        log.note(
            "Bends with more than one rise or fall are written as the nearest Power Tab bend",
            at.to_owned(),
        );
    }
    // (kind, bent, released, drawn from, drawn to)
    let (kind, bent, release, from, to) = if first == last && peak == first && first <= 0 {
        // Flat at nothing: an immediate release, the note sounding as
        // fretted.
        (7, 0, 0, 1, 1)
    } else if first <= 0 {
        if last >= peak {
            (2, peak, 0, 0, 2)
        } else {
            (1, peak, last, 0, 0)
        }
    } else if last == first && peak == first {
        (3, first, 0, 2, 2)
    } else if last <= 0 {
        (4, first.max(peak), 0, 2, 0)
    } else {
        (6, first.max(peak), last, 2, 1)
    };
    (u32::from(ptb::SYMBOL_BEND) << 24)
        | (kind << 20)
        | (from << 18)
        | (to << 16)
        | (quarter_steps(bent, 15) << 4)
        | quarter_steps(release, 15)
}

/// A whammy-bar curve as Power Tab's tremolo bar: kind and pitch.
fn tremolo_bar(w: &Bend, log: &mut Log, at: &str) -> u32 {
    let (Some(first), Some(last)) = (w.points.first(), w.points.last()) else {
        return 0;
    };
    let (first, last) = (first.cents, last.cents);
    let low = w.points.iter().map(|p| p.cents).min().unwrap_or(0);
    let high = w.points.iter().map(|p| p.cents).max().unwrap_or(0);
    let (kind, pitch) = if last < 0 {
        (2, -last)
    } else if last == 0 && low < 0 && high <= 0 {
        (0, -low)
    } else if last == 0 && high > 0 && low >= 0 {
        (6, high)
    } else if first > 0 && first == last {
        (3, first)
    } else {
        (5, last.max(high))
    };
    if low < 0 && high > 0 {
        log.note(
            "Whammy curves going both ways are written as the nearest Power Tab tremolo bar",
            at.to_owned(),
        );
    }
    (u32::from(ptb::SYMBOL_TREMOLO_BAR) << 24) | (kind << 16) | quarter_steps(pitch, 255)
}

/// A beat as a position: its index, duration, flags and complex symbols,
/// and its notes.
#[allow(clippy::too_many_arguments)]
fn position(
    beat: &Beat,
    index: u8,
    group: Group,
    fermata: bool,
    next: &BTreeMap<u8, u8>,
    open: &[u8],
    capo: u8,
    log: &mut Log,
    at: &str,
) -> Position {
    let fx = &beat.effects;
    let d = &beat.duration;
    let code = duration_code(d.value).unwrap_or_else(|| {
        log.lost(
            "Note values Power Tab lacks (double whole, 128th, 256th) are written as the nearest it has",
            at.to_owned(),
        );
        if d.value == NoteValue::DoubleWhole { 1 } else { 64 }
    });
    let mut data = u32::from(code) << 24;
    match d.dots {
        0 => {}
        1 => data |= ptb::POS_DOTTED,
        n => {
            if n > 2 {
                log.lost("Notes with three dots are written with two", at.to_owned());
            }
            data |= ptb::POS_DOUBLE_DOTTED;
        }
    }
    if beat.kind != BeatKind::Notes {
        data |= ptb::POS_REST;
    }
    let notes = &beat.notes;
    let any = |f: &dyn Fn(&Note) -> bool| notes.iter().any(f);
    if any(&|n| n.effects.vibrato == Some(Vibrato::Wide)) {
        data |= ptb::POS_WIDE_VIBRATO;
    } else if any(&|n| n.effects.vibrato.is_some()) {
        data |= ptb::POS_VIBRATO;
    }
    // An arrow up rolls from the lowest string: OxiGuitar's down.
    let roll = fx.arpeggio.or_else(|| fx.stroke.map(|s| s.direction));
    if fx.stroke.is_some() {
        log.lost("Strums are written as arpeggios", at.to_owned());
    }
    match roll {
        Some(StrokeDirection::Down) => data |= ptb::POS_ARPEGGIO_UP,
        Some(StrokeDirection::Up) => data |= ptb::POS_ARPEGGIO_DOWN,
        None => {}
    }
    match fx.pick_stroke {
        Some(StrokeDirection::Up) => data |= ptb::POS_PICK_UP,
        Some(StrokeDirection::Down) => data |= ptb::POS_PICK_DOWN,
        None => {}
    }
    if any(&|n| n.effects.staccato) {
        data |= ptb::POS_STACCATO;
    }
    if any(&|n| n.effects.accent == Some(Accent::Heavy)) {
        data |= ptb::POS_SFORZANDO;
    } else if any(&|n| n.effects.accent == Some(Accent::Normal)) {
        data |= ptb::POS_MARCATO;
    }
    if fx.tremolo_picking.is_some() || any(&|n| n.effects.tremolo_picking.is_some()) {
        data |= ptb::POS_TREMOLO_PICKING;
        let speed = fx
            .tremolo_picking
            .or_else(|| notes.iter().find_map(|n| n.effects.tremolo_picking));
        if speed != Some(NoteValue::ThirtySecond) {
            log.note(
                "Tremolo picking is written at thirty-seconds, Power Tab's one speed",
                at.to_owned(),
            );
        }
    }
    if any(&|n| n.effects.palm_mute) {
        data |= ptb::POS_PALM_MUTING;
    }
    match fx.technique {
        Some(BeatTechnique::Tap) => data |= ptb::POS_TAP,
        Some(_) => log.lost("Slapping and popping aren't kept", at.to_owned()),
        None => {}
    }
    match beat.grace {
        Some(GraceKind::BeforeBeat) => data |= ptb::POS_ACCIACCATURA,
        Some(GraceKind::OnBeat) => data |= ptb::POS_APPOGGIATURA,
        None => {}
    }
    if fx.let_ring || any(&|n| n.effects.let_ring) {
        data |= ptb::POS_LET_RING;
    }
    if fermata {
        data |= ptb::POS_FERMATA;
    }
    // Irregular groups: every beat carries the timing (TuxGuitar reads it
    // on each), the first and last are marked.
    let mut beaming = 0u16;
    if let Some(t) = group.tuplet {
        if d.tuplets.len() > 1 {
            log.lost(
                "Tuplets inside tuplets keep only the outer one",
                at.to_owned(),
            );
        }
        let notes = t.notes.clamp(1, 16);
        let over = t.in_time_of.clamp(1, 8);
        if (notes, over) != (t.notes, t.in_time_of) {
            log.lost(
                "Tuplets over 16 notes in the time of 8 aren't kept",
                at.to_owned(),
            );
        }
        beaming = (u16::from(notes - 1) << 3) | u16::from(over - 1);
        if group.start {
            data |= ptb::POS_GROUP_START;
        }
        if group.end {
            data |= ptb::POS_GROUP_END;
        }
        if !group.start && !group.end {
            data |= ptb::POS_GROUP_MIDDLE;
        }
    }
    let mut complex = Vec::new();
    if let Some(w) = &fx.whammy {
        complex.push(tremolo_bar(w, log, at));
    }
    match fx.fade {
        Some(Fade::In) => {
            complex.push((u32::from(ptb::SYMBOL_VOLUME_SWELL) << 24) | (13 << 8) | 104)
        }
        Some(Fade::Out) => {
            complex.push((u32::from(ptb::SYMBOL_VOLUME_SWELL) << 24) | (104 << 8) | 13)
        }
        Some(Fade::Swell) => log.lost(
            "Volume swells (up and down) aren't kept; fades in and out are",
            at.to_owned(),
        ),
        None => {}
    }
    named_losses(beat, log, at);
    let mut out_notes = Vec::new();
    if beat.kind == BeatKind::Notes {
        let mut used: Vec<u8> = notes.iter().filter_map(Note::string).collect();
        for note in notes {
            let placed;
            let note = match note.place {
                NotePlace::Fretted { .. } => note,
                NotePlace::Pitched(pitch) => {
                    let Some((string, fret)) = fretted(pitch.0, open, capo, &used) else {
                        log.lost("Notes no string can play are left out", at.to_owned());
                        continue;
                    };
                    used.push(string);
                    placed = Note {
                        place: NotePlace::Fretted { string, fret },
                        ..note.clone()
                    };
                    &placed
                }
            };
            if let Some(n) = self::note(note, beat.ottava, next, open, capo, log, at) {
                out_notes.push(n);
            }
        }
        if out_notes.is_empty() {
            data |= ptb::POS_REST;
        }
    }
    Position {
        position: index,
        beaming,
        data,
        complex,
        notes: out_notes,
    }
}

/// A string and fret for a note given only by its pitch (a voice or a
/// keyboard): the highest string not taken by the beat that plays it
/// within Power Tab's frets.
fn fretted(pitch: u8, open: &[u8], capo: u8, used: &[u8]) -> Option<(u8, u8)> {
    open.iter().enumerate().find_map(|(i, &o)| {
        let string = u8::try_from(i + 1).ok()?;
        let fret = pitch.checked_sub(o.saturating_add(capo))?;
        (fret <= MAX_FRET && !used.contains(&string)).then_some((string, fret))
    })
}

/// The marks of a beat Power Tab has no place for, each named.
fn named_losses(beat: &Beat, log: &mut Log, at: &str) {
    let fx = &beat.effects;
    let lost = [
        (beat.slur, "Slurs aren't kept"),
        (
            beat.hairpin.is_some(),
            "Crescendo and decrescendo hairpins aren't kept",
        ),
        (beat.barre.is_some(), "Barres aren't kept"),
        (beat.slash, "Slash notation is written as notes"),
        (fx.wah.is_some(), "Wah marks aren't kept"),
        (fx.pedal.is_some(), "Pedal marks aren't kept"),
        (fx.rasgueado.is_some(), "Rasgueados aren't kept"),
        (fx.golpe.is_some(), "Golpes aren't kept"),
        (fx.pick_scrape.is_some(), "Pick scrapes aren't kept"),
        (fx.dead_slap, "Dead slaps aren't kept"),
        (fx.bridge_vibrato.is_some(), "Whammy-bar vibrato isn't kept"),
        (
            beat.beaming != Default::default(),
            "Beaming chosen by hand isn't kept",
        ),
        (
            beat.notes.iter().any(|n| n.effects.ornament.is_some()),
            "Ornaments aren't kept",
        ),
        (
            beat.notes
                .iter()
                .any(|n| n.effects.left_finger.is_some() || n.effects.right_finger.is_some()),
            "Fingerings aren't kept",
        ),
        (
            beat.notes.iter().any(|n| n.effects.string_number),
            "String numbers aren't kept",
        ),
        (
            beat.notes.iter().any(|n| {
                matches!(
                    n.effects.harmonic,
                    Some(Harmonic::Pinch | Harmonic::Semi | Harmonic::Feedback)
                )
            }),
            "Pinch, semi and feedback harmonics aren't kept",
        ),
    ];
    for (is, what) in lost {
        if is {
            log.lost(what, at.to_owned());
        }
    }
}

/// A note as Power Tab's: string and fret, flags, and up to three complex
/// symbols (slide, bend, then a harmonic or trill).
#[allow(clippy::too_many_arguments)]
fn note(
    note: &Note,
    ottava: Option<Ottava>,
    next: &BTreeMap<u8, u8>,
    open: &[u8],
    capo: u8,
    log: &mut Log,
    at: &str,
) -> Option<ptb::Note> {
    let strings = open.len();
    let NotePlace::Fretted { string, fret } = note.place else {
        log.lost("Notes with no string are left out", at.to_owned());
        return None;
    };
    if usize::from(string) > strings || string == 0 {
        log.lost(
            "Power Tab has at most seven strings: the lowest others, and their notes, are left out",
            at.to_owned(),
        );
        return None;
    }
    if fret > MAX_FRET {
        log.lost("Frets past the 29th aren't kept", at.to_owned());
        return None;
    }
    let fx = &note.effects;
    let mut simple = 0u16;
    if note.tie {
        simple |= ptb::NOTE_TIED;
    }
    if fx.dead {
        simple |= ptb::NOTE_MUTED;
    }
    if fx.left_hand_tap {
        // A hammer-on from nowhere.
        simple |= ptb::NOTE_HAMMER_ON | ptb::NOTE_NOWHERE;
    } else if fx.hammer_pull {
        let lower = next.get(&string).is_some_and(|&n| n < fret);
        simple |= if lower {
            ptb::NOTE_PULL_OFF
        } else {
            ptb::NOTE_HAMMER_ON
        };
    }
    if fx.harmonic == Some(Harmonic::Natural) {
        simple |= ptb::NOTE_NATURAL_HARMONIC;
    }
    if fx.ghost {
        simple |= ptb::NOTE_GHOST;
    }
    simple |= match ottava {
        Some(Ottava::Alta8) => ptb::NOTE_8VA,
        Some(Ottava::Alta15) => ptb::NOTE_15MA,
        Some(Ottava::Bassa8) => ptb::NOTE_8VB,
        Some(Ottava::Bassa15) => ptb::NOTE_15MB,
        None => 0,
    };
    let mut complex = Vec::new();
    let into = fx.slides.iter().find_map(|s| match s {
        Slide::InFromBelow => Some(1u32),
        Slide::InFromAbove => Some(2),
        _ => None,
    });
    let out = fx.slides.iter().find_map(|s| match s {
        Slide::Shift => Some(1u32),
        Slide::Legato => Some(2),
        Slide::OutDown => Some(3),
        Slide::OutUp => Some(4),
        _ => None,
    });
    if into.is_some() || out.is_some() {
        if fx.slides.len() > 2 {
            log.lost(
                "Only a slide into and a slide out of each note are kept",
                at.to_owned(),
            );
        }
        complex.push(
            (u32::from(ptb::SYMBOL_SLIDE) << 24)
                | (into.unwrap_or(0) << 16)
                | (out.unwrap_or(0) << 8),
        );
    }
    if let Some(b) = &fx.bend {
        complex.push(bend(b, log, at));
    }
    match fx.harmonic {
        Some(Harmonic::Tapped { fret }) => {
            complex.push((u32::from(ptb::SYMBOL_TAPPED_HARMONIC) << 24) | u32::from(fret));
        }
        Some(Harmonic::Artificial { semitones }) => {
            let base = open
                .get(usize::from(string - 1))
                .map_or(0, |&o| o.saturating_add(capo).saturating_add(fret));
            complex.push(artificial_harmonic(base, semitones, log, at));
        }
        _ => {}
    }
    if let Some(t) = fx.trill {
        if t.speed != NoteValue::Sixteenth {
            log.note(
                "Trills are written at sixteenths, Power Tab's one speed",
                at.to_owned(),
            );
        }
        complex
            .push((u32::from(ptb::SYMBOL_TRILL) << 24) | (u32::from(t.fret.min(MAX_FRET)) << 16));
    }
    if complex.len() > 3 {
        log.lost(
            "A note keeps at most three of slide, bend, harmonic and trill",
            at.to_owned(),
        );
        complex.truncate(3);
    }
    Some(ptb::Note {
        string_data: ((string - 1) << 5) | fret,
        simple,
        complex,
    })
}

/// An artificial harmonic `semitones` above `base`, the fretted note's
/// sounding pitch: the key (pitch class) of the harmonic and its octave
/// above the octave after the note's, as the reader works the pitch back
/// out (Power Tab Editor 2's `getArtificialHarmonicPitch`).
fn artificial_harmonic(base: u8, semitones: u8, log: &mut Log, at: &str) -> u32 {
    let pitch = u32::from(base) + u32::from(semitones);
    let key = pitch % 12;
    let octave = (pitch / 12).checked_sub(u32::from(base) / 12 + 1);
    if !matches!(octave, Some(0..=2)) {
        log.lost(
            "Artificial harmonics less than an octave above the note, or more than three, are written an octave above",
            at.to_owned(),
        );
    }
    let octave = octave.unwrap_or(0).min(2);
    (u32::from(ptb::SYMBOL_ARTIFICIAL_HARMONIC) << 24) | (octave << 16) | (1 << 8) | key
}

/// Tempo markers: the initial tempo, each tempo change, and where the
/// triplet feel changes.
fn tempo_markers(
    score: &Score,
    which: usize,
    keys: &[Vec<Key>],
    systems: &[Layout],
    log: &mut Log,
) -> Vec<ptb::TempoMarker> {
    // (system, position) -> marker, so a feel change joins a tempo change
    // at the same place.
    let mut out: BTreeMap<(usize, u8), ptb::TempoMarker> = BTreeMap::new();
    let marker = |kind: u32, bpm: f64, label: &str| ptb::TempoMarker {
        symbol: ptb::SystemSymbol {
            system: 0,
            position: 0,
            // A quarter note's beats.
            data: (kind << 27) | (2 << 23) | (bpm.round().clamp(0.0, 65535.0) as u32),
        },
        description: label.to_owned(),
    };
    out.insert((0, 0), marker(1, score.initial_tempo, &score.tempo_label));
    for (b, bar) in score.master_bars.iter().enumerate() {
        for change in &bar.tempo_changes {
            if change.linear {
                log.lost(
                    "Gradual tempo changes are written as sudden ones",
                    place(b, 0),
                );
            }
            if let Some(at) = position_at(systems, keys, which, b, change.position) {
                out.insert(at, marker(1, change.bpm, &change.label));
            }
        }
    }
    let mut feel = TripletFeel::None;
    for (b, bar) in score.master_bars.iter().enumerate() {
        if bar.triplet_feel == feel {
            continue;
        }
        let code: u32 = match bar.triplet_feel {
            TripletFeel::Triplet8th => 1,
            TripletFeel::Triplet16th => 2,
            TripletFeel::None => 3,
            _ => {
                log.lost(
                    "Dotted and Scottish feels aren't kept; triplet feels are",
                    place(b, 0),
                );
                continue;
            }
        };
        feel = bar.triplet_feel;
        let Some(at) = position_at(systems, keys, which, b, Ratio::ZERO) else {
            continue;
        };
        let m = out.entry(at).or_insert_with(|| marker(0, 0.0, ""));
        m.symbol.data |= code << 16;
    }
    out.into_iter()
        .map(|((system, position), mut m)| {
            m.symbol.system = system as u16;
            m.symbol.position = position;
            m
        })
        .collect()
}

/// What tracks put at positions of the system: chord names and diagrams,
/// dynamics where the notes' loudness changes, texts as floating text.
fn marks(
    score: &Score,
    seats: &[Seat],
    keys: &[Vec<Key>],
    systems: &[Layout],
    out: &mut ptb::Score,
    log: &mut Log,
) {
    let which = seats[0].score;
    for seat in seats {
        let track = &score.tracks[seat.track];
        let Some(source) = track.staves.first() else {
            continue;
        };
        // Every chord diagram of the track, used or not.
        for c in &track.chords {
            if let Some(name) = chord::parse(&c.name) {
                diagram(c, name, out);
            }
        }
        let mut loudness = Dynamic::default();
        for (b, bar) in source.bars.iter().enumerate() {
            for (vi, voice) in voices(bar, score.master_bars[b].time_signature) {
                let voice = voice.as_ref();
                let voice_keys = voice_keys(voice);
                for (i, beat) in voice.beats.iter().enumerate() {
                    let Some((si, index)) = position_of(systems, keys, which, b, voice_keys[i])
                    else {
                        continue;
                    };
                    let at = place(b, seat.track);
                    if let Some(c) = beat.chord.and_then(|c| track.chords.get(c)) {
                        chord_text(c, si, index, out, log, &at);
                    }
                    if vi > 0 {
                        continue;
                    }
                    // The first voice's loudness: a marked dynamic, or a
                    // change in its notes'.
                    let heard = beat.effects.dynamic.or_else(|| {
                        beat.notes
                            .first()
                            .map(|n| n.dynamic)
                            .filter(|&d| d != loudness)
                    });
                    if let Some(d) = heard {
                        loudness = d;
                        out.dynamics.push(ptb::Dynamic {
                            system: si as u16,
                            staff: seat.staff as u8,
                            position: index,
                            data: (u16::from(volume(d)) << 8) | u16::from(ptb::VOLUME_NOT_SET),
                        });
                    }
                    if !beat.text.is_empty() {
                        out.floating_texts.push(ptb::FloatingText {
                            text: beat.text.clone(),
                            rect: text_rect(index, si, out),
                        });
                    }
                }
            }
        }
    }
}

/// Where a text over position `index` of system `si` goes on the page:
/// inside the system's rectangle, at the position's place.
fn text_rect(index: u8, si: usize, out: &ptb::Score) -> Rect {
    let system = &out.systems[si];
    let spacing = i32::from(system.position_spacing);
    let left = system.rect.left + 22 + i32::from(index) * spacing + spacing / 2;
    let top = system.rect.top + 2;
    Rect {
        left,
        top,
        right: left + 60,
        bottom: top + 15,
    }
}

/// A chord name at a position, with its diagram in the score's list if it
/// has frets.
fn chord_text(
    c: &oxiguitar_model::ChordDiagram,
    si: usize,
    index: u8,
    out: &mut ptb::Score,
    log: &mut Log,
    at: &str,
) {
    let Some(name) = chord::parse(&c.name) else {
        log.lost(
            "Chord names Power Tab can't spell (it has fourteen kinds of chord and sixteen alterations) aren't kept",
            at.to_owned(),
        );
        return;
    };
    let system = &mut out.systems[si];
    if !system.chord_texts.iter().any(|t| t.position == index) {
        system.chord_texts.push(ptb::ChordText {
            position: index,
            name,
        });
        system.chord_texts.sort_by_key(|t| t.position);
    }
    diagram(c, name, out);
}

/// A chord diagram in the score's list, once a chord, if it has frets.
fn diagram(c: &oxiguitar_model::ChordDiagram, name: ptb::ChordName, out: &mut ptb::Score) {
    if !c.frets.is_empty() && !out.chord_diagrams.iter().any(|d| d.name == name) {
        out.chord_diagrams.push(ptb::ChordDiagram {
            name,
            top_fret: c.first_fret.min(24),
            frets: c
                .frets
                .iter()
                .take(MAX_STRINGS)
                .map(|f| f.map_or(0xfe, |f| f.min(24)))
                .collect(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(points: &[(i64, i32)]) -> Bend {
        Bend {
            points: points
                .iter()
                .map(|&(at, cents)| oxiguitar_model::BendPoint {
                    offset: Ratio::new(at, 100).unwrap(),
                    cents,
                })
                .collect(),
        }
    }

    #[test]
    fn bends_take_the_nearest_power_tab_kind() {
        let mut log = Log::default();
        let kind = |b: u32| (b >> 20) & 0xf;
        let bent = |b: u32| (b >> 4) & 0xf;
        // Up and held: a bend; up and back: bend and release; starting
        // bent: pre-bends; flat: an immediate release.
        let b = bend(&curve(&[(0, 0), (10, 100), (100, 100)]), &mut log, "");
        assert_eq!((kind(b), bent(b)), (2, 2));
        let b = bend(&curve(&[(0, 0), (50, 200), (100, 0)]), &mut log, "");
        assert_eq!((kind(b), bent(b)), (1, 4));
        assert_eq!(kind(bend(&curve(&[(0, 100), (100, 100)]), &mut log, "")), 3);
        assert_eq!(kind(bend(&curve(&[(0, 100), (100, 0)]), &mut log, "")), 4);
        assert_eq!(kind(bend(&curve(&[(0, 200), (100, 100)]), &mut log, "")), 6);
        assert_eq!(kind(bend(&curve(&[(0, 0), (100, 0)]), &mut log, "")), 7);
        assert!(log.into_entries().is_empty());
    }

    #[test]
    fn whammy_takes_the_nearest_tremolo_bar() {
        let mut log = Log::default();
        let kind = |w: u32| (w >> 16) & 0xff;
        let pitch = |w: u32| w & 0xff;
        let w = tremolo_bar(&curve(&[(0, 0), (100, -300)]), &mut log, "");
        assert_eq!((kind(w), pitch(w)), (2, 6));
        let w = tremolo_bar(
            &curve(&[(0, 0), (15, -100), (30, 0), (100, 0)]),
            &mut log,
            "",
        );
        assert_eq!((kind(w), pitch(w)), (0, 2));
        let w = tremolo_bar(
            &curve(&[(0, 0), (15, 100), (30, 0), (100, 0)]),
            &mut log,
            "",
        );
        assert_eq!(kind(w), 6);
        assert_eq!(
            kind(tremolo_bar(&curve(&[(0, 100), (100, 100)]), &mut log, "")),
            3
        );
    }

    #[test]
    fn tuplet_groups_close_on_a_plain_length() {
        let t = |value| {
            let mut b = Beat {
                kind: BeatKind::Notes,
                duration: oxiguitar_model::Duration::new(value),
                ..Beat::default()
            };
            b.duration.tuplets = vec![Tuplet::TRIPLET];
            b
        };
        // Two triplets of eighths, back to back, then a plain quarter.
        let mut beats = vec![t(NoteValue::Eighth); 6];
        beats.push(Beat::default());
        let groups = tuplet_groups(&Voice { beats });
        let marks: Vec<(bool, bool)> = groups.iter().map(|g| (g.start, g.end)).collect();
        assert_eq!(
            marks,
            [
                (true, false),
                (false, false),
                (false, true),
                (true, false),
                (false, false),
                (false, true),
                (false, false),
            ]
        );
        assert!(groups[6].tuplet.is_none());
    }

    #[test]
    fn pitches_go_on_the_highest_free_string() {
        let open = [64, 59, 55, 50, 45, 40];
        assert_eq!(fretted(64, &open, 0, &[]), Some((1, 0)));
        assert_eq!(fretted(64, &open, 0, &[1]), Some((2, 5)));
        assert_eq!(fretted(64, &open, 2, &[]), Some((2, 3)));
        assert_eq!(fretted(30, &open, 0, &[]), None);
    }

    #[test]
    fn closing_barlines() {
        let bar = |repeat_end, double_bar| MasterBar {
            repeat_end,
            double_bar,
            ..MasterBar::default()
        };
        assert_eq!(closing(&bar(Some(3), true)), (ptb::BAR_REPEAT_END << 5) | 3);
        assert_eq!(closing(&bar(None, true)), ptb::BAR_DOUBLE << 5);
        assert_eq!(closing(&bar(None, false)), 0);
    }

    #[test]
    fn systems_hold_four_bars_unless_design_mode_says() {
        let mut score = Score::new();
        score.master_bars = vec![MasterBar::default(); 10];
        let keys = [
            vec![vec![(Ratio::ZERO, 0)]; 10],
            vec![vec![(Ratio::ZERO, 0)]; 10],
        ];
        let counts = |score: &Score| -> Vec<usize> {
            systems(score, &keys).iter().map(|s| s.bars.len()).collect()
        };
        assert_eq!(counts(&score), [4, 4, 2]);
        score.layout = vec![3, 5];
        assert_eq!(counts(&score), [3, 5, 2]);
    }
}
