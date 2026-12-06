// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Damaged files: every fixture cut short at every length and with bytes
//! changed thousands of times reads as a score or an error, never a panic
//! (FMT-1); what reads also writes, without a panic. The fuzz target (`fuzz/`) does the same for as long as it is
//! let run, on nightly Rust.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

const ROUNDS: usize = 400;

fn fixtures() -> Vec<(String, Vec<u8>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/powertab-editor");
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "ptb"))
        .map(|p| (p.display().to_string(), std::fs::read(&p).unwrap()))
        .collect();
    out.sort();
    out
}

/// Reads `data`; a score that reads must hold together, and write as a
/// file that reads.
fn survives(data: &[u8]) -> Result<(), String> {
    match catch_unwind(AssertUnwindSafe(|| {
        let score = oxiguitar_powertab_plugin::read_score(data).map(|(s, _)| s)?;
        score.check_structure()?;
        let written = oxiguitar_powertab_plugin::write_score(&score).0;
        oxiguitar_powertab_plugin::read_score(&written)
            .map(|_| ())
            .map_err(|e| format!("written, it doesn't read back: {e}"))
    })) {
        Err(_) => Err("panicked".to_owned()),
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) if e.contains("written") => Err(e),
        Ok(Err(_)) => Ok(()),
    }
}

#[test]
fn files_cut_short_are_errors() {
    for (name, data) in fixtures() {
        for len in 0..data.len() {
            let cut = &data[..len];
            assert!(survives(cut).is_ok(), "{name} cut to {len} bytes");
        }
    }
}

#[test]
fn files_with_bytes_changed_never_panic() {
    // A small xorshift: the same changes on every run.
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for (name, data) in fixtures() {
        for round in 0..ROUNDS {
            let mut changed = data.clone();
            for _ in 0..1 + next() % 4 {
                let at = (next() % changed.len() as u64) as usize;
                changed[at] = match next() % 3 {
                    0 => next() as u8,
                    1 => 0xff,
                    _ => changed[at] ^ (1 << (next() % 8)),
                };
            }
            assert!(
                survives(&changed).is_ok(),
                "{name}, round {round}: {:?}",
                survives(&changed)
            );
        }
    }
}
