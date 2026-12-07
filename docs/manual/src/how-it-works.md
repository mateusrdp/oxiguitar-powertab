# Architecture and strategy

No Rust library reads Power Tab files, so the reader is our own code, a port of Power Tab Editor 2's reader (C++, GPL-3.0-or-later), which itself follows Power Tab Editor 1.7's own source. It reads the file in three steps:

1. **The file as it is stored** (`src/ptb.rs`, `src/stream.rs`): Power Tab Editor 1.7 saved with Microsoft's MFC archives, so the file is a header, then two scores, each a list of guitars, chord diagrams, floating texts, guitar-ins, tempo markers, dynamics, alternate endings and systems. Files of versions 1.0, 1.0.2 and 1.5 store a few things differently and are read too. Every read is checked: a damaged file gives an error, never a crash.
2. **Each score as OxiGuitar's** (`src/convert.rs`, `src/beats.rs`): a system's barlines sit at position indices, so a bar is every position from one barline to the next. Each guitar becomes a track following its guitar-ins; tempo markers, chord names, dynamics and directions go to the beat at or before their position. Bends, whammy dives and artificial harmonics take the shapes Power Tab Editor 2 gives them when it exports to Guitar Pro.
3. **The two scores joined** (`src/merge.rs`): when the guitar and bass scores have the same bars, the bass tracks are simply added. When they repeat differently, both are written out in the order they play (OxiGuitar's own playing order), and the shorter one rests to the end.

Writing goes the other way (`src/write.rs`, `src/out.rs`): each track becomes a guitar on a staff of its own (basses in the bass score), bars are grouped into lines of music, and every moment a beat starts in a bar gets a position shared by all the staves, so notes played together line up. The file is written in Power Tab Editor 1.7's form, numbering its objects as Power Tab Editor 1.7 (an MFC program) does, so that program can open it too; Power Tab Editor 2's own reader opens everything our tests write.

The plugin recognises a Power Tab file by its first four bytes, `ptab`, not by the extension. Texts are read in the Windows code page Power Tab Editor 1.7 wrote them in.

## Current limitations

- **Power Tab holds less than OxiGuitar** when saving: six tracks, no drums, two voices, seven strings, whole to sixty-fourth notes, one tremolo-picking and trill speed, no slurs, hairpins, fingerings or barres. Saving names each of these.
- **Power Tab Editor 1.7 itself** hasn't been tried on what the plugin writes (it runs only on Windows); Power Tab Editor 2's reader has.
- **Power Tab Editor 2's own `.pt2` files** aren't read.
- **Ritardando, accelerando and l'istesso tempo marks**, triplet feel marked on single notes, and page layout (fonts, spacing) are left out, and the import log says so.
- **Floating text**, placed anywhere on Power Tab's page, goes to the beat nearest below it; the place can be a beat off.
- **A guitar moving from one staff to another inside a bar** plays the second staff in that whole bar.

## Where you can help

- **Files you have**, especially from Power Tab Editor 1.0 to 1.5, which our tests have none of. Never attach files you aren't allowed to share.
- **Comparing with Power Tab Editor**: open a file in both programs and tell us what differs.

Every change needs its tests and a row on the [Features](features.md) page; the [Testing](testing.md) page says how to run them.
