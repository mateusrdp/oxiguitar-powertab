// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The test corpus (`tests/support/corpus.rs`: `OXIGUITAR_CORPUS`, or
//! `corpus/files/`; never committed): every Power Tab file in it,
//! recognised by its contents as the manifest's signature does (it starts
//! with "ptab"), reads into a score that holds together and crosses the
//! plugin interface unchanged, and written back it settles: the second
//! trip reads as the first. Any other file is left alone. `cargo test
//! --test corpus -- --nocapture`; with no corpus it checks nothing (unless
//! `OXIGUITAR_CORPUS_REQUIRED` is set).

#[path = "support/corpus.rs"]
mod corpus;

use std::path::Path;

use corpus::Outcome;
use oxiguitar_model::wire;

/// The manifest's signature: the file starts with "ptab".
fn is_power_tab(data: &[u8]) -> bool {
    data.starts_with(b"ptab")
}

fn reads(data: &[u8]) -> Result<Outcome, String> {
    if !is_power_tab(data) {
        return Ok(Outcome::NotTaken);
    }
    let (score, _) = oxiguitar_powertab_plugin::read_score(data)?;
    score.check_structure()?;
    if score.tracks.is_empty() {
        return Err("reads with no track".into());
    }
    let read = oxiguitar_powertab_plugin::read(data).map_err(|e| e.message)?;
    let crossed = wire::from_wire(read.score).map_err(|e| e.to_string())?;
    if crossed != score {
        return Err("the score changes crossing the plugin interface".into());
    }
    let trip = |s: &oxiguitar_model::Score| {
        oxiguitar_powertab_plugin::read_score(&oxiguitar_powertab_plugin::write_score(s).0)
            .map(|(s, _)| s)
    };
    let first = trip(&score).map_err(|e| format!("written, it doesn't read back: {e}"))?;
    let second = trip(&first)?;
    if second != first {
        return Err("written twice, it doesn't settle".into());
    }
    Ok(Outcome::Passed)
}

#[test]
fn every_corpus_power_tab_file_reads() {
    let fallback = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus/files");
    corpus::check("power tab read", &fallback, |_, data| reads(data));
}

/// The picking itself: what the signature takes and what it leaves.
#[test]
fn power_tab_files_are_recognised_by_their_contents() {
    let ours = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/powertab-editor/guitars.ptb"),
    )
    .expect("the fixture");
    assert!(is_power_tab(&ours));
    assert!(matches!(reads(&ours), Ok(Outcome::Passed)));
    assert!(!is_power_tab(b"FICHIER GUITAR PRO v3.00"));
    assert!(!is_power_tab(b""));
}
