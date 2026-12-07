// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Writing: what is written reads back. Power Tab Editor 2's test files
//! come back as they were read (or, where Power Tab's layout can't say it
//! twice, settle after one trip), and a score using everything Power Tab
//! holds comes back exactly.

use std::path::Path;

use oxiguitar_model::{
    Accent, Bar, Beat, BeatKind, Bend, BendPoint, ChordDiagram, Clef, Color, Direction, Duration,
    Dynamic, Fade, GraceKind, Harmonic, Instrument, KeyMode, KeySignature, Marker, MasterBar, Mix,
    Note, NoteValue, Ottava, Pitch, Ratio, Score, ScoreInfo, Slide, Staff, StrokeDirection,
    TimeSignature, Track, Trill, TripletFeel, Tuplet, Vibrato, Voice,
};
use oxiguitar_powertab_plugin::{read_score, write_score};

fn read(data: &[u8]) -> Score {
    read_score(data).expect("it reads").0
}

/// Written, read back, written and read again.
fn trips(score: &Score) -> (Score, Score) {
    let first = read(&write_score(score).0);
    let second = read(&write_score(&first).0);
    (first, second)
}

#[test]
fn power_tab_editors_files_round_trip() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/powertab-editor");
    // Two chord names on one beat keep one; a muted track's 0.8 volume is
    // 102 of 127 in Power Tab: these settle after one trip.
    let settle = [
        "chord_diagrams.ptb",
        "chordtext.ptb",
        "guitar_ins.ptb",
        "staves.ptb",
    ];
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "ptb") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let original = read(&std::fs::read(&path).unwrap());
        let (first, second) = trips(&original);
        if settle.contains(&name.as_str()) {
            assert_eq!(first, second, "{name} doesn't settle");
        } else {
            assert_eq!(original, first, "{name} doesn't round-trip");
        }
        count += 1;
    }
    assert_eq!(count, 17);
}

fn ratio(n: i64, d: i64) -> Ratio {
    Ratio::new(n, d).unwrap()
}

fn beat(value: NoteValue, notes: Vec<Note>) -> Beat {
    Beat {
        kind: if notes.is_empty() {
            BeatKind::Rest
        } else {
            BeatKind::Notes
        },
        duration: Duration::new(value),
        notes,
        ..Beat::default()
    }
}

