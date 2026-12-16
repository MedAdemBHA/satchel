# Clip

A keyboard-first clipboard history for Wayland, made for the COSMIC desktop.
Press Super+V, type a few letters, press Enter.

![Clip showing a code snippet with syntax colors](docs/code.png)

## What it does

- Keeps everything you copy: text, links, code, colors and images
- Opens instantly as a floating window, searchable as you type
- Shows a large preview: code with syntax colors, images at full size with their
  dimensions, links as a card, colors as a swatch
- Groups history by day, with filters for pinned items, text, links, code and images
- Pins keep snippets you reuse, even after old history is trimmed
- Skips anything a password manager marks as secret
- Stores history locally in one SQLite file, nothing leaves your machine

| All | Images |
| --- | --- |
| ![All entries](docs/all.png) | ![Image preview](docs/image.png) |

## Keys

| Key | Action |
| --- | --- |
| Type | Search |
| `↑` `↓`, `Ctrl+J` `Ctrl+K` | Move |
| `Enter` | Copy and close, then paste with `Ctrl+V` |
| `Alt+1` to `Alt+9` | Copy the numbered item |
| `Tab`, `Shift+Tab` | Next or previous filter |
| `Ctrl+P` | Pin or unpin |
| `Ctrl+O` | Open a link in the browser |
| `Ctrl+Backspace` | Remove from history |
| `Esc` | Clear the search, then close |

## Install

You need Python 3, GTK 4 for Python and `wl-clipboard`. `pygments` adds code colors.

```sh
# Pop!_OS, Ubuntu, Debian
sudo apt install python3-gi gir1.2-gtk-4.0 wl-clipboard python3-pygments
# Fedora
sudo dnf install python3-gobject gtk4 wl-clipboard python3-pygments
# Arch
sudo pacman -S python-gobject gtk4 wl-clipboard python-pygments

git clone https://github.com/MedAdemBHA/clip.git
cd clip && ./install.sh
```

On COSMIC the installer binds Super+V, makes the popup float and starts Clip at login.
On other Wayland desktops, bind a shortcut to `~/.local/bin/clip` yourself.

### COSMIC note

COSMIC only lets apps watch the clipboard when the data control protocol is on.
If nothing gets recorded, turn it on and log out and back in:

```sh
mkdir -p ~/.config/environment.d
echo COSMIC_DATA_CONTROL_ENABLED=1 > ~/.config/environment.d/clipboard.conf
```

If you already use the [cosmic-ext clipboard applet](https://github.com/cosmic-utils/clipboard-manager),
Clip also reads the history the applet saved, so older copies show up too.

## Settings

Set these in the environment of `clip --hidden`, for example in the autostart file.

| Variable | Default | Meaning |
| --- | --- | --- |
| `CLIP_KEEP` | `2000` | Unpinned entries to keep |
| `CLIP_RECORD` | `1` | `0` stops Clip from recording |
| `CLIP_APPLET` | `1` | `0` ignores the COSMIC applet's history |
| `CLIP_HOME` | `~/.local/share/clip` | Where history and pins are stored |

## How it works

Clip is one Python file. It runs in the background so the popup opens without delay.
Two `wl-paste --watch` processes hand each new copy to Clip, which saves it in
`~/.local/share/clip/state.sqlite`. Copying an entry uses `wl-copy`.

`python3 tools/demo.py /tmp/clip-demo` fills a throwaway history with made-up
entries, which is how the screenshots were taken.

## License

MIT
