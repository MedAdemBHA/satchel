# Satchel

**Everything you copied, one keystroke away.**

Satchel is a keyboard-first clipboard history for Windows, macOS and Linux. Press
the shortcut, type a few letters, press Enter. It keeps text, links, code, colors and images, and shows each
one in a large preview before you paste it.

| | |
| --- | --- |
| Name | Satchel |
| Command | `satchel` |
| App ID | `io.github.MedAdemBHA.Satchel` |
| Repository | `github.com/MedAdemBHA/satchel` |
| License | MIT |
| Built with | Tauri 2: Rust, plain HTML, CSS and JavaScript |
| Size | about 10 MB installed |
| Status | 0.2, daily use on Pop!_OS 24.04 with COSMIC |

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
- **Instant.** Satchel stays running in the background, so the popup opens
  without delay; image thumbnails are cached
- **Yours to shape.** Three themes (Ember, Paper, Tide), eight accent colors, how
  many copies to keep and for how long (forever down to one day), images on or off

## Keys

| Key | Action |
| --- | --- |
| Type | Search |
| `↑` `↓` | Move |
| `Enter` | Copy and close |
| `Alt+1` to `Alt+9` | Copy the numbered item |
| `Tab`, `Shift+Tab` | Next or previous filter |
| `Ctrl+P` | Pin or unpin |
| `Ctrl+O` | Open a link in the browser |
| `Ctrl+Backspace` | Delete the item |
| `Ctrl+,` | Settings |
| `Esc` | Clear the search, then close |

On macOS, `⌘` replaces `Ctrl` and `⌥` replaces `Alt`.

## Where it runs

| System | Records copies | Shortcut |
| --- | --- | --- |
| Windows 10 and 11 | Yes | Win+Shift+V |
| macOS 11 and newer | Yes | ⌘⇧V |
| Linux X11 (Xfce, Cinnamon, MATE, i3, GNOME on X11) | Yes | Super+V |
| Linux Wayland: COSMIC, KDE Plasma, Hyprland, Sway | Yes | Set in desktop settings |
| GNOME on Wayland | Each time you open Satchel | Set in desktop settings |

Wayland does not let apps grab global keys, so on Wayland you bind the `satchel`
command to a key yourself. Running `satchel` again toggles the open window.

Tested so far: Linux (COSMIC on Wayland, and X11 through XWayland). Windows and macOS
builds are compiled and checked by GitHub Actions on every push and still need
testing on real machines.

## How it works

- **Recording.** On Windows, macOS and X11, clipboard-rs reports every change. On
  Wayland, `wl-paste --watch` does. Everything ends in one SQLite file in the app
  data folder
- **Copying.** Through the system clipboard, or `wl-copy` on Wayland
- **Linux bonus.** History from the first Python version of Satchel is imported on
  the first start, and on COSMIC the cosmic-ext clipboard applet's history is shown
  too
- **Packaging.** GitHub Actions builds `.exe`, `.dmg`, `.deb`, `.rpm` and AppImage
  files when a version tag is pushed

## How it compares

| | Satchel | CopyQ | Clippy Land, clip-paste | GNOME Clipboard Indicator |
| --- | --- | --- | --- | --- |
| Form | Centered popup | Full window | COSMIC panel applet | GNOME panel menu |
| Search as you type | Yes | Yes | Basic | Yes |
| Large preview | Yes | Small | No | No |
| Code colors | Yes | No | No | No |
| Windows, macOS, Linux | Yes | Yes | COSMIC only | GNOME only |
| Themes | 3, plus accents | Many, complex | No | No |
| Setup | One script | Many settings | Applet | Extension |

What CopyQ does that Satchel does not: scripting, tabs, sync and editing entries.
Satchel stays small on purpose.

## Look

- Three themes. Ember: dark graphite with amber. Paper: warm light paper with burnt
  orange. Tide: deep blue with teal
- Quiet surfaces with hairline borders, so the preview carries the color
- Fira Sans for the interface, Fira Mono for code, times and key labels, bundled so
  it looks the same on every system
- Key labels drawn as small keycaps, the one detail that repeats everywhere
- Icon: a satchel in amber on a dark tile

## Roadmap

1. **Paste for you.** Enter types the item into the window you came from
2. **Snippets.** Saved text you call up with a short keyword, like `;addr`
3. **Signed builds** for macOS and Windows, so no security warning on first start
4. **More package stores:** Flathub, AUR, winget, Homebrew
5. **Custom shortcut** chosen in settings

## Install

Installers for each system are on the
[releases page](https://github.com/MedAdemBHA/satchel/releases/latest). To build it
yourself:

```sh
git clone https://github.com/MedAdemBHA/satchel.git
cd satchel && npm install && npm run build
```
