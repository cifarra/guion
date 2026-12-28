# scribe

A small, monochrome screenplay editor: [micro](https://micro-editor.github.io)
plus one plugin that lays out [Fountain](https://fountain.io) as you type.

The layout is real spaces, which Fountain ignores on everything but action,
so files stay portable.

## Install

    brew install micro uv
    ./install.sh

This symlinks `micro/` into `~/.config/micro` and `bin/scribe` into
`~/.local/bin`, so edits here are live. The launcher needs macOS, Ghostty and
IBM Plex Mono; without them, open a `.fountain` file in micro directly.

The keys use Alt. For Shift-Enter (a plain line break), Ghostty needs
`keybind = shift+enter=text:\x1b\r`; Alt-Enter works everywhere.

## The app

`gui/` is the same editor as a single native binary for macOS and Linux, in
Rust, with the font built in. It shares the files, the rules and the Fountain
sheet with the micro version.

    cargo install --locked --path gui
    scribe-gui kettle

On a Mac, `gui/mac/bundle.sh` builds Scribe.app and installs it in
/Applications.

`F1` shows the keys. PDF export is only in the micro version for now.

    cd gui && cargo test       # rules, painting, files, app
    gui/tests/micro.sh         # the same key scripts, replayed in micro

## Use

    scribe kettle      # opens kettle.fountain

`Ctrl-g` shows the keys, `Alt-g` the Fountain markup.

## Layout

    micro/plug/screenplay/   layout, name suggestions, page count, PDF export
    micro/syntax/            Fountain highlighting
    micro/colorschemes/      mono
    micro/help/              the two cheat sheets
    bin/scribe               window size and font
    gui/                     the native app; font under the OFL