/// A score as the reader makes one, using everything Power Tab holds.
fn everything() -> Score {
    let mut score = Score::new();
    score.info = ScoreInfo {
        title: "Song".into(),
        artist: "Band".into(),
        album: "Record".into(),
        words: "Lyricist".into(),
        music: "Composer".into(),
        copyright: "2026".into(),
        transcriber: "Someone".into(),
        instructions: "Play it loud.".into(),
        notices: vec![
            "Arranged by Arranger".into(),
            "Lyrics:".into(),
            "First line".into(),
            "Second line".into(),
        ],
        ..ScoreInfo::default()
    };
    score.initial_tempo = 100.0;
    score.tempo_label = "Moderate".into();
    let key = KeySignature {
        fifths: -2,
        mode: KeyMode::Minor,
    };
    score.master_bars = vec![
        MasterBar {
            key_signature: key,
            repeat_start: true,
            marker: Some(Marker {
                letter: "A".into(),
                text: "Intro".into(),
                color: Color { r: 255, g: 0, b: 0 },
            }),
            directions: vec![Direction::Segno],
            triplet_feel: TripletFeel::Triplet8th,
            ..MasterBar::default()
        },
        MasterBar {
            key_signature: key,
            repeat_end: Some(3),
            alternate_endings: 0b11,
            triplet_feel: TripletFeel::Triplet8th,
            ..MasterBar::default()
        },
        MasterBar {
            key_signature: key,
            time_signature: TimeSignature {
                numerator: 3,
                denominator: 4,
            },
            double_bar: true,
            directions: vec![Direction::DalSegnoAlFine],
            alternate_endings: 0b100,
            ..MasterBar::default()
        },
    ];
    score.master_bars[1]
        .tempo_changes
        .push(oxiguitar_model::TempoChange {
            position: ratio(1, 2),
            bpm: 120.0,
            label: "Faster".into(),
            linear: false,
        });

    let n = |string, fret| Note::fretted(string, fret);
    // Bar 1: a bent quarter with vibrato, a triplet of eighths with a
    // hammer-on and a slide, a grace note before a dotted quarter.
    let mut bent = n(3, 7);
    bent.effects.bend = Some(Bend {
        points: vec![
            BendPoint {
                offset: Ratio::ZERO,
                cents: 0,
            },
            BendPoint {
                offset: ratio(1, 10),
                cents: 100,
            },
            BendPoint {
                offset: Ratio::ONE,
                cents: 100,
            },
        ],
    });
    bent.effects.vibrato = Some(Vibrato::Slight);
    let mut b1 = beat(NoteValue::Quarter, vec![bent]);
    b1.effects.dynamic = Some(Dynamic::MF);
    b1.effects.pick_stroke = Some(StrokeDirection::Down);
    b1.text = "Let go".into();
    b1.chord = Some(0);
    let triplet = |notes: Vec<Note>| {
        let mut b = beat(NoteValue::Eighth, notes);
        b.duration.tuplets = vec![Tuplet::TRIPLET];
        b
    };
    let mut hammer = n(2, 5);
    hammer.effects.hammer_pull = true;
    let mut slide = n(2, 7);
    slide.effects.slides = vec![Slide::Shift];
    let mut palm = n(6, 0);
    palm.effects.palm_mute = true;
    let mut grace = beat(NoteValue::Sixteenth, vec![n(1, 3)]);
    grace.grace = Some(GraceKind::BeforeBeat);
    let mut dotted = beat(NoteValue::Quarter, vec![n(1, 5), n(2, 5)]);
    dotted.duration.dots = 1;
    dotted.effects.arpeggio = Some(StrokeDirection::Up);
    let last = beat(NoteValue::Eighth, Vec::new());
    let bar1 = vec![
        b1,
        triplet(vec![hammer]),
        triplet(vec![slide]),
        triplet(vec![palm]),
        grace,
        dotted,
        last,
    ];
    // Bar 2: tied notes, harmonics, a trill, staccato and accents, a
    // fade in, an ottava; a second voice.
    let mut tied = n(4, 2);
    tied.tie = true;
    let mut natural = n(1, 12);
    natural.effects.harmonic = Some(Harmonic::Natural);
    let mut tapped = n(2, 3);
    tapped.effects.harmonic = Some(Harmonic::Tapped { fret: 15 });
    let mut artificial = n(3, 2);
    artificial.effects.harmonic = Some(Harmonic::Artificial { semitones: 19 });
    let mut trill = n(1, 5);
    trill.effects.trill = Some(Trill {
        fret: 7,
        speed: NoteValue::Sixteenth,
    });
    let mut accent = n(5, 3);
    accent.effects.accent = Some(Accent::Heavy);
    accent.effects.staccato = true;
    accent.effects.dead = true;
    let mut b2 = beat(NoteValue::Quarter, vec![n(4, 2)]);
    b2.effects.fade = Some(Fade::In);
    let mut b3 = beat(NoteValue::Quarter, vec![tied]);
    b3.ottava = Some(Ottava::Alta8);
    let bar2 = vec![
        b2,
        b3,
        beat(NoteValue::Eighth, vec![natural, tapped]),
        beat(NoteValue::Eighth, vec![artificial]),
        beat(NoteValue::Eighth, vec![trill]),
        beat(NoteValue::Eighth, vec![accent]),
    ];
    let second_voice = vec![
        beat(NoteValue::Half, vec![n(6, 3)]),
        beat(NoteValue::Half, Vec::new()),
    ];
    // Bar 3 (3/4): a ghost note and a let-ring chord.
    let mut ghost = n(3, 4);
    ghost.effects.ghost = true;
    let mut ring1 = n(1, 0);
    ring1.effects.let_ring = true;
    let mut ring2 = n(2, 1);
    ring2.effects.let_ring = true;
    let bar3 = vec![
        beat(NoteValue::Quarter, vec![ghost]),
        beat(NoteValue::Half, vec![ring1, ring2]),
    ];
    let staff = |tuning: Vec<u8>, capo, clef, bars: Vec<Vec<Voice>>| Staff {
        tuning: tuning.into_iter().map(Pitch).collect(),
        capo,
        bars: bars
            .into_iter()
            .map(|voices| Bar {
                clef,
                voices,
                ..Bar::default()
            })
            .collect(),
        ..Staff::default()
    };
    let guitar = Track {
        name: "Lead".into(),
        instrument: Instrument {
            midi_program: 29,
            percussion: false,
        },
        mix: Mix {
            volume: 104.0 / 127.0,
            pan: -0.5,
            ..Mix::default()
        },
        chords: vec![ChordDiagram {
            name: "Am".into(),
            first_fret: 1,
            frets: vec![Some(0), Some(1), Some(2), Some(2), Some(0), None],
        }],
        staves: vec![staff(
            vec![64, 59, 55, 50, 45, 40],
            2,
            Clef::Treble8vb,
            vec![
                vec![Voice { beats: bar1 }],
                vec![
                    Voice { beats: bar2 },
                    Voice {
                        beats: second_voice,
                    },
                ],
                vec![Voice { beats: bar3 }],
            ],
        )],
        ..Track::default()
    };
    let bass_bar = |value, count| Voice {
        beats: (0..count)
            .map(|i| beat(value, vec![Note::fretted(4 - (i % 4) as u8, 3)]))
            .collect(),
    };
    let bass = Track {
        name: "Bass".into(),
        instrument: Instrument {
            midi_program: 33,
            percussion: false,
        },
        mix: Mix {
            volume: 1.0,
            pan: 0.0,
            ..Mix::default()
        },
        staves: vec![staff(
            vec![43, 38, 33, 28],
            0,
            Clef::Bass8vb,
            vec![
                vec![bass_bar(NoteValue::Quarter, 4)],
                vec![bass_bar(NoteValue::Half, 2)],
                vec![bass_bar(NoteValue::Quarter, 3)],
            ],
        )],
        ..Track::default()
    };
    score.tracks = vec![guitar, bass];
    // Loudness as the reader gives it: each note the dynamic in force.
    for track in &mut score.tracks {
        let mut current = Dynamic::default();
        for bar in &mut track.staves[0].bars {
            for (vi, voice) in bar.voices.iter_mut().enumerate() {
                for b in &mut voice.beats {
                    if vi == 0
                        && let Some(d) = b.effects.dynamic
                    {
                        current = d;
                    }
                    for note in &mut b.notes {
                        note.dynamic = current;
                    }
                }
            }
        }
    }
    score
}

