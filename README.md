<img src="docs/icon.png" width="128" alt="Guion's icon: an orange pixel cat peeking over a script page">

# guion

A small, quiet screenplay editor. *Guion* is Spanish for screenplay.

It lays out [Fountain](https://fountain.io) as you type and turns it into a PDF
with real page breaks. It is a native app for macOS and Linux, about 2 MB, with
nothing else to install. There is also a version for the terminal, as a plugin
for [micro](https://micro-editor.github.io).

Scripts are plain text. The layout is real spaces, which Fountain ignores on
everything but action, so the files open anywhere.

<p align="center">
  <img src="docs/godfather.png" width="620" alt="A scene from The Godfather in the night theme, with amber headings and blue names">
</p>
<p align="center">
  <img src="docs/colmena.png" width="49%" alt="A scene in Spanish from El espíritu de la colmena in the light day theme, with rust headings and blue names">
  <img src="docs/haine.png" width="49%" alt="A scene in French from La Haine in the black and white mono theme">
</p>

<sub>Themes: `night`, `day` and `mono`, the default.
Dialogue briefly quoted from *The Godfather* (1972), *El espíritu de la colmena*
(1973) and *La Haine* (1995); the descriptions are our own.</sub>

## Install

**Mac:** [download Guion.zip](https://github.com/cifarra/guion/releases/latest/download/Guion.zip),
open it and move Guion to Applications. It needs macOS 12 or later and an Apple
silicon Mac (M1 or newer), and is notarized by Apple.

**From source**, with [Rust](https://rustup.rs) 1.88 or newer. On a Mac this
builds Guion.app and puts it in /Applications:

    gui/mac/bundle.sh

On Linux, and on a Mac if you want the `guion` command too:

    cargo install --locked --path gui

Linux needs X11 or Wayland, and fontconfig to use your own fonts. It compiles
there, but has not been tried on a real machine yet.

## Write

    guion kettle       # opens kettle.fountain

Enter goes from name to dialogue to action, Tab starts a character, and names
you have used are suggested as you type. On Linux, read `Ctrl` for `Cmd`:

| | |
|---|---|
| `F1`, `F2` | all the keys, the Fountain markup |
| `Cmd-P` | outline: type to filter the sections and scenes, Enter to go |
| `Cmd-L` | lay out a whole imported script |
| `Cmd-E` | make a PDF next to the script and open it |
| `Cmd-T`, `Shift-Cmd-T` | try themes, try fonts |
| `Cmd-,` | settings |

On a Mac these are in the menu bar too, and scripts open from the Finder.
`guion --pdf kettle.fountain` makes the PDF without opening a window.

Files ending in `.md` switch to Markdown: lists continue, Tab nests them, and
the outline shows the headings. Tables line up on screen, whatever they look
like in the file. The screenplay rules are off.

## Settings

`Cmd-,` opens `~/.config/guion/config`, a text file with every option
explained. Changes apply when you go back to the window.

    theme = light:paper,dark:mono
    font = Menlo
    font-size = 16
    cursor-blink = off
    scene = #ffcc66 bold

`mono`, `paper`, `amber` and `green` are built in, and so are `night` and
`day`, which color the headings, names and lists and leave the prose alone.
Ghostty themes work as they are; `color = on`, or Tab in the switcher, does the
same for them. Your own go in `~/.config/guion/themes`.
`guion --list-themes` lists what is available.

## In the terminal

The same rules inside micro, on the same files:

    brew install micro
    ./install.sh
    guion-term kettle

`Ctrl-g` shows the keys, which use Alt, and `Alt-g` the Fountain markup.

`install.sh` links `micro/` into `~/.config/micro` and `bin/guion-term` into
`~/.local/bin`, so edits here are live. `guion-term` needs macOS, Ghostty and
IBM Plex Mono; without them, open a `.fountain` file in micro directly. PDFs
are made by the app if it is installed, or else with `brew install uv`.

For Shift-Enter (a plain line break), Ghostty needs
`keybind = shift+enter=text:\x1b\r`; Alt-Enter works everywhere.

## Inside

    gui/src/                 the app: editing, pages, PDF, themes, drawing
    gui/mac/native/          calls to macOS, the only unsafe code of our own
    gui/mac/store/           the App Store version
    gui/fonts/               IBM Plex Mono, under the OFL
    micro/                   the plugin, colors and help for micro
    bin/guion-term           its window size and font

    cd gui && cargo test     # rules, pages, painting, files, settings
    gui/tests/micro.sh       # the same key scripts, replayed in micro

`gui/mac/store/build.sh` makes the App Store version: the same code in Apple's
sandbox, with a winit patched to leave out private Apple functions. It asks
where to put PDFs, and keeps its settings in its own container.
`gui/mac/store/try.sh` runs it through a day's work.

## License

Guion is free software: you can use, study, share and change it under the
[GNU General Public License](LICENSE), version 3 or later. Copyright (C)
2026-2027 cifarra.

IBM Plex Mono is under the [Open Font License](gui/fonts/OFL.txt). The Mac app
carries the licenses of the libraries it uses, in `Contents/Resources`.
