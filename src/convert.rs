// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors
// Ported in part from Power Tab Editor 2 (github.com/powertab/powertabeditor),
// Copyright (C) Cameron White and the Power Tab Editor contributors,
// GPL-3.0-or-later.

//! One of a Power Tab file's two scores (guitar or bass) as OxiGuitar's
//! score: bars shared by every track, a track per guitar.
//!
//! Power Tab lays music out in systems (lines of the page). A system's
//! barlines sit at position indices, and a bar holds the positions from its
//! barline up to the next. Each staff of a system has two voices of
//! positions; guitars are put on staves (or on the rhythm slashes above
//! them) by "guitar in" marks, which hold from their position until
//! changed, and several guitars can play one staff. So each guitar becomes
//! a track: it plays the staff it is on, and rests (of the same lengths)
//! where it is on none. Music no guitar plays keeps its place, in a track
//! of its own, muted as Power Tab leaves it silent.
//!
//! Everything else placed by position (tempo markers, chord names,
//! dynamics, directions, alternate endings) goes to the bar holding the
//! position and the beat at or before it. Design: `docs/design.md`.

use oxiguitar_model::{
    Bar, Beat, BeatKind, ChordDiagram, Clef, Color, Direction, Dynamic, Fermata, FermataKind,
    Instrument, KeyMode, KeySignature, Marker, MasterBar, Mix, Pitch, Ratio, Score, Staff,
    TempoChange, TimeSignature, Track, TripletFeel, Voice,
};

use crate::beats::{self, Slot, Strings};
use crate::chord;
use crate::log::{Log, place};
use crate::ptb::{self, Barline, Position, System};
use crate::time;

/// One score of the file, converted.
pub(crate) struct Part {
    pub(crate) score: Score,
    /// A tempo marker set the tempo at the start.
    pub(crate) tempo_set: bool,
}

/// Where a guitar plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seat {
    /// A staff of the system, by index.
    Staff(u8),
    /// The rhythm slashes above the staves.
    Slashes,
}

/// Where a track plays in a bar: from each position index on, the first
/// from the bar's start.
type Timeline = Vec<(u8, Option<Seat>)>;

/// Where `timeline` plays at position `index`.
fn active(timeline: &[(u8, Option<Seat>)], index: u8) -> Option<Seat> {
    timeline
        .iter()
        .rev()
        .find(|(from, _)| *from <= index)
        .and_then(|(_, seat)| *seat)
}

/// The staff (or the slashes) a track plays in a bar: the last it is on
/// there. A guitar moving from one staff to another inside a bar plays
/// the second; that bar's beats on the first are left to the others.
fn played(timeline: &[(u8, Option<Seat>)]) -> Option<Seat> {
    timeline.iter().rev().find_map(|(_, seat)| *seat)
}

/// A bar of a system: the positions from `start` to before `end`.
struct SourceBar<'a> {
    system: usize,
    start: u16,
    end: u16,
    /// The barline it starts with, and the one it ends with.
    open: &'a Barline,
    close: &'a Barline,
    /// How many bars it stands for: more than one for a multibar rest.
    copies: usize,
    /// Its first master bar.
    first: usize,
}

impl SourceBar<'_> {
    fn holds(&self, index: u8) -> bool {
        (self.start..self.end).contains(&u16::from(index))
    }
}

/// A staff voice of a system, converted, in position order, with the
/// positions it came from.
struct VoiceSlots<'a> {
    slots: Vec<Slot>,
    sources: Vec<&'a Position>,
}

/// A track being built: its bars and, for each, the position index of
/// every beat of its first voice (where chord names and dynamics go).
struct Building {
    track: Track,
    indices: Vec<Vec<u8>>,
    /// Where it plays in each source bar.
    seats: Vec<Timeline>,
    /// It plays notes somewhere.
    plays: bool,
}