#[test]
fn a_score_with_everything_power_tab_holds_round_trips() {
    let score = everything();
    assert!(score.check_structure().is_ok());
    let (data, losses) = write_score(&score);
    assert!(losses.is_empty(), "{losses:#?}");
    let back = read(&data);
    assert_eq!(back.info, score.info);
    assert_eq!(back.master_bars, score.master_bars);
    for (t, (a, b)) in back.tracks.iter().zip(&score.tracks).enumerate() {
        for (i, (x, y)) in a.staves[0].bars.iter().zip(&b.staves[0].bars).enumerate() {
            assert_eq!(x, y, "track {} bar {}", t + 1, i + 1);
        }
    }
    assert_eq!(back, score);
}

#[test]
fn what_power_tab_lacks_is_named() {
    let mut score = everything();
    // A drum track, a seventh track, a slur, a fingering, a swell.
    for _ in 0..6 {
        score.tracks.push(score.tracks[0].clone());
    }
    score.tracks[6].instrument.percussion = true;
    let beat = &mut score.tracks[0].staves[0].bars[0].voices[0].beats[0];
    beat.slur = true;
    beat.notes[0].effects.left_finger = Some(1);
    beat.effects.fade = Some(Fade::Swell);
    let (_, losses) = write_score(&score);
    let messages: Vec<&str> = losses.iter().map(|l| l.message.as_str()).collect();
    for what in ["Drum tracks", "six tracks", "Slurs", "Fingerings", "swells"] {
        assert!(
            messages.iter().any(|m| m.contains(what)),
            "{what} not named: {messages:#?}"
        );
    }
    // Each kind once, counted.
    assert_eq!(messages.len(), {
        let mut m = messages.clone();
        m.sort();
        m.dedup();
        m.len()
    });
}

#[test]
fn a_bar_closing_a_repeat_and_one_opening_the_next_are_two_lines() {
    let mut score = everything();
    score.master_bars[2].repeat_start = true;
    score.master_bars[2].repeat_end = Some(2);
    let back = read(&write_score(&score).0);
    assert!(back.master_bars[1].repeat_end.is_some());
    assert!(back.master_bars[2].repeat_start);
}

#[test]
fn notes_with_only_a_pitch_are_put_on_strings() {
    let mut score = everything();
    let track = &mut score.tracks[0];
    track.staves[0].tuning.clear();
    track.staves[0].capo = 0;
    for bar in &mut track.staves[0].bars {
        for voice in &mut bar.voices {
            for b in &mut voice.beats {
                for note in &mut b.notes {
                    note.place = oxiguitar_model::NotePlace::Pitched(Pitch(64));
                }
            }
        }
    }
    let back = read(&write_score(&score).0);
    let first = &back.tracks[0].staves[0].bars[0].voices[0].beats[0].notes[0];
    // E 4 on a guitar's open first string.
    assert_eq!(first.string(), Some(1));
}
