// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Power Tab Editor 2's own test files (`fixtures/powertab-editor/`,
//! GPL-3.0-or-later, with their notice), read as its tests
//! (`test/formats/powertab_old/test_powertabold.cpp`) say they read, in
//! OxiGuitar's terms.

use std::path::Path;

use oxiguitar_model::{
    Accent, BeatKind, BeatTechnique, Clef, Direction, Dynamic, Fade, Harmonic, KeyMode, Note,
    NotePlace, NoteValue, Ottava, Score, StrokeDirection, TripletFeel, Vibrato,
};

fn read(name: &str) -> Score {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/powertab-editor")
        .join(name);
    let data = std::fs::read(&path).expect("the fixture is there");
    let (score, _log) = oxiguitar_powertab_plugin::read_score(&data).expect("it reads");
    assert!(score.check_structure().is_ok());
    score
}

fn fretted(note: &Note) -> (u8, u8) {
    match note.place {
        NotePlace::Fretted { string, fret } => (string, fret),
        NotePlace::Pitched(_) => panic!("a fretted note"),
    }
}

#[test]
fn every_file_reads() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/powertab-editor");
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "ptb") {
            let data = std::fs::read(&path).unwrap();
            let (score, _) = oxiguitar_powertab_plugin::read_score(&data)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(!score.tracks.is_empty(), "{}", path.display());
            // And it crosses the plugin interface.
            oxiguitar_powertab_plugin::read(&data).unwrap();
            count += 1;
        }
    }
    assert_eq!(count, 17);
}

#[test]
fn the_song_header() {
    let info = read("song_header.ptb").info;
    assert_eq!(info.title, "Some Title");
    assert_eq!(info.artist, "Some Artist");
    assert_eq!(info.music, "Some Author");
    assert_eq!(info.words, "Some Lyricist");
    assert_eq!(info.transcriber, "Some Transcriber");
    assert_eq!(info.copyright, "2001");
    assert_eq!(info.instructions, "Some notes.");
    // A video release: its title is the album.
    assert_eq!(info.album, "Some Live Video");
    assert!(
        info.notices
            .contains(&"Arranged by Some Arranger".to_owned())
    );
    assert!(info.notices.contains(&"Some lyrics".to_owned()));
}

#[test]
fn guitars_are_tracks() {
    let score = read("guitars.ptb");
    // Two guitars of the guitar score and one of the bass score; no music
    // in the file, so all three are kept.
    assert_eq!(score.tracks.len(), 3);
    assert_eq!(score.tracks[0].name, "First Player");
    assert_eq!(score.tracks[1].name, "Second Player");
    assert_eq!(score.tracks[1].staves[0].string_count(), 7);
    assert_eq!(score.tracks[2].staves[0].string_count(), 4);
    // Electric guitar (clean).
    assert_eq!(score.tracks[0].instrument.midi_program, 27);
}

#[test]
fn barlines_signatures_and_rehearsal_signs() {
    let score = read("barlines.ptb");
    let bars = &score.master_bars;
    assert_eq!(bars.len(), 2);
    assert!(bars[0].double_bar, "the barline between them is double");
    let marker = bars[1].marker.as_ref().expect("a rehearsal sign");
    assert_eq!(
        (marker.letter.as_str(), marker.text.as_str()),
        ("A", "Intro")
    );
    assert_eq!(bars[1].key_signature.fifths, 2);
    assert_eq!(bars[1].key_signature.mode, KeyMode::Minor);
    let time = bars[1].time_signature;
    assert_eq!((time.numerator, time.denominator), (5, 8));
}

#[test]
fn tempo_markers() {
    let score = read("tempo_markers.ptb");
    // 99 half notes a minute is 198 quarter notes.
    assert_eq!(score.initial_tempo, 198.0);
    assert_eq!(score.tempo_label, "Fast Rock");
    assert_eq!(score.master_bars[0].triplet_feel, TripletFeel::Triplet16th);
}

#[test]
fn alternate_endings() {
    let score = read("alternate_endings.ptb");
    let endings: Vec<u16> = score
        .master_bars
        .iter()
        .map(|m| m.alternate_endings)
        .collect();
    // Endings 2 and 3.
    assert!(endings.contains(&0b110));
}

