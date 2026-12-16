# Satchel

**Everything you copied, one keystroke away.**

Satchel is a keyboard-first clipboard history for Linux. Press Super+V, type a few
letters, press Enter. It keeps text, links, code, colors and images, and shows each
one in a large preview before you paste it.

| | |
| --- | --- |
| Name | Satchel |
| Command | `satchel` |
| App ID | `io.github.MedAdemBHA.Satchel` |
| Repository | `github.com/MedAdemBHA/satchel` |
| License | MIT |
| Language | Python 3, GTK 4 |
| Size | one file, about 950 lines, no build step |
| Status | 0.1, daily use on Pop!_OS 24.04 with COSMIC |

## The name

A satchel is the bag you carry your things in during the day. Satchel carries what
you copy, so it is still there when you need it an hour later. The name is short,
easy to type as a command, and when it was chosen (December 2026) no clipboard app
on GitHub, Flathub or the Ubuntu archive used it.

## The problem

Linux copies one thing at a time. Copy a second thing and the first is gone. Most
clipboard managers fix that with a long list in a panel menu, which is slow to scan
and hard to search, or with an old-fashioned window that fills the screen on tiling
desktops. On COSMIC and other Wayland desktops, many of them cannot see the
clipboard at all.

## Who it is for

- Developers who copy code, commands, links and error messages all day
- Anyone coming from macOS who misses Alfred, Raycast or Paste
- People on tiling or keyboard-driven desktops: COSMIC, Hyprland, Sway, i3

## What it does

- **Search as you type.** Every word you type must match, in any order
- **Large preview.** Code with syntax colors, images at full size with their
  dimensions, links as a card with the site name, colors as a swatch
- **Groups by day.** Today, Yesterday, the weekday, then Earlier
- **Filters.** All, Pinned, Text, Links, Code, Images, switched with Tab
- **Pins.** Keep snippets you reuse; pins are never trimmed
- **Quick copy.** Alt+1 to Alt+9 copies the numbered item without moving
- **Private.** History stays in one SQLite file on your machine. Anything a
  password manager marks as secret is skipped
- **Instant.** Satchel stays running in the background, so the popup opens in about
  0.2 seconds; image thumbnails are cached

## Keys

| Key | Action |
| --- | --- |
| Type | Search |
| `↑` `↓`, `Ctrl+J` `Ctrl+K` | Move |
| `Enter` | Copy and close |
| `Alt+1` to `Alt+9` | Copy the numbered item |
| `Tab`, `Shift+Tab` | Next or previous filter |
| `Ctrl+P` | Pin or unpin |
| `Ctrl+O` | Open a link in the browser |
| `Ctrl+Backspace` | Remove from history |
| `Esc` | Clear the search, then close |

## Where it runs

| Desktop | Records copies | Shortcut set by installer |
| --- | --- | --- |
| COSMIC | Yes | Yes, Super+V, floating window |
| KDE Plasma (Wayland or X11) | Yes | No, the installer prints the steps |
| Hyprland, Sway, river, labwc, Wayfire | Yes | No, the installer prints the config lines |
| Any X11 desktop: Xfce, Cinnamon, MATE, i3 | Yes | i3 lines printed, others by hand |
| GNOME on X11 | Yes | Yes, Super+V |
| GNOME on Wayland | When you open Satchel | Yes, Super+V |

GNOME on Wayland does not let apps watch the clipboard. There, Satchel saves what is
on the clipboard each time you open it.

Tested so far: COSMIC on Wayland and X11 through XWayland. Others are expected to
work from how they handle the clipboard, and need testing.

## How it works

- **Recording.** On Wayland two `wl-paste --watch` processes hand each new copy to
  Satchel, one for text and one for images. On X11, GTK reports clipboard changes
  directly. Both end in `~/.local/share/satchel/state.sqlite`
- **Copying.** On Wayland through `wl-copy`; on X11 Satchel serves the clipboard
  itself, which works because it stays running
- **COSMIC bonus.** If the cosmic-ext clipboard applet is installed, Satchel also
  reads the history it saved, so older copies show up too
- **History size.** 2000 entries by default (`SATCHEL_KEEP`), pins excluded

## How it compares

| | Satchel | CopyQ | Clippy Land, clip-paste | GNOME Clipboard Indicator |
| --- | --- | --- | --- | --- |
| Form | Centered popup | Full window | COSMIC panel applet | GNOME panel menu |
| Search as you type | Yes | Yes | Basic | Yes |
| Large preview | Yes | Small | No | No |
| Code colors | Yes | No | No | No |
| Works across desktops | Yes | Yes | COSMIC only | GNOME only |
| Setup | One script | Many settings | Applet | Extension |

What CopyQ does that Satchel does not: scripting, tabs, sync and editing entries.
Satchel stays small on purpose.

## Look

- Dark, quiet surfaces (`#151517`) with hairline borders, so the preview carries
  the color
- One amber accent (`#F0B44C`) for the selection and pins
- Fira Sans for the interface, Fira Mono for code, times and key labels
- Key labels drawn as small keycaps, the one detail that repeats everywhere

## Roadmap

1. **Paste for you.** Enter types the item into the window you came from, so
   Ctrl+V is no longer needed (via the virtual keyboard protocol or ydotool)
2. **Snippets.** Saved text you call up with a short keyword, like `;addr`
3. **Light theme** that follows the system setting
4. **Packages.** Flatpak on Flathub, then AUR and a `.deb`
5. **Native COSMIC version** in Rust with libcosmic, if people ask for it

## Install

```sh
git clone https://github.com/MedAdemBHA/satchel.git
cd satchel && ./install.sh
```

`./install.sh --uninstall` removes it again. Your history stays in
`~/.local/share/satchel` until you delete that folder.
