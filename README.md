<img src="docs/icon.png" width="128" alt="Guion's icon: an orange pixel cat peeking over a script page">

# guion

A small, monochrome screenplay editor. *Guion* is Spanish for screenplay.

It lays out [Fountain](https://fountain.io) as you type, and comes in two
forms: a plugin and theme for [micro](https://micro-editor.github.io), and a
native app for macOS and Linux.

The layout is real spaces, which Fountain ignores on everything but action,
so files stay portable.

<p align="center">
  <img src="docs/godfather.png" width="620" alt="A scene from The Godfather in the default black theme">
</p>
<p align="center">
  <img src="docs/colmena.png" width="49%" alt="A scene in Spanish from El espíritu de la colmena in the light paper theme">
  <img src="docs/haine.png" width="49%" alt="A scene in French from La Haine in the Gruvbox Dark theme">
</p>

<sub>Themes: `mono`, `paper`, and Ghostty's Gruvbox Dark with Monaspace Xenon.
Dialogue briefly quoted from *The Godfather* (1972), *El espíritu de la colmena*
(1973) and *La Haine* (1995); the descriptions are our own.</sub>

## Install

    brew install micro
    ./install.sh

PDF export uses the app below if it is installed; without it, `brew install uv`
too.

This symlinks `micro/` into `~/.config/micro` and `bin/guion-term` into
`~/.local/bin`, so edits here are live. The launcher needs macOS, Ghostty and
IBM Plex Mono; without them, open a `.fountain` file in micro directly.

The keys use Alt. For Shift-Enter (a plain line break), Ghostty needs
`keybind = shift+enter=text:\x1b\r`; Alt-Enter works everywhere.

## The app

`gui/` is the same editor as a single native binary for macOS and Linux, in
Rust, with the font built in. It shares the files, the rules and the Fountain
sheet with the micro version.

    cargo install --locked --path gui
    guion kettle

On a Mac, `gui/mac/bundle.sh` builds Guion.app and installs it in
/Applications. There it uses the system's file windows and opens scripts from
the Finder; on Linux you type the path.

`F1` shows the keys (`Ctrl` instead of `Cmd` on Linux). `Cmd-T` switches
themes and `Shift-Cmd-T` fonts, with a live preview. `Cmd-P` is the outline:
type to filter the sections and scenes, Enter to go there. `Cmd-E` makes a PDF
next to the script; `guion --pdf kettle.fountain` does the same without a
window. `Cmd-,` opens the settings (on a Mac everything is in the menu bar
too), `~/.config/guion/config`:

    theme = light:paper,dark:mono
    font = Menlo
    font-size = 16
    scene = #ffcc66 bold

Files ending in `.md` switch to Markdown: lists continue, Tab nests them, and
the outline shows the headings. The screenplay rules are off.

`color = on`, or Tab in the theme switcher, colors headings, names, sections,
lists and links with the theme's accents. The prose stays in the text color.
`night` and `day` are made for it.

Themes are files in `~/.config/guion/themes`, and Ghostty themes work as they
are. `guion --list-themes` lists what is available.

    cd gui && cargo test       # rules, painting, files, app
    gui/tests/micro.sh         # the same key scripts, replayed in micro

`gui/mac/store/build.sh` makes the App Store version: the same code in Apple's
sandbox, with a winit patched to leave out private Apple functions. It asks
where to put PDFs, and keeps its settings in its own container.
`gui/mac/store/try.sh` runs it through a day's work. Everything that calls
macOS directly is in `gui/mac/native`, the only place with unsafe code.

## Use

    guion-term kettle  # opens kettle.fountain

`Ctrl-g` shows the keys, `Alt-g` the Fountain markup.

## Layout

    micro/plug/screenplay/   layout, name suggestions, page count, PDF export
    micro/syntax/            Fountain highlighting
    micro/colorschemes/      mono
    micro/help/              the two cheat sheets
    bin/guion-term           window size and font
    gui/                     the native app; font under the OFL