#[test]
fn directions() {
    let score = read("directions.ptb");
    let d = &score.master_bars[0].directions;
    assert!(d.contains(&Direction::Coda) && d.contains(&Direction::Segno));
}

#[test]
fn staves_clefs_and_dynamics() {
    let score = read("staves.ptb");
    // The guitar plays the first staff; the second, a seven-string bass
    // clef staff no guitar plays, is a muted track of its own.
    assert_eq!(score.tracks.len(), 3);
    let second = &score.tracks[1];
    assert!(second.mix.mute);
    assert_eq!(second.staves[0].string_count(), 7);
    assert_eq!(second.staves[0].bars[0].clef, Clef::Bass8vb);
    assert_eq!(score.tracks[0].staves[0].bars[0].clef, Clef::Treble8vb);
    let dynamics: Vec<Dynamic> = second.staves[0].bars[0].voices[0]
        .beats
        .iter()
        .filter_map(|b| b.effects.dynamic)
        .collect();
    assert_eq!(dynamics, [Dynamic::MP]);
}

#[test]
fn positions() {
    let score = read("positions.ptb");
    let beats = &score.tracks[0].staves[0].bars[0].voices[0].beats;
    let first = &beats[0];
    assert_eq!(first.duration.value, NoteValue::Half);
    assert_eq!(first.duration.dots, 2);
    assert_eq!(first.effects.arpeggio, Some(StrokeDirection::Up));
    assert_eq!(first.effects.pick_stroke, Some(StrokeDirection::Up));
    let note = &first.notes[0];
    assert_eq!(note.effects.vibrato, Some(Vibrato::Slight));
    assert!(note.effects.let_ring);
    assert!(!note.effects.palm_mute);
    assert_eq!(beats[1].kind, BeatKind::Rest);
    assert_eq!(beats[1].duration.value, NoteValue::Eighth);
    // A multibar rest of three bars: three bars of rests.
    assert_eq!(score.master_bars.len(), 4);
    for bar in &score.tracks[0].staves[0].bars[1..] {
        assert!(bar.voices[0].beats.iter().all(|b| b.kind == BeatKind::Rest));
    }
}

#[test]
fn notes() {
    let score = read("notes.ptb");
    let beats = &score.tracks[0].staves[0].bars[0].voices[0].beats;
    let first = &beats[0].notes[0];
    // Power Tab's string 3 counted from 0 is OxiGuitar's string 4.
    assert_eq!(fretted(first), (4, 3));
    assert_eq!(first.effects.harmonic, Some(Harmonic::Tapped { fret: 15 }));
    assert!(first.effects.ghost);
    assert!(first.effects.hammer_pull);
    let second = &beats[1].notes[0];
    assert_eq!(second.effects.trill.map(|t| t.fret), Some(1));
    assert_eq!(second.effects.harmonic, Some(Harmonic::Natural));
    assert_eq!(beats[1].ottava, Some(Ottava::Bassa15));
}

#[test]
fn guitar_ins_put_guitars_on_staves() {
    let score = read("guitar_ins.ptb");
    let names: Vec<&str> = score.tracks.iter().map(|t| t.name.as_str()).collect();
    // Guitar 1 plays the first staff from the start; no guitar is on the
    // second staff until the second bar, so the notes of its first go to a
    // muted track. Guitars 2 and 3 never play a note.
    assert_eq!(names, ["Guitar 1", "Staff 2"]);
    assert!(score.tracks[1].mix.mute);
    assert!(!score.tracks[0].mix.mute);
}

#[test]
fn chord_names() {
    let score = read("chordtext.ptb");
    let names: Vec<&str> = score.tracks[0]
        .chords
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names[0].starts_with("(F#maj7add9"), "{names:?}");
    assert!(names[0].ends_with("#11/Bb)"), "{names:?}");
    assert_eq!(names[1], "C/F");
}

