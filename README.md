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

## Use

    scribe kettle      # opens kettle.fountain

`Ctrl-g` shows the keys, `Alt-g` the Fountain markup.

## Layout

    micro/plug/screenplay/   layout, name suggestions, page count, PDF export
    micro/syntax/            Fountain highlighting
    micro/colorschemes/      mono
    micro/help/              the two cheat sheets
    bin/scribe               window size and font
