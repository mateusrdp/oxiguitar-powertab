# How to use it

## Check it is installed

**Tools → Plugins…** lists every plugin OxiGuitar found, with its version, and lets you switch any of them off:

![The Plugins dialog: each plugin with a tick box, its name and version, whether it is loaded, and the file it came from](images/plugins-dialog.png)

## Open a Power Tab file

**File → Open…** and pick a `.ptb` file, or double-click one if your system links the file type to OxiGuitar. OxiGuitar looks inside the file to decide which plugin reads it; the extension doesn't matter.

Anything the plugin couldn't bring across is listed in the footer at the bottom of the window when the file opens.

To keep your changes, save with **File → Save As…** in a format OxiGuitar writes, such as Guitar Pro (`.gp`). Power Tab files can't be saved.

## What you'll see

- **A track for each guitar.** A guitar plays the staff its "guitar in" mark puts it on, from that mark on, and rests where it is on no staff. Several guitars on one staff each get the staff's notes.
- **Music no guitar plays** (a staff or rhythm slashes no guitar is put on) is kept in a track of its own, named after the staff, and muted: Power Tab Editor doesn't play it either. Unmute it in the mixer to hear it.
- **The bass score's tracks after the guitar score's.** When the two scores repeat differently, the song is written out in full, as it plays, so the bass plays with the right guitar bars. The import log says so.
- **Rhythm slashes** are slashed beats that play the chord named above them, as Power Tab Editor 2 plays them.
- **The lyrics and the arranger**, which Power Tab keeps in the song's details, are in the score's notes (**File → Properties**).
