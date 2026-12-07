# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project
follows [Semantic Versioning](https://semver.org/). A release's number is
the plugin's own; the plugin interface it uses is in `manifest.json` and in
the release notes.

## [Unreleased]

### Security

- **serde_json 1.0.157** (RUSTSEC-2026-0649, RUSTSEC-2026-0650): a JSON value from untrusted input could overflow the stack, and a `RawValue` read from a map skipped validation.

## [0.1.0] - 2026-12-07

### Added

- **The Power Tab plugin** (mateusrdp/oxiguitar#384): `powertab.oxp` reads the files of Power Tab Editor 1.0 to 1.7 (`.ptb`), the ones Ultimate Guitar and other sites still host. Each guitar becomes a track following its guitar-ins; the guitar and bass scores are joined, written out as they play when they repeat differently; music no guitar plays is kept in muted tracks. It reads the song's details, tunings, capos, sounds, signatures, tempos, repeats and endings, rehearsal signs, directions, chord names and diagrams, rhythm slashes, dynamics, both voices and the note effects, and names what it leaves out in the import log. Ported from Power Tab Editor 2's reader (GPL-3.0-or-later) and tested against its test files. Plugin interface 3.2 (OxiGuitar 0.28 or later); the manifest names the plugin's manual, which OxiGuitar 0.29's assistant reads.
- **Saving as Power Tab**: `powertab.oxp` also writes `.ptb` files in Power Tab Editor 1.7's form. Each track is a guitar on its own staff (basses in the bass score, six tracks at most), bars are laid out four to a line (or as Design Mode lays them), and beats played together share a position. Chord names, dynamics, texts, tempo changes and triplet feel are kept; what Power Tab can't hold (drums, a seventh track, slurs, fingerings and others) is named before saving. Power Tab Editor 2's test files and a score using everything Power Tab holds read back exactly; every Guitar Pro file of the test corpus saves, opens in Power Tab Editor 2's own reader, and settles after one trip.
