# Satchel

**Everything you copied, one keystroke away.**

A keyboard-first clipboard history for Linux. Press Super+V, type a few letters,
press Enter. Made on COSMIC, works on Wayland and X11.

![Satchel showing a code snippet with syntax colors](docs/code.png)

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

Satchel needs Python 3 and GTK 4 for Python. On Wayland it also needs `wl-clipboard`.
`pygments` adds code colors.

```sh
# Debian, Ubuntu, Pop!_OS, Mint
sudo apt install python3-gi gir1.2-gtk-4.0 wl-clipboard python3-pygments
# Fedora
sudo dnf install python3-gobject gtk4 wl-clipboard python3-pygments
# Arch, Manjaro
sudo pacman -S python-gobject gtk4 wl-clipboard python-pygments

git clone https://github.com/MedAdemBHA/satchel.git
cd satchel && ./install.sh
```

The installer starts Satchel at login and sets Super+V on COSMIC and GNOME. On KDE,
Hyprland, Sway and i3 it prints the lines to add. `./install.sh --uninstall` removes it.

## Where it runs

| Desktop | Records copies |
| --- | --- |
| COSMIC, KDE Plasma, Hyprland, Sway, river, labwc, Wayfire | Yes |
| Any X11 desktop: Xfce, Cinnamon, MATE, i3, GNOME on X11 | Yes |
| GNOME on Wayland | Each time you open Satchel, since GNOME blocks clipboard watching |

On COSMIC, if nothing gets recorded, turn on clipboard access and log out and back in:

```sh
mkdir -p ~/.config/environment.d
echo COSMIC_DATA_CONTROL_ENABLED=1 > ~/.config/environment.d/clipboard.conf
```

If you use the [cosmic-ext clipboard applet](https://github.com/cosmic-utils/clipboard-manager),
Satchel also shows the history the applet saved.

## Settings

Set these in the environment of `satchel --hidden`, for example in
`~/.config/autostart/satchel.desktop`.

| Variable | Default | Meaning |
| --- | --- | --- |
| `SATCHEL_KEEP` | `2000` | Unpinned entries to keep |
| `SATCHEL_RECORD` | `1` | `0` stops Satchel from recording |
| `SATCHEL_APPLET` | `1` | `0` ignores the COSMIC applet's history |
| `SATCHEL_HOME` | `~/.local/share/satchel` | Where history and pins are stored |

## How it works

Satchel is one Python file that stays running, so the popup opens without delay.
On Wayland, `wl-paste --watch` hands each new copy to Satchel; on X11, GTK reports
clipboard changes. Everything is saved in `~/.local/share/satchel/state.sqlite`.

`python3 tools/demo.py /tmp/satchel-demo` fills a throwaway history with made-up
entries, which is how the screenshots were taken. More details, the comparison
with other clipboard managers and the roadmap are in [ABOUT.md](ABOUT.md).

## License

MIT
