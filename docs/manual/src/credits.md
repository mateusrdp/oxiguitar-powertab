# Credits

Thank you to the people whose work this plugin is built on, and above all to Brad Larsen, who made Power Tab Editor, and Cameron White and the Power Tab Editor 2 contributors, who kept its files readable.

## Code we use

| Project | Authors | What it does here | Licence |
| --- | --- | --- | --- |
| [OxiGuitar's plugin SDK](https://github.com/mateusrdp/oxiguitar) (`oxiguitar-plugin`, `oxiguitar-model`, `oxiguitar-play`, and `oxiguitar-plugin-test` for the tests) | Mateus Rocha de Paula and the OxiGuitar contributors | The plugin interface, the score model, and the order bars are played in | MIT OR Apache-2.0 for the interface and SDK; GPL-3.0-or-later for the model and the player |
| [encoding_rs](https://github.com/hsivonen/encoding_rs) | Henri Sivonen and contributors | Reading texts in the Windows code page | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| [serde_json](https://github.com/serde-rs/json) | David Tolnay, Erick Tryzelaar and contributors | Tests only | MIT OR Apache-2.0 |
| [Rust](https://www.rust-lang.org/) and its standard library | The Rust Project | Everything else | MIT OR Apache-2.0 |

## Ported from

| Project | Authors | What we took | Licence |
| --- | --- | --- | --- |
| [Power Tab Editor 2](https://github.com/powertab/powertabeditor) | Cameron White and contributors | The `.ptb` reader (`source/formats/powertab_old/`), how its importer reads guitar-ins, rhythm slashes and chord names, the bend and whammy shapes of its Guitar Pro exporter, and its test files to check against | GPL-3.0-or-later |
| [TuxGuitar](https://github.com/helge17/tuxguitar) | Julian Casadesus, helge17 and contributors | A second reading of the format (its `TuxGuitar-ptb` importer), to check ours | LGPL-2.1 |

Each ported file says so at its top.

## Tools

| Tool | Use |
| --- | --- |
| [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) and [libfuzzer-sys](https://github.com/rust-fuzz/libfuzzer) | Fuzzing the reader (`fuzz/`) |
| [mdBook](https://github.com/rust-lang/mdBook) | Builds this manual |
| [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) | Checks the licences of everything we build with |

## Thanks

To Brad Larsen, for Power Tab Editor and the many tabs people wrote with it, and to Cameron White and everyone who works on Power Tab Editor 2, for keeping those files alive in open source and for code clear enough to port.
