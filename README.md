<img src="docs/logo.svg" width="96" alt="Satchel logo: a bag whose flap forms a V">

# Satchel

**Everything you copied, one keystroke away.**

A keyboard-first clipboard history for Windows, macOS and Linux. Press the shortcut,
type a few letters, press Enter.

![Satchel in the Ember theme, showing a code snippet with syntax colors](docs/ember.png)

## What it does

- Keeps everything you copy: text, links, code, colors and images
- Opens instantly as a small floating window, searchable as you type
- Shows a large preview: code with syntax colors, images at full size, links as a
  card, colors as a swatch
- Groups history by day, with filters for pinned items, text, links, code and images
- Pins keep snippets you reuse, even after old history is trimmed
- Three themes (Ember, Paper, Tide) and eight accent colors
- You choose how much history to keep and for how long, from forever to one day
- Skips anything a password manager marks as secret
- History stays on your computer in one SQLite file

| Paper | Tide |
| --- | --- |
| ![Paper theme](docs/paper.png) | ![Tide theme with an image preview](docs/images.png) |

![Settings: theme, accent, how much history to keep and for how long](docs/settings.png)

## Open it

| System | Shortcut |
| --- | --- |
| Windows | `Win+Shift+V` |
| macOS | `⌘⇧V` |
| Linux on X11 | `Super+V` |
| Linux on Wayland | bind `satchel` to a key in your desktop settings (see below) |

Satchel also sits in the system tray or menu bar.

## Keys

| Key | Action |
| --- | --- |
| Type | Search |
| `↑` `↓` | Move |
| `Enter` | Copy and close, then paste with `Ctrl+V` or `⌘V` |
| `Alt+1` to `Alt+9` (`⌥1` on macOS) | Copy the numbered item |
| `Tab`, `Shift+Tab` | Next or previous filter |
| `Ctrl+P` (`⌘P`) | Pin or unpin |
| `Ctrl+O` (`⌘O`) | Open a link in the browser |
| `Ctrl+Backspace` (`⌘⌫`) | Delete the item, or click the × on a row |
| `Ctrl+,` (`⌘,`) | Settings |
| `Esc` | Clear the search, then close |

## Settings

Open them with `Ctrl+,` (`⌘,`) or the gear at the bottom right.

- **Theme:** Ember (dark, amber), Paper (light), Tide (deep blue, teal)
- **Accent:** the theme's own color or one of seven others
- **Keep:** the last 500, 2,000 or 10,000 copies
- **For:** forever, 90 days, 30 days, 7 days or 1 day. Older copies are deleted
  automatically. Pins are always kept
- **Save images:** turn off to keep text only
- **Start at login**
- **Clear history** removes everything except pins. **Reset everything** also
  removes pins and restores the default settings

## Install

Download the file for your system from the
[latest release](https://github.com/MedAdemBHA/satchel/releases/latest):

| System | File |
| --- | --- |
| Windows | `Satchel_x.y.z_x64-setup.exe` |
| macOS, Apple silicon | `Satchel_x.y.z_aarch64.dmg` |
| macOS, Intel | `Satchel_x.y.z_x64.dmg` |
| Debian, Ubuntu, Pop!_OS, Mint | `Satchel_x.y.z_amd64.deb` |
| Fedora, openSUSE | `Satchel-x.y.z-1.x86_64.rpm` |
| Any Linux | `Satchel_x.y.z_amd64.AppImage` |

The builds are not signed yet. On macOS, right-click Satchel and choose Open the
first time. On Windows, choose More info, then Run anyway.

### Linux notes

On Wayland, Satchel needs `wl-clipboard` (the `.deb` and `.rpm` install it). Apps
can't grab global keys on Wayland, so bind a key to the `satchel` command:

- **COSMIC:** Settings > Keyboard > Custom shortcuts > `satchel` on Super+V. To make it
  float on a tiling workspace, add `io.github.MedAdemBHA.Satchel` to the floating
  window exceptions
- **GNOME:** Settings > Keyboard > Custom Shortcuts. GNOME uses Super+V for
  notifications, so pick another key or move that one first
- **KDE Plasma:** System Settings > Shortcuts > Add New > Command
- **Hyprland:** `bind = SUPER, V, exec, satchel` and
  `windowrulev2 = float, class:^(io.github.MedAdemBHA.Satchel)$`
- **Sway:** `bindsym $mod+v exec satchel` and
  `for_window [app_id="io.github.MedAdemBHA.Satchel"] floating enable`

GNOME on Wayland doesn't let apps watch the clipboard. There Satchel saves what's on
the clipboard each time you open it.

On COSMIC, if nothing gets recorded, turn on clipboard access and log out and in:

```sh
mkdir -p ~/.config/environment.d
echo COSMIC_DATA_CONTROL_ENABLED=1 > ~/.config/environment.d/clipboard.conf
```

## Build from source

You need Rust, Node.js and, on Linux, the
[Tauri system libraries](https://v2.tauri.app/start/prerequisites/).

```sh
git clone https://github.com/MedAdemBHA/satchel.git
cd satchel
npm install
npm run dev      # run with live reload
npm run build    # installers in src-tauri/target/release/bundle
```

Pushing a tag like `v0.2.0` makes GitHub build installers for all three systems and
attach them to a draft release.

## How it works

Satchel is a [Tauri 2](https://v2.tauri.app) app: Rust for the clipboard and
storage, plain HTML, CSS and JavaScript for the window. It runs in the background so
the popup opens without delay.

- Windows, macOS and Linux X11: [clipboard-rs](https://github.com/ChurchTao/clipboard-rs)
  watches the clipboard
- Linux Wayland: `wl-paste --watch`, and `wl-copy` to copy back
- History, pins and settings: one SQLite file in the app data folder

The first version was a single Python and GTK file for Linux; it is kept in
[`legacy/`](legacy). More details, a comparison with other clipboard managers and
the roadmap are in [ABOUT.md](ABOUT.md).

## License

MIT. Fira Sans and Fira Mono are included under the SIL Open Font License.