#[test]
fn chord_diagrams() {
    let score = read("chord_diagrams.ptb");
    let chords = &score.tracks[0].chords;
    let a = chords.iter().find(|c| c.name == "A").expect("A");
    // Highest string first: 5 5 6 7 7 5 is an A barre chord at the fifth
    // fret (Power Tab Editor 2 writes it lowest first).
    assert_eq!(
        a.frets,
        [Some(5), Some(5), Some(6), Some(7), Some(7), Some(5)]
    );
    assert_eq!(a.first_fret, 5);
    let sus = chords.iter().find(|c| c.name == "Asus2").expect("Asus2");
    assert_eq!(
        sus.frets,
        [Some(0), Some(0), Some(2), Some(2), Some(0), None]
    );
}

#[test]
fn bends() {
    let score = read("bends.ptb");
    let beats = &score.tracks[0].staves[0].bars[0].voices[0].beats;
    // A bend and hold of three quarter steps: up 150 cents, held.
    let bend = beats[0].notes[0].effects.bend.as_ref().expect("a bend");
    assert_eq!(bend.points.first().map(|p| p.cents), Some(0));
    assert_eq!(bend.points.last().map(|p| p.cents), Some(150));
    // An immediate release.
    assert!(beats[1].notes[0].effects.bend.is_some());
}

#[test]
fn floating_text() {
    let score = read("floating_text.ptb");
    let texts: Vec<(usize, String)> = score.tracks[0].staves[0]
        .bars
        .iter()
        .enumerate()
        .flat_map(|(i, bar)| {
            bar.voices[0]
                .beats
                .iter()
                .filter(|b| !b.text.is_empty())
                .map(move |b| (i, b.text.clone()))
        })
        .collect();
    // All on the second system's bar; foo and baz share a place.
    assert!(texts.iter().all(|(bar, _)| *bar == 1), "{texts:?}");
    let all: Vec<&str> = texts.iter().flat_map(|(_, t)| t.lines()).collect();
    for word in ["foo", "bar", "baz"] {
        assert!(all.contains(&word), "{texts:?}");
    }
}

#[test]
fn multibar_rests_of_both_scores() {
    let score = read("merge_multibar_rests.ptb");
    assert_eq!(score.master_bars.len(), 11);
    let bars = &score.tracks[0].staves[0].bars;
    let first_note = |bar: usize| {
        bars[bar].voices[0]
            .beats
            .iter()
            .find(|b| b.kind == BeatKind::Notes)
            .map(|b| fretted(&b.notes[0]))
    };
    assert_eq!(first_note(0), Some((1, 3)));
    assert_eq!(first_note(1), Some((1, 2)));
    assert_eq!(first_note(8), Some((1, 1)));
    for bar in 2..8 {
        assert_eq!(first_note(bar), None);
    }
}

#[test]
fn volume_swells() {
    let score = read("volume_swells.ptb");
    let beats = &score.tracks[0].staves[0].bars[0].voices[0].beats;
    // From ppp to fff.
    assert_eq!(beats[2].effects.fade, Some(Fade::In));
}

#[test]
fn tremolo_bars() {
    let score = read("tremolo_bars.ptb");
    let beats = &score.tracks[0].staves[0].bars[0].voices[0].beats;
    // A dive and release of six quarter steps: down 300 cents.
    let whammy = beats[1].effects.whammy.as_ref().expect("a dive");
    assert_eq!(whammy.points.last().map(|p| p.cents), Some(-300));
}

#[test]
fn beat_marks() {
    // The marks every fixture reads into: nothing panics on them, and the
    // accents, taps and palm mutes are where Power Tab puts them (all
    // notes of their position).
    for name in ["positions.ptb", "notes.ptb", "volume_swells.ptb"] {
        let score = read(name);
        for track in &score.tracks {
            for bar in &track.staves[0].bars {
                for beat in bar.voices.iter().flat_map(|v| &v.beats) {
                    let accents: Vec<Option<Accent>> =
                        beat.notes.iter().map(|n| n.effects.accent).collect();
                    assert!(accents.windows(2).all(|w| w[0] == w[1]));
                    assert_ne!(beat.effects.technique, Some(BeatTechnique::Pop));
                }
            }
        }
    }
}