/// A score of the file as OxiGuitar's. Guitars that play nowhere are left
/// out, unless `idle` asks for them (a file with no music at all).
pub(crate) fn part(score: &ptb::Score, name: &str, idle: bool, log: &mut Log) -> Part {
    let mut bars = layout(score);
    let slots: Vec<Vec<[VoiceSlots<'_>; 2]>> = score
        .systems
        .iter()
        .enumerate()
        .map(|(si, system)| {
            system
                .staves
                .iter()
                .map(|staff| {
                    staff.voices.each_ref().map(|positions| {
                        let mut sources: Vec<&Position> = positions.iter().collect();
                        sources.sort_by_key(|p| p.position);
                        let at = place(first_master(&bars, si), name);
                        let mut slots: Vec<Slot> = sources
                            .iter()
                            .map(|p| beats::position(p, log, &at))
                            .collect();
                        beats::tuplets(&sources, &mut slots);
                        VoiceSlots { slots, sources }
                    })
                })
                .collect()
        })
        .collect();
    let slash_slots = rhythm_slashes(score, &bars, name, log);

    let mut out = Score::new();
    let mut tempo_set = false;
    master_bars(
        &mut bars,
        score,
        &slots,
        &slash_slots,
        &mut out,
        &mut tempo_set,
        name,
        log,
    );

    let seats = seats(score, &bars);
    let mut tracks: Vec<Building> = score
        .guitars
        .iter()
        .enumerate()
        .map(|(g, guitar)| {
            let staff = Staff {
                tuning: guitar
                    .tuning
                    .notes
                    .iter()
                    .map(|&n| Pitch(n.min(127)))
                    .collect(),
                capo: guitar.capo,
                transposition: guitar.tuning.notation_offset(),
                ..Staff::default()
            };
            let mut b = Building {
                track: Track {
                    name: guitar.description.clone(),
                    instrument: Instrument {
                        // 255 has been seen in files; Power Tab plays it as
                        // a piano (Power Tab Editor 2, bug 332).
                        midi_program: if guitar.preset > 127 {
                            0
                        } else {
                            guitar.preset
                        },
                        percussion: false,
                    },
                    mix: Mix {
                        volume: f32::from(guitar.initial_volume.min(127)) / 127.0,
                        pan: ((f32::from(guitar.pan.min(127)) - 64.0) / 64.0).clamp(-1.0, 1.0),
                        ..Mix::default()
                    },
                    staves: vec![staff],
                    ..Track::default()
                },
                indices: Vec::new(),
                seats: Vec::new(),
                plays: false,
            };
            for (i, bar) in bars.iter().enumerate() {
                let timeline = seats[i].get(g).cloned().unwrap_or_default();
                let system = &score.systems[bar.system];
                fill(
                    &mut b,
                    bar,
                    timeline,
                    system,
                    &slots,
                    &slash_slots,
                    &out,
                    log,
                    name,
                );
            }
            b
        })
        .collect();
    tracks.retain(|t| idle || t.plays);
    orphans(
        score,
        &bars,
        &seats,
        &slots,
        &slash_slots,
        &out,
        &mut tracks,
        log,
        name,
    );
    chord_texts(score, &bars, &mut tracks, log, name);
    dynamics(score, &bars, &mut tracks);
    floating_texts(score, &bars, &mut tracks);

    out.tracks = tracks.into_iter().map(|t| t.track).collect();
    for track in &mut out.tracks {
        for staff in &mut track.staves {
            loudness(staff);
        }
    }
    Part {
        score: out,
        tempo_set,
    }
}

/// The master bar a system's first bar starts, for log places.
fn first_master(bars: &[SourceBar<'_>], system: usize) -> usize {
    bars.iter().position(|b| b.system == system).unwrap_or(0)
}

/// Every bar of every system, in order. A system ends with a bar from its
/// last barline to its end bar; when that bar is empty and its barline
/// plain (a barline drawn just before the end), it is no bar, and the end
/// bar closes the bar before it.
fn layout(score: &ptb::Score) -> Vec<SourceBar<'_>> {
    let mut out = Vec::new();
    for (si, system) in score.systems.iter().enumerate() {
        let used = |start: u16, end: u16| {
            let r = start..end;
            system
                .staves
                .iter()
                .flat_map(|s| s.voices.iter().flatten())
                .any(|p| r.contains(&u16::from(p.position)))
                || system
                    .rhythm_slashes
                    .iter()
                    .any(|p| r.contains(&u16::from(p.position)))
        };
        let last = system
            .staves
            .iter()
            .flat_map(|s| s.voices.iter().flatten())
            .map(|p| p.position)
            .chain(system.rhythm_slashes.iter().map(|p| p.position))
            .max()
            .map_or(0, |p| u16::from(p) + 1);
        let mut inner: Vec<&Barline> = system.barlines.iter().filter(|b| b.position > 0).collect();
        inner.sort_by_key(|b| b.position);
        inner.dedup_by_key(|b| b.position);
        let mut bounds = vec![&system.start_bar];
        bounds.extend(inner);
        let end = last.max(bounds.last().map_or(0, |b| u16::from(b.position) + 1));
        let from = out.len();
        for (i, open) in bounds.iter().enumerate() {
            let start = if i == 0 { 0 } else { u16::from(open.position) };
            let (stop, close) = match bounds.get(i + 1) {
                Some(next) => (u16::from(next.position), *next),
                None => (end, &system.end_bar),
            };
            out.push(SourceBar {
                system: si,
                start,
                end: stop,
                open,
                close,
                copies: 1,
                first: 0,
            });
        }
        let count = out.len() - from;
        if count > 1
            && let Some(tail) = out.last()
            && !used(tail.start, tail.end)
            && tail.open.kind() == 0
            && tail.open.rehearsal_letter().is_none()
            && !tail.open.key_shown()
            && !tail.open.time.shown()
        {
            out.pop();
            if let Some(prev) = out.last_mut() {
                prev.close = &system.end_bar;
                prev.end = end;
            }
        }
        // A multibar rest stands for its bars.
        for bar in &mut out[from..] {
            bar.copies = system
                .staves
                .iter()
                .flat_map(|s| s.voices.iter().flatten())
                .filter(|p| bar.holds(p.position))
                .filter_map(Position::multibar_rest)
                .map(usize::from)
                .max()
                .unwrap_or(1)
                .max(1);
        }
    }
    out
}

/// The rhythm slashes of every system, as slashed beats playing the
/// chords named above them.
fn rhythm_slashes(
    score: &ptb::Score,
    bars: &[SourceBar<'_>],
    name: &str,
    log: &mut Log,
) -> Vec<Vec<Slot>> {
    // Every chord name, in score order, with its id (its place here).
    let mut chords: Vec<(usize, u8, ptb::ChordName)> = score
        .systems
        .iter()
        .enumerate()
        .flat_map(|(si, s)| s.chord_texts.iter().map(move |c| (si, c.position, c.name)))
        .collect();
    chords.sort_by_key(|c| (c.0, c.1));
    let mut last = (None, Vec::new());
    score
        .systems
        .iter()
        .enumerate()
        .map(|(si, system)| {
            let mut slashes: Vec<&ptb::RhythmSlash> = system.rhythm_slashes.iter().collect();
            slashes.sort_by_key(|s| s.position);
            let chord_at = |slash: &ptb::RhythmSlash| {
                let id = chords
                    .iter()
                    .rposition(|c| (c.0, c.1) <= (si, slash.position))?;
                let wanted = chords[id].2;
                let frets = score
                    .chord_diagrams
                    .iter()
                    .find(|d| same_chord(d.name, wanted))
                    .map(|d| d.frets.iter().map(|&f| (f < 0xfe).then_some(f)).collect())
                    .unwrap_or_default();
                Some((id, frets))
            };
            let at = place(first_master(bars, si), name);
            beats::slashes(&slashes, chord_at, &mut last, log, &at)
        })
        .collect()
}

/// Two chord names name the same chord (their display details aside).
fn same_chord(a: ptb::ChordName, b: ptb::ChordName) -> bool {
    a.key == b.key && a.formula == b.formula && a.modifications == b.modifications
}

/// The slots of `voice` in a bar.
fn in_bar<'s>(slots: &'s [Slot], bar: &SourceBar<'_>) -> impl Iterator<Item = &'s Slot> {
    slots.iter().filter(move |s| bar.holds(s.index))
}

/// When each beat starts, from the bar's start, in whole notes.
fn offsets<'s>(slots: impl Iterator<Item = &'s Slot>) -> Vec<(u8, Ratio)> {
    let mut at = Ratio::ZERO;
    let mut out = Vec::new();
    for slot in slots {
        out.push((slot.index, at));
        if slot.beat.grace.is_none() {
            at = slot
                .beat
                .duration
                .length()
                .and_then(|l| at.checked_add(l))
                .unwrap_or(at);
        }
    }
    out
}

/// Where position `index` falls in `bar`, in whole notes from its start:
/// when the beat at or before it starts, on the first staff with music
/// there (else the rhythm slashes).
fn time_of(
    bar: &SourceBar<'_>,
    index: u8,
    slots: &[Vec<[VoiceSlots<'_>; 2]>],
    slash_slots: &[Vec<Slot>],
) -> Ratio {
    let staves = slots.get(bar.system).map(Vec::as_slice).unwrap_or(&[]);
    let timeline = staves
        .iter()
        .map(|v| offsets(in_bar(&v[0].slots, bar)))
        .find(|t| !t.is_empty())
        .or_else(|| slash_slots.get(bar.system).map(|s| offsets(in_bar(s, bar))))
        .unwrap_or_default();
    timeline
        .iter()
        .rev()
        .find(|(i, _)| *i <= index)
        .map_or(Ratio::ZERO, |(_, at)| *at)
}

/// The source bar holding position `index` of `system`: the last one of
/// the system for an index past its end.
fn locate(bars: &[SourceBar<'_>], system: usize, index: u8) -> Option<usize> {
    bars.iter()
        .position(|b| b.system == system && b.holds(index))
        .or_else(|| bars.iter().rposition(|b| b.system == system))
}

/// The master bars: signatures, repeats, rehearsal signs, tempos, endings,
/// directions and fermatas.
#[allow(clippy::too_many_arguments)]
fn master_bars(
    bars: &mut [SourceBar<'_>],
    score: &ptb::Score,
    slots: &[Vec<[VoiceSlots<'_>; 2]>],
    slash_slots: &[Vec<Slot>],
    out: &mut Score,
    tempo_set: &mut bool,
    name: &str,
    log: &mut Log,
) {
    let mut time = TimeSignature::COMMON;
    let mut key = KeySignature::default();
    for (i, bar) in bars.iter_mut().enumerate() {
        // The first bar takes its signatures as stored, shown or not; the
        // others only those shown, which start there.
        if i == 0 || bar.open.time.shown() {
            time = TimeSignature {
                numerator: bar.open.time.beats(),
                denominator: bar.open.time.beat_value(),
            };
        }
        if i == 0 || bar.open.key_shown() {
            key = KeySignature {
                fifths: bar.open.key_fifths(),
                mode: if bar.open.key_minor() {
                    KeyMode::Minor
                } else {
                    KeyMode::Major
                },
            };
        }
        bar.first = out.master_bars.len();
        for copy in 0..bar.copies {
            let first = copy == 0;
            let last = copy + 1 == bar.copies;
            let close = bar.close.kind();
            out.master_bars.push(MasterBar {
                time_signature: time,
                key_signature: key,
                repeat_start: first && bar.open.kind() == ptb::BAR_REPEAT_START,
                repeat_end: (last && close == ptb::BAR_REPEAT_END)
                    .then(|| bar.close.repeat_count().max(2)),
                double_bar: last && matches!(close, ptb::BAR_DOUBLE | ptb::BAR_DOUBLE_FINE),
                marker: bar
                    .open
                    .rehearsal_letter()
                    .filter(|_| first)
                    .map(|letter| Marker {
                        letter: letter.to_string(),
                        text: bar.open.rehearsal_text.clone(),
                        color: Color { r: 255, g: 0, b: 0 },
                    }),
                ..MasterBar::default()
            });
        }
        // Fermatas, at the moment of their beat.
        let mut fermatas = Vec::new();
        for staff in slots.get(bar.system).map(Vec::as_slice).unwrap_or(&[]) {
            for voice in staff {
                for (slot, (_, at)) in
                    in_bar(&voice.slots, bar).zip(offsets(in_bar(&voice.slots, bar)))
                {
                    if slot.fermata && !fermatas.contains(&at) {
                        fermatas.push(at);
                    }
                }
            }
        }
        fermatas.sort();
        if let Some(m) = out.master_bars.get_mut(bar.first) {
            m.fermatas = fermatas
                .into_iter()
                .map(|position| Fermata {
                    position,
                    kind: FermataKind::Medium,
                    length: 0.0,
                })
                .collect();
        }
    }

    // Tempo markers, in score order; the triplet feel holds until changed.
    let mut markers: Vec<&ptb::TempoMarker> = score.tempo_markers.iter().collect();
    markers.sort_by_key(|m| (m.symbol.system, m.symbol.position));
    let mut feels: Vec<(usize, TripletFeel)> = Vec::new();
    for marker in markers {
        let Some(b) = locate(
            bars,
            usize::from(marker.symbol.system),
            marker.symbol.position,
        ) else {
            continue;
        };
        let bar = &bars[b];
        let at = place(bar.first, name);
        match marker.kind() {
            ptb::TEMPO_LISTESSO | ptb::TEMPO_ALTERATION => {
                log.lost(
                    "Ritardando, accelerando and l'istesso tempo marks aren't kept",
                    at,
                );
                continue;
            }
            _ => {}
        }
        match marker.triplet_feel() {
            1 => feels.push((bar.first, TripletFeel::Triplet8th)),
            2 => feels.push((bar.first, TripletFeel::Triplet16th)),
            3 | 4 => feels.push((bar.first, TripletFeel::None)),
            _ => {}
        }
        let bpm = f64::from(marker.beats_per_minute());
        if bpm <= 0.0 {
            continue;
        }
        // The beat counted, in quarter notes: half, dotted half, quarter,
        // dotted quarter … dotted thirty-second.
        const BEATS: [f64; 10] = [2.0, 3.0, 1.0, 1.5, 0.5, 0.75, 0.25, 0.375, 0.125, 0.1875];
        let quarters = BEATS
            .get(usize::from(marker.beat_type()))
            .copied()
            .unwrap_or(1.0);
        let bpm = bpm * quarters;
        let position = time_of(bar, marker.symbol.position, slots, slash_slots);
        if bar.first == 0 && position == Ratio::ZERO && !*tempo_set {
            out.initial_tempo = bpm;
            out.tempo_label = marker.description.clone();
            *tempo_set = true;
        } else if let Some(m) = out.master_bars.get_mut(bar.first) {
            m.tempo_changes.push(TempoChange {
                position,
                bpm,
                label: marker.description.clone(),
                linear: false,
            });
        }
    }
    for (from, feel) in feels {
        for m in out.master_bars.iter_mut().skip(from) {
            m.triplet_feel = feel;
        }
    }

    // Alternate endings: on their bar and, when a repeat end follows
    // before another ending or repeat starts, every bar up to it.
    for ending in &score.alternate_endings {
        if let Some(b) = locate(bars, usize::from(ending.system), ending.position)
            && let Some(m) = out.master_bars.get_mut(bars[b].first)
        {
            m.alternate_endings |= ending.ending_numbers();
        }
    }
    let own: Vec<u16> = out
        .master_bars
        .iter()
        .map(|m| m.alternate_endings)
        .collect();
    for (i, &mask) in own.iter().enumerate() {
        if mask == 0 || out.master_bars[i].repeat_end.is_some() {
            continue;
        }
        let end = (i + 1..own.len())
            .take_while(|&j| own[j] == 0 && !out.master_bars[j].repeat_start)
            .find(|&j| out.master_bars[j].repeat_end.is_some());
        if let Some(end) = end {
            for m in &mut out.master_bars[i + 1..=end] {
                m.alternate_endings = mask;
            }
        }
    }

    // Directions: signs and jumps on their bar.
    for (si, system) in score.systems.iter().enumerate() {
        for direction in &system.directions {
            let Some(b) = locate(bars, si, direction.position) else {
                continue;
            };
            let first = bars[b].first;
            for &symbol in &direction.symbols {
                let Some(d) = direction_of((symbol >> 8) as u8) else {
                    continue;
                };
                if let Some(m) = out.master_bars.get_mut(first)
                    && !m.directions.contains(&d)
                {
                    m.directions.push(d);
                }
            }
        }
    }
}

/// Power Tab's direction symbols, by number.
fn direction_of(kind: u8) -> Option<Direction> {
    use Direction as D;
    Some(match kind {
        0x00 => D::Coda,
        0x01 => D::DoubleCoda,
        0x02 => D::Segno,
        0x03 => D::SegnoSegno,
        0x04 => D::Fine,
        0x05 => D::DaCapo,
        0x06 => D::DalSegno,
        0x07 => D::DalSegnoSegno,
        0x08 => D::ToCoda,
        0x09 => D::ToDoubleCoda,
        0x0a => D::DaCapoAlCoda,
        0x0b => D::DaCapoAlDoubleCoda,
        0x0c => D::DalSegnoAlCoda,
        0x0d => D::DalSegnoAlDoubleCoda,
        0x0e => D::DalSegnoSegnoAlCoda,
        0x0f => D::DalSegnoSegnoAlDoubleCoda,
        0x10 => D::DaCapoAlFine,
        0x11 => D::DalSegnoAlFine,
        0x12 => D::DalSegnoSegnoAlFine,
        _ => return None,
    })
}

/// Where each guitar plays in each bar, from the guitar-ins: each holds
/// from its position on. With none in the whole score, guitar 1 plays the
/// first staff, guitar 2 the second, and so on.
fn seats(score: &ptb::Score, bars: &[SourceBar<'_>]) -> Vec<Vec<Timeline>> {
    let count = score.guitars.len();
    let mut seats: Vec<Option<Seat>> = vec![None; count];
    if score.guitar_ins.is_empty() {
        for (g, seat) in seats.iter_mut().enumerate() {
            *seat = u8::try_from(g).ok().map(Seat::Staff);
        }
    }
    let mut ins: Vec<&ptb::GuitarIn> = score.guitar_ins.iter().collect();
    ins.sort_by_key(|g| (g.system, g.position));
    let mut next = 0;
    let mut out = Vec::with_capacity(bars.len());
    for bar in bars {
        let mut timelines: Vec<Timeline> = Vec::new();
        while let Some(gin) = ins.get(next) {
            let at = (usize::from(gin.system), u16::from(gin.position));
            if at >= (bar.system, bar.end) {
                break;
            }
            if at >= (bar.system, bar.start) && timelines.is_empty() {
                timelines = seats.iter().map(|&s| vec![(0, s)]).collect();
            }
            next += 1;
            let before = seats.clone();
            seat(&mut seats, gin);
            for (g, timeline) in timelines.iter_mut().enumerate() {
                if seats[g] != before[g] {
                    timeline.push((gin.position, seats[g]));
                }
            }
        }
        if timelines.is_empty() {
            timelines = seats.iter().map(|&s| vec![(0, s)]).collect();
        }
        out.push(timelines);
    }
    out
}

/// Applies a guitar-in, as Power Tab Editor 2 does: the guitars it names
/// for its staff (or for the rhythm slashes) replace those there.
fn seat(seats: &mut [Option<Seat>], gin: &ptb::GuitarIn) {
    let staff = gin.staff_guitars();
    let slash = gin.slash_guitars();
    for (g, seat) in seats.iter_mut().enumerate().take(8) {
        if staff != 0 && *seat == Some(Seat::Staff(gin.staff)) {
            *seat = None;
        }
        if slash != 0 && *seat == Some(Seat::Slashes) {
            *seat = None;
        }
        if staff & (1 << g) != 0 {
            *seat = Some(Seat::Staff(gin.staff));
        } else if slash & (1 << g) != 0 {
            *seat = Some(Seat::Slashes);
        }
    }
}

/// Adds source bar `bar` to a track: the music of `seat`, or rests.
#[allow(clippy::too_many_arguments)]
fn fill(
    b: &mut Building,
    bar: &SourceBar<'_>,
    timeline: Timeline,
    system: &System,
    slots: &[Vec<[VoiceSlots<'_>; 2]>],
    slash_slots: &[Vec<Slot>],
    out: &Score,
    log: &mut Log,
    name: &str,
) {
    let at = place(bar.first, name);
    let seat = played(&timeline).filter(|seat| match seat {
        Seat::Staff(k) => system.staves.get(usize::from(*k)).is_some(),
        Seat::Slashes => !system.rhythm_slashes.is_empty(),
    });
    // A beat this track doesn't play (another guitar does): a rest as long.
    let rest = |mut beat: Beat| -> Option<Beat> {
        if beat.grace.is_some() {
            return None;
        }
        beat.kind = BeatKind::Rest;
        beat.notes.clear();
        beat.chord = None;
        beat.text.clear();
        beat.effects = Default::default();
        beat.ottava = None;
        Some(beat)
    };
    let staff_index = match seat {
        Some(Seat::Staff(k)) => Some(usize::from(k)),
        _ => None,
    };
    let clef = staff_index
        .and_then(|k| system.staves.get(k))
        .map_or(Clef::Treble8vb, |s| {
            if s.bass_clef() {
                Clef::Bass8vb
            } else {
                Clef::Treble8vb
            }
        });
    let tuning: Vec<u8> = b.track.staves[0].tuning.iter().map(|p| p.0).collect();
    let strings = Strings {
        tuning: &tuning,
        capo: b.track.staves[0].capo,
    };
    // The voices this seat plays in the bar, with their positions.
    let mut voices: Vec<(Vec<Beat>, Vec<u8>)> = Vec::new();
    match seat {
        Some(Seat::Staff(k)) => {
            if let Some(staff) = slots.get(bar.system).and_then(|s| s.get(usize::from(k))) {
                for voice in staff {
                    let mut beats = Vec::new();
                    let mut indices = Vec::new();
                    for (slot, source) in voice.slots.iter().zip(&voice.sources) {
                        if !bar.holds(slot.index) {
                            continue;
                        }
                        let mut beat = slot.beat.clone();
                        if active(&timeline, slot.index) == seat {
                            beats::fit(&mut beat, Some(source), &strings, log, &at);
                        } else {
                            match rest(beat) {
                                Some(r) => beat = r,
                                None => continue,
                            }
                        }
                        beats.push(beat);
                        indices.push(slot.index);
                    }
                    voices.push((beats, indices));
                }
            }
        }
        Some(Seat::Slashes) => {
            if let Some(slashes) = slash_slots.get(bar.system) {
                let mut beats = Vec::new();
                let mut indices = Vec::new();
                for slot in in_bar(slashes, bar) {
                    let mut beat = slot.beat.clone();
                    if active(&timeline, slot.index) == seat {
                        beats::fit(&mut beat, None, &strings, log, &at);
                    } else {
                        match rest(beat) {
                            Some(r) => beat = r,
                            None => continue,
                        }
                    }
                    beats.push(beat);
                    indices.push(slot.index);
                }
                voices.push((beats, indices));
            }
        }
        None => {}
    }
    let plays = voices
        .iter()
        .any(|(beats, _)| beats.iter().any(|b| b.kind == BeatKind::Notes));
    b.plays |= plays;
    b.seats.push(timeline);
    for copy in 0..bar.copies {
        let master = &out.master_bars[bar.first + copy];
        let rests = || time::rests(master.time_signature);
        let mut staff_bar = Bar {
            clef,
            voices: Vec::new(),
            ..Bar::default()
        };
        let mut first_indices = Vec::new();
        if copy == 0 && voices.first().is_some_and(|(beats, _)| !beats.is_empty()) {
            for (vi, (beats, indices)) in voices.iter().enumerate() {
                if beats.is_empty() || (vi > 0 && beats.iter().all(|b| b.kind == BeatKind::Rest)) {
                    continue;
                }
                if vi == 0 {
                    first_indices.clone_from(indices);
                }
                staff_bar.voices.push(Voice {
                    beats: beats.clone(),
                });
            }
            // A multibar rest is its bars of rests.
            if bar.copies > 1 && !plays {
                staff_bar.voices = vec![Voice { beats: rests() }];
                first_indices.clear();
            }
        } else {
            staff_bar.voices = vec![Voice { beats: rests() }];
        }
        b.track.staves[0].bars.push(staff_bar);
        b.indices.push(first_indices);
    }
}

/// The open strings of a staff no guitar plays: the tuning of the last
/// guitar that played it, else a standard tuning of its string count.
fn standard_tuning(strings: u8) -> Vec<u8> {
    match strings {
        4 => vec![43, 38, 33, 28],
        5 => vec![43, 38, 33, 28, 23],
        7 => vec![64, 59, 55, 50, 45, 40, 35],
        8 => vec![64, 59, 55, 50, 45, 40, 35, 30],
        n => [64, 59, 55, 50, 45, 40]
            .into_iter()
            .take(usize::from(n.clamp(3, 6)))
            .collect(),
    }
}

/// Tracks for music no guitar plays: a staff's (or the rhythm slashes')
/// notes where no guitar is on it, muted, as Power Tab doesn't play them.
#[allow(clippy::too_many_arguments)]
fn orphans(
    score: &ptb::Score,
    bars: &[SourceBar<'_>],
    seats: &[Vec<Timeline>],
    slots: &[Vec<[VoiceSlots<'_>; 2]>],
    slash_slots: &[Vec<Slot>],
    out: &Score,
    tracks: &mut Vec<Building>,
    log: &mut Log,
    name: &str,
) {
    let staves = score
        .systems
        .iter()
        .map(|s| s.staves.len())
        .max()
        .unwrap_or(0);
    let mut wanted: Vec<Seat> = (0..staves)
        .filter_map(|k| u8::try_from(k).ok().map(Seat::Staff))
        .collect();
    wanted.push(Seat::Slashes);
    for seat in wanted {
        // In each bar: from every place a guitar comes or goes, whether
        // the seat is free.
        let timelines: Vec<Timeline> = seats
            .iter()
            .map(|guitars| {
                let mut from: Vec<u8> = guitars.iter().flatten().map(|(i, _)| *i).collect();
                from.push(0);
                from.sort_unstable();
                from.dedup();
                from.into_iter()
                    .map(|i| {
                        let taken = guitars.iter().any(|t| active(t, i) == Some(seat));
                        (i, (!taken).then_some(seat))
                    })
                    .collect()
            })
            .collect();
        let orphaned = |i: usize| -> bool {
            let bar = &bars[i];
            let notes = |s: &Slot| {
                s.beat.kind == BeatKind::Notes && active(&timelines[i], s.index) == Some(seat)
            };
            match seat {
                Seat::Staff(k) => slots
                    .get(bar.system)
                    .and_then(|s| s.get(usize::from(k)))
                    .is_some_and(|v| v.iter().any(|v| in_bar(&v.slots, bar).any(notes))),
                Seat::Slashes => slash_slots
                    .get(bar.system)
                    .is_some_and(|s| in_bar(s, bar).any(notes)),
            }
        };
        let Some(first) = (0..bars.len()).find(|&i| orphaned(i)) else {
            continue;
        };
        // The guitar last on it, for the tuning; else a standard one.
        let guitar = (0..=first)
            .rev()
            .find_map(|i| {
                seats[i]
                    .iter()
                    .position(|t| t.iter().any(|(_, s)| *s == Some(seat)))
            })
            .and_then(|g| score.guitars.get(g));
        let strings = match seat {
            Seat::Staff(k) => score
                .systems
                .get(bars[first].system)
                .and_then(|s| s.staves.get(usize::from(k)))
                .map_or(6, ptb::Staff::string_count),
            Seat::Slashes => 6,
        };
        let tuning = guitar.map_or_else(|| standard_tuning(strings), |g| g.tuning.notes.clone());
        let track_name = match seat {
            Seat::Staff(k) => format!("Staff {}", u16::from(k) + 1),
            Seat::Slashes => "Rhythm slashes".to_owned(),
        };
        log.note(
            "Music no guitar plays is read into muted tracks of its own, as Power Tab doesn't play it",
            place(bars[first].first, name),
        );
        let mut b = Building {
            track: Track {
                name: track_name,
                instrument: Instrument {
                    midi_program: guitar.map_or(25, |g| g.preset.min(127)),
                    percussion: false,
                },
                mix: Mix {
                    mute: true,
                    ..Mix::default()
                },
                staves: vec![Staff {
                    tuning: tuning.iter().map(|&n| Pitch(n.min(127))).collect(),
                    capo: guitar.map_or(0, |g| g.capo),
                    ..Staff::default()
                }],
                ..Track::default()
            },
            indices: Vec::new(),
            seats: Vec::new(),
            plays: true,
        };
        for (i, bar) in bars.iter().enumerate() {
            let system = &score.systems[bar.system];
            let timeline = if orphaned(i) {
                timelines[i].clone()
            } else {
                vec![(0, None)]
            };
            fill(
                &mut b,
                bar,
                timeline,
                system,
                slots,
                slash_slots,
                out,
                log,
                name,
            );
        }
        tracks.push(b);
    }
}

/// The beat of a bar's first voice at or before position `index`.
fn beat_at(indices: &[u8], index: u8) -> usize {
    indices.iter().rposition(|&i| i <= index).unwrap_or(0)
}

/// Chord names, each on the first track playing in its bar, with a chord
/// diagram of that name in the track (its frets from the score's diagram
/// of that chord, if it has one).
#[allow(clippy::too_many_arguments)]
fn chord_texts(
    score: &ptb::Score,
    bars: &[SourceBar<'_>],
    tracks: &mut [Building],
    log: &mut Log,
    name: &str,
) {
    for (si, system) in score.systems.iter().enumerate() {
        for text in &system.chord_texts {
            let Some(b) = locate(bars, si, text.position) else {
                continue;
            };
            let bar = &bars[b];
            let Some(t) = tracks
                .iter()
                .position(|t| active(&t.seats[b], text.position).is_some())
                .or_else(|| tracks.iter().position(|t| played(&t.seats[b]).is_some()))
            else {
                log.lost(
                    "Chord names over bars no guitar plays are left out",
                    place(bar.first, name),
                );
                continue;
            };
            let chord_name = chord::name(text.name);
            let track = &mut tracks[t];
            let id = match track.track.chords.iter().position(|c| c.name == chord_name) {
                Some(id) => id,
                None => {
                    let diagram = score
                        .chord_diagrams
                        .iter()
                        .find(|d| same_chord(d.name, text.name));
                    track.track.chords.push(ChordDiagram {
                        name: chord_name,
                        // Power Tab's top fret is the first fret shown; 0
                        // and 1 both mean the nut.
                        first_fret: diagram.map_or(0, |d| d.top_fret.max(1)),
                        frets: diagram.map_or_else(Vec::new, |d| {
                            d.frets.iter().map(|&f| (f < 0xfe).then_some(f)).collect()
                        }),
                    });
                    track.track.chords.len() - 1
                }
            };
            let indices = &track.indices[bar.first];
            let beat = beat_at(indices, text.position);
            if let Some(beat) = track.track.staves[0].bars[bar.first]
                .voices
                .first_mut()
                .and_then(|v| v.beats.get_mut(beat))
            {
                beat.chord = Some(id);
            }
        }
    }
}

/// Gives every note the loudness of the dynamic in force when it is
/// struck: a dynamic holds, on the staff, until the next. The first voice
/// carries them; the others follow it by time.
fn loudness(staff: &mut Staff) {
    let mut current = Dynamic::default();
    for bar in &mut staff.bars {
        let at_start = current;
        // The first voice's changes, by when they happen.
        let mut changes: Vec<(Ratio, Dynamic)> = Vec::new();
        for (vi, voice) in bar.voices.iter_mut().enumerate() {
            let mut at = Ratio::ZERO;
            for beat in &mut voice.beats {
                let heard = if vi == 0 {
                    if let Some(d) = beat.effects.dynamic {
                        current = d;
                        changes.push((at, d));
                    }
                    current
                } else {
                    changes
                        .iter()
                        .rev()
                        .find(|(t, _)| *t <= at)
                        .map_or(at_start, |(_, d)| *d)
                };
                for note in &mut beat.notes {
                    note.dynamic = heard;
                }
                if beat.grace.is_none() {
                    at = beat
                        .duration
                        .length()
                        .and_then(|l| at.checked_add(l))
                        .unwrap_or(at);
                }
            }
        }
    }
}

/// The dynamic of a volume (Power Tab's levels: ppp 13 … fff 104).
fn dynamic_of(volume: u8) -> Dynamic {
    match volume {
        104.. => Dynamic::FFF,
        91.. => Dynamic::FF,
        78.. => Dynamic::F,
        65.. => Dynamic::MF,
        52.. => Dynamic::MP,
        39.. => Dynamic::P,
        26.. => Dynamic::PP,
        _ => Dynamic::PPP,
    }
}

/// Dynamics, on the beats of every track playing their staff (or the
/// rhythm slashes) at the time.
fn dynamics(score: &ptb::Score, bars: &[SourceBar<'_>], tracks: &mut [Building]) {
    for d in &score.dynamics {
        let Some(b) = locate(bars, usize::from(d.system), d.position) else {
            continue;
        };
        let first = bars[b].first;
        for (seat, volume) in [
            (Seat::Staff(d.staff), d.staff_volume()),
            (Seat::Slashes, d.slash_volume()),
        ] {
            if volume == ptb::VOLUME_NOT_SET {
                continue;
            }
            for track in tracks.iter_mut() {
                if active(&track.seats[b], d.position) != Some(seat) {
                    continue;
                }
                let beat = beat_at(&track.indices[first], d.position);
                if let Some(beat) = track.track.staves[0].bars[first]
                    .voices
                    .first_mut()
                    .and_then(|v| v.beats.get_mut(beat))
                {
                    beat.effects.dynamic = Some(dynamic_of(volume));
                }
            }
        }
    }
}

/// Floating text, placed anywhere on Power Tab's page, as the text of the
/// beat under it on the first track playing there: its system is the first
/// whose bottom is below the text's top, its position the one nearest its
/// left edge (positions are evenly spaced after the clef, 22 units wide).
fn floating_texts(score: &ptb::Score, bars: &[SourceBar<'_>], tracks: &mut [Building]) {
    for text in &score.floating_texts {
        let Some(si) = score
            .systems
            .iter()
            .position(|s| s.rect.bottom > text.rect.top)
            .or_else(|| score.systems.len().checked_sub(1))
        else {
            continue;
        };
        let system = &score.systems[si];
        let spacing = i64::from(system.position_spacing.max(1));
        let x = i64::from(text.rect.left) - i64::from(system.rect.left) - 22;
        let index = u8::try_from((x / spacing).clamp(0, 255)).unwrap_or(u8::MAX);
        let Some(b) = locate(bars, si, index) else {
            continue;
        };
        let first = bars[b].first;
        let Some(t) = tracks
            .iter()
            .position(|t| played(&t.seats[b]).is_some())
            .or((!tracks.is_empty()).then_some(0))
        else {
            continue;
        };
        let beat = beat_at(&tracks[t].indices[first], index);
        if let Some(beat) = tracks[t].track.staves[0].bars[first]
            .voices
            .first_mut()
            .and_then(|v| v.beats.get_mut(beat))
        {
            if !beat.text.is_empty() {
                beat.text.push('\n');
            }
            beat.text.push_str(&text.text);
        }
    }
}
