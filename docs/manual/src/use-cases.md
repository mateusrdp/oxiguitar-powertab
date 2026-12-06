# How to use it

## Check it is installed

**Tools → Plugins…** lists every plugin OxiGuitar found, with its version, and lets you switch any of them off:

![The Plugins dialog: each plugin with a tick box, its name and version, whether it is loaded, and the file it came from](images/plugins-dialog.png)

## Open a Power Tab file

**File → Open…** and pick a `.ptb` file, or double-click one if your system links the file type to OxiGuitar. OxiGuitar looks inside the file to decide which plugin reads it; the extension doesn't matter.

Anything the plugin couldn't bring across is listed in the footer at the bottom of the window when the file opens.

## Save as a Power Tab file

**File → Save As…** and pick Power Tab (`.ptb`). Power Tab holds less than OxiGuitar, so before saving OxiGuitar lists what won't fit and asks whether to keep it in a `.oxg` file beside the song or to leave it out. What to expect:

- **Six tracks at most.** Power Tab has a guitar score and a bass score, each with three staves. Basses go in the bass score, everything else in the guitar score, while there is room; drum tracks can't be saved.
- **Two voices, seven strings, whole notes to sixty-fourths**, and only the first staff of a track (a piano's left hand is left out).
- **Lines of music.** Bars are laid out four to a line, or as many as each line holds in Design Mode, fewer where the notes are dense.
- **Chord names** are kept when Power Tab can spell them (it knows fourteen kinds of chord and sixteen alterations); dynamics, texts, tempo changes and triplet feel are kept too.

A file saved, opened and saved again comes back the same.

## What you'll see

- **A track for each guitar.** A guitar plays the staff its "guitar in" mark puts it on, from that mark on, and rests where it is on no staff. Several guitars on one staff each get the staff's notes.
- **Music no guitar plays** (a staff or rhythm slashes no guitar is put on) is kept in a track of its own, named after the staff, and muted: Power Tab Editor doesn't play it either. Unmute it in the mixer to hear it.
- **The bass score's tracks after the guitar score's.** When the two scores repeat differently, the song is written out in full, as it plays, so the bass plays with the right guitar bars. The import log says so.
- **Rhythm slashes** are slashed beats that play the chord named above them, as Power Tab Editor 2 plays them.
- **The lyrics and the arranger**, which Power Tab keeps in the song's details, are in the score's notes (**File → Properties**).
