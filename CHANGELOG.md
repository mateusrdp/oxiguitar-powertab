# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project
follows [Semantic Versioning](https://semver.org/). A release's number is
the plugin's own; the plugin interface it uses is in `manifest.json` and in
the release notes.

## [Unreleased]

### Added

- **The Power Tab plugin** (mateusrdp/oxiguitar#384): `powertab.oxp` reads the files of Power Tab Editor 1.0 to 1.7 (`.ptb`), the ones Ultimate Guitar and other sites still host. Each guitar becomes a track following its guitar-ins; the guitar and bass scores are joined, written out as they play when they repeat differently; music no guitar plays is kept in muted tracks. It reads the song's details, tunings, capos, sounds, signatures, tempos, repeats and endings, rehearsal signs, directions, chord names and diagrams, rhythm slashes, dynamics, both voices and the note effects, and names what it leaves out in the import log. Ported from Power Tab Editor 2's reader (GPL-3.0-or-later) and tested against its test files. Plugin interface 3.2 (OxiGuitar 0.28 or later).
