# oxiguitar-powertab

The Power Tab plugin for [OxiGuitar](https://github.com/mateusrdp/oxiguitar), a free, open-source guitar tablature and score viewer, editor and player for Windows, macOS and Linux. With it OxiGuitar opens the files of Power Tab Editor, the free Windows tab editor whose `.ptb` files Ultimate Guitar and other sites still host by the thousand.

In plain words: Power Tab Editor 1.7 (Brad Larsen, 2000) was for years one of the most popular ways to write and share guitar tabs. It isn't developed any more, but its files are everywhere. This plugin reads them, so you can view, play and edit those tabs in OxiGuitar, and it writes them too, so a song made or changed in OxiGuitar opens in Power Tab Editor, Power Tab Editor 2 and TuxGuitar. The [manual](https://mateusrdp.github.io/oxiguitar-powertab/) says what comes across.

| Plugin file | Id | Reads | Writes |
| --- | --- | --- | --- |
| `powertab.oxp` | `oxiguitar.powertab` | Power Tab Editor 1.0 to 1.7 files (.ptb) | Power Tab Editor 1.7 files (.ptb) |

**Opening.** The song's details, every guitar with its tuning, capo, sound, volume and pan, time and key signatures, tempo and triplet feel, repeats and alternate endings, rehearsal signs, segno, coda and the other directions, chord names and diagrams, rhythm slashes, dynamics, both voices of every staff, and the note effects: bends, the tremolo bar, slides, hammer-ons and pull-offs, vibrato, natural, tapped and artificial harmonics, trills, tremolo picking, palm mutes, let ring, staccato, accents, ghost and muted notes, grace notes, tuplets, arpeggios, pick strokes, tapping, volume swells and octave marks. What OxiGuitar has no place for (ritardando and accelerando marks, among others) is named in the import log.

**Guitars and the bass.** A Power Tab file has a guitar score and a bass score, and puts guitars on staves with "guitar in" marks. Each guitar becomes a track that plays the staff it is on; the bass score's tracks come after. When the two scores repeat differently, the song is written out in full, as it plays. Music no guitar plays is kept in muted tracks, as Power Tab Editor leaves it silent.

**Saving.** OxiGuitar saves in Power Tab Editor 1.7's form, which every program that opens `.ptb` files reads. Power Tab holds less than OxiGuitar: three staves in each of its two scores (so six tracks, and no drums), seven strings, two voices, values from whole to sixty-fourth notes. The rest is named before saving, and a file saved twice comes back the same. Power Tab Editor 2's own `.pt2` files are neither read nor written.

![Power Tab Editor 2's volume_swells.ptb test file opened in OxiGuitar](docs/images/volume-swells.png)

The picture is [`fixtures/powertab-editor/volume_swells.ptb`](fixtures/powertab-editor/volume_swells.ptb), one of Power Tab Editor 2's test files, opened in OxiGuitar.

The file type is decided from the file's contents, never from its extension: OxiGuitar recognises a Power Tab file by its first bytes, `ptab`. It needs OxiGuitar 1.0 or later.

[docs/design.md](docs/design.md) says what is read and how, what is left out, and why.

## Manual

The manual is at <https://mateusrdp.github.io/oxiguitar-powertab/>. Its source is in [docs/manual](docs/manual). It covers what the plugin is for, how it works, what it needs and how to install it.

## Install

Every [release](https://github.com/mateusrdp/oxiguitar-powertab/releases) holds a zip per system (Linux x86_64 and ARM64, Windows x86_64 and ARM64, macOS), a `.deb` and an `.rpm` for Linux, a per-user installer for Windows (no administrator needed), a `.pkg` for macOS, and a `SHA256SUMS` file. The [manual's install page](https://mateusrdp.github.io/oxiguitar-powertab/install.html) says which one to use and how to keep it updated.

On macOS, Homebrew installs it too, from [our tap](https://github.com/mateusrdp/homebrew-oxiguitar): `brew install --cask oxiguitar-powertab`.

You can also copy `powertab.oxp` from a zip into OxiGuitar's plugin folder by hand ([Installing](https://mateusrdp.github.io/oxiguitar-powertab/install.html)).

Found a file it reads wrongly? Please [open an issue](https://github.com/mateusrdp/oxiguitar-powertab/issues/new) with the file if you can share it.

## Testing

Every test, with one command (`--corpus DIR` adds your own files):

```sh
python3 scripts/test-all.py
```

## Build and test

Rust 1.99 or later from [rustup](https://rustup.rs). The plugin SDK, the score model and the player's bar order come from OxiGuitar's repository by its git tag (`v1.0.0`); nothing of OxiGuitar's is on crates.io. No Rust library reads Power Tab files, so the reader is our own code, ported from [Power Tab Editor 2](https://github.com/powertab/powertabeditor)'s (GPL-3.0-or-later), with [encoding_rs](https://crates.io/crates/encoding_rs) for the texts.

```sh
cargo test                  # the reader, and the plugin as an .oxp file
./build-oxp.sh              # dist/powertab-VERSION-SYSTEM-ARCH.oxp
python3 scripts/test-all.py --corpus DIR   # every test on your own files, as the manual's Testing page says
```

`cargo test` reads Power Tab Editor 2's own test files and checks them against what its tests say they hold, writes them and reads them back, writes a score using everything Power Tab holds and reads it back exactly, reads (and writes) damaged copies of them, then builds the plugin as the `.oxp` file we ship and checks it through OxiGuitar's own plugin host (the contract suite of `oxiguitar-plugin-test`). With Power Tab files of a private collection in `corpus/files/` (never committed), `cargo test --test corpus` reads each of them. [CONTRIBUTING.md](CONTRIBUTING.md) has the rest of the rules.

What is where:

- `src/stream.rs`: the MFC archive's numbers, lists and strings. `src/ptb.rs`: the file as it is stored.
- `src/convert.rs`: one score (guitar or bass) as OxiGuitar's: bars, guitars as tracks, what is placed by position. `src/beats.rs`: positions, notes and rhythm slashes as beats. `src/chord.rs`: chord names, both ways. `src/merge.rs`: the two scores joined.
- `src/write.rs`: OxiGuitar's score laid out as Power Tab's (tracks to staves, bars to systems, beats to positions). `src/out.rs`: the MFC archive written, as Power Tab Editor 1.7 numbers its classes and objects.
- `fixtures/powertab-editor/`: Power Tab Editor 2's test files, under the GPL (their [NOTICE](fixtures/powertab-editor/NOTICE)).
- `fuzz/`: a fuzz target for the reader ([fuzz/README.md](fuzz/README.md)).

## Releases

The maintainer releases with the Release button in oxiguitar-packages: it bumps the version, merges `develop` into `main` and tags it. [`release.yml`](.github/workflows/release.yml) then builds the plugin for every system with the packages' reusable plugin-release workflow, makes the packages and a draft release; publishing the draft starts [`publish.yml`](.github/workflows/publish.yml), which tells the package repositories. Every pull request gets the same builds as test builds, kept for 14 days under its Release run.

## Credits

The reader is a port of [Power Tab Editor 2](https://github.com/powertab/powertabeditor)'s (Cameron White and contributors, GPL-3.0-or-later), which follows Brad Larsen's Power Tab Editor 1.7; [TuxGuitar](https://github.com/helge17/tuxguitar)'s importer was a second reading of the format. Texts are decoded with [encoding_rs](https://github.com/hsivonen/encoding_rs). Built on OxiGuitar's plugin SDK. Thank you to Brad Larsen for Power Tab Editor, and to the Power Tab Editor 2 team for keeping its files open. The manual's [Credits](https://mateusrdp.github.io/oxiguitar-powertab/credits.html) page lists every project with its authors and licence.

## Licence

GPL-3.0-or-later. See LICENSE. The code ported from Power Tab Editor 2 and its test files in `fixtures/powertab-editor/` are GPL-3.0-or-later too.
Contributions are welcome under the same terms; see
[CONTRIBUTING.md](CONTRIBUTING.md).
