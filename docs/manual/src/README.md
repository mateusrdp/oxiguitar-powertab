# Power Tab plugin

This plugin lets OxiGuitar open and save songs in Power Tab Editor's format. Sites such as Ultimate Guitar still host a lot of tabs in this format, and with the plugin they open like any other score: you can view them, play them, edit them and save them as Guitar Pro, MusicXML or any other format OxiGuitar writes.

It reads `.ptb` files and writes them as Power Tab Editor 1.7 did, so what you save opens in Power Tab Editor, Power Tab Editor 2 and TuxGuitar. It makes no sound.

## What Power Tab Editor is

Power Tab Editor 1.7, by Brad Larsen, was a free tablature editor for Windows, released in 2000. For years it was one of the most popular ways to share guitar tabs, and its `.ptb` files are still everywhere. It hasn't been developed since. Power Tab Editor 2, by Cameron White and contributors, is its open-source successor; it opens the old files and saves its own `.pt2` format.

A `.ptb` file holds two scores, one for the guitars and one for the bass. Each is laid out in lines of music (systems), with the guitars put on staves by "guitar in" marks. OxiGuitar has one row of bars and a track for each instrument, so the plugin turns each guitar into a track and joins the two scores.

## What comes across

The song's details, every guitar with its tuning, capo, sound, volume and pan, time and key signatures, tempo and triplet feel, repeats and alternate endings, rehearsal signs, segno, coda and the other directions, chord names and diagrams, rhythm slashes, dynamics, both voices of every staff, and the note effects: bends, the tremolo bar, slides, hammer-ons and pull-offs, vibrato, harmonics, trills, tremolo picking, palm mutes, let ring, staccato, accents, ghost and muted notes, grace notes, tuplets, arpeggios, pick strokes, tapping, volume swells and octave marks. What OxiGuitar has no place for is listed in the import log when the file opens.
