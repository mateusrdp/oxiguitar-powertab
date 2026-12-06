// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The Power Tab format plugin (`powertab.oxp`, id `oxiguitar.powertab`):
//! reads the files of Power Tab Editor 1.0 to 1.7 (`.ptb`), mateusrdp/
//! oxiguitar#384.
//!
//! No Rust library reads them, so the reader is ported from Power Tab
//! Editor 2's (GPL-3.0-or-later): `ptb` reads the file as it is stored,
//! `convert` turns each of its two scores (guitar and bass) into
//! OxiGuitar's, and `merge` joins them. Writing is not offered: Power Tab
//! Editor is no longer developed, and every program that opens these files
//! also opens what OxiGuitar writes. The host recognises the files from
//! the signature in `manifest.json` (they start with "ptab"), without
//! loading the plugin. Design and decisions: `docs/design.md`.

mod beats;
mod chord;
mod convert;
mod log;
mod merge;
mod ptb;
mod stream;
mod time;

use oxiguitar_model::{Score, ScoreInfo, wire};
use oxiguitar_plugin::{Error, ErrorKind, FormatReader, Host, Plugin, Read};

/// The id of Power Tab files in `manifest.json`.
pub const PTB: &str = "ptb";

/// Reads a Power Tab file into OxiGuitar's score and its import log.
pub fn read(data: &[u8]) -> Result<Read, Error> {
    let (score, log) = read_score(data).map_err(invalid)?;
    Ok(Read {
        score: wire::to_wire(&score),
        log,
    })
}

/// Reads a Power Tab file into OxiGuitar's own score, with its import log:
/// what [`read`] sends, before it crosses the plugin interface.
pub fn read_score(data: &[u8]) -> Result<(Score, Vec<oxiguitar_plugin::LogEntry>), String> {
    let document = ptb::read(data)?;
    let [guitar, bass] = &document.scores;
    // Guitars no staff has are left out; a file with no music keeps them
    // all, so it opens with its instruments.
    let mut log = log::Log::default();
    let mut parts = [false, true].into_iter().map(|idle| {
        log = log::Log::default();
        let guitar = convert::part(guitar, "guitar", idle, &mut log);
        let bass = convert::part(bass, "bass", idle, &mut log);
        (guitar, bass)
    });
    let (mut g, mut b) = parts.next().ok_or("no score")?;
    if g.score.tracks.is_empty() && b.score.tracks.is_empty() {
        (g, b) = parts.next().ok_or("no score")?;
    }
    let mut score = merge::join(g, b, &mut log);
    score.info = info(&document.header);
    score.check_structure()?;
    Ok((score, log.into_entries()))
}

/// The header's texts in OxiGuitar's: the arranger and the lyrics, which
/// have no place of their own, among the notices.
fn info(h: &ptb::Header) -> ScoreInfo {
    let join = |a: &str, b: &str| match (a.trim().is_empty(), b.trim().is_empty()) {
        (false, false) if a.trim() != b.trim() => format!("{}; {}", a.trim(), b.trim()),
        (false, _) => a.trim().to_owned(),
        _ => b.trim().to_owned(),
    };
    let mut notices = Vec::new();
    if !h.arranger.trim().is_empty() {
        notices.push(format!("Arranged by {}", h.arranger.trim()));
    }
    if !h.lyrics.trim().is_empty() {
        notices.push("Lyrics:".to_owned());
        notices.extend(h.lyrics.lines().map(|l| l.trim_end().to_owned()));
    }
    ScoreInfo {
        title: h.title.clone(),
        subtitle: h.subtitle.clone(),
        artist: h.artist.clone(),
        album: h.release.clone(),
        words: h.lyricist.clone(),
        music: h.composer.clone(),
        copyright: h.copyright.clone(),
        transcriber: join(&h.guitar_transcriber, &h.bass_transcriber),
        instructions: join(&h.guitar_notes, &h.bass_notes),
        notices,
    }
}

/// A file that can't be read, as the interface carries it.
fn invalid(message: String) -> Error {
    Error {
        kind: ErrorKind::Invalid,
        message,
        offset: None,
        context: String::new(),
    }
}

/// The plugin.
#[derive(Debug)]
pub struct PowerTab;

impl Plugin for PowerTab {
    fn start(_host: Host) -> Result<PowerTab, Error> {
        Ok(PowerTab)
    }

    fn reader(&self, format: &str) -> Option<&dyn FormatReader> {
        (format == PTB).then_some(self as &dyn FormatReader)
    }
}

impl FormatReader for PowerTab {
    fn read(&self, data: &[u8]) -> Result<Read, Error> {
        read(data)
    }
}

oxiguitar_plugin::export_plugin!(PowerTab);
