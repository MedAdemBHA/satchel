#!/usr/bin/env bash
# Install Satchel for the current user: ~/.local/bin/satchel, start at login,
# and a Super+V shortcut where the desktop allows setting one from a script.
#   ./install.sh              install or update
#   ./install.sh --uninstall  remove Satchel (your history stays in ~/.local/share/satchel)
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
bin="$HOME/.local/bin/satchel"
app_id="io.github.MedAdemBHA.Satchel"
autostart="$HOME/.config/autostart/satchel.desktop"
launcher="$HOME/.local/share/applications/$app_id.desktop"
desktop="$(echo "${XDG_CURRENT_DESKTOP:-unknown}" | tr '[:upper:]' '[:lower:]')"
session="${XDG_SESSION_TYPE:-x11}"

if [ "${1:-}" = "--uninstall" ]; then
  "$bin" --quit 2>/dev/null || true
  rm -f "$bin" "$autostart" "$launcher"
  echo "Satchel removed. Remove its shortcut in your desktop settings if you added one."
  exit 0
fi

# ---------- dependencies ----------
missing=0
command -v python3 >/dev/null || { echo "Missing: python3"; missing=1; }
python3 -c 'import gi; gi.require_version("Gtk", "4.0"); from gi.repository import Gtk' 2>/dev/null || {
  echo "Missing: GTK 4 for Python"
  echo "  Debian, Ubuntu, Pop!_OS, Mint:  sudo apt install python3-gi gir1.2-gtk-4.0"
  echo "  Fedora:                        sudo dnf install python3-gobject gtk4"
  echo "  Arch, Manjaro:                 sudo pacman -S python-gobject gtk4"
  echo "  openSUSE:                      sudo zypper install python3-gobject typelib-1_0-Gtk-4_0"
  missing=1; }
if [ "$session" = "wayland" ] && ! command -v wl-paste >/dev/null; then
  echo "Missing: wl-clipboard (package wl-clipboard), needed on Wayland"; missing=1
fi
[ "$missing" = 0 ] || exit 1
python3 -c 'import pygments' 2>/dev/null || echo "Optional: install pygments (python3-pygments) for code colors"

# ---------- files ----------
mkdir -p "$(dirname "$bin")" "$(dirname "$autostart")" "$(dirname "$launcher")"
install -m 755 "$here/satchel.py" "$bin"
cat > "$autostart" <<EOF
[Desktop Entry]
Type=Application
Name=Satchel
Comment=Clipboard history
Exec=$bin --hidden
X-GNOME-Autostart-enabled=true
EOF
cat > "$launcher" <<EOF
[Desktop Entry]
Type=Application
Name=Satchel
Comment=Clipboard history: everything you copied, one keystroke away
Exec=$bin
Icon=edit-paste
Terminal=false
Categories=Utility;
Keywords=clipboard;history;paste;copy;
StartupWMClass=$app_id
EOF
echo "Installed $bin"

# ---------- shortcut ----------
manual() {
  echo
  echo "Add the shortcut yourself:"
  echo "$1"
}

case "$desktop" in
  *cosmic*)
    cfg="$HOME/.config/cosmic"
    shortcuts="$cfg/com.system76.CosmicSettings.Shortcuts/v1/custom"
    rules="$cfg/com.system76.CosmicSettings.WindowRules/v1/tiling_exception_custom"
    mkdir -p "$(dirname "$shortcuts")" "$(dirname "$rules")"
    line="    (modifiers: [Super], key: \"v\"): Spawn(\"$bin\"),"
    if [ ! -s "$shortcuts" ]; then
      printf '{\n%s\n}\n' "$line" > "$shortcuts"
    elif grep -q "Spawn(\"$bin\")" "$shortcuts"; then
      :
    elif grep -q 'modifiers: \[Super\], key: "v"' "$shortcuts"; then
      cp "$shortcuts" "$shortcuts.bak"
      sed -i "s|^ *(modifiers: \[Super\], key: \"v\"): .*|$line|" "$shortcuts"
      echo "Super+V was bound to something else (backup: $shortcuts.bak)"
    else
      cp "$shortcuts" "$shortcuts.bak"
      sed -i "\$s|^}|$line\n}|" "$shortcuts"
    fi
    rule="    (appid: \"$app_id\", titles: [\".*\"]),"
    if [ ! -s "$rules" ]; then
      printf '[\n%s\n]\n' "$rule" > "$rules"
    elif ! grep -q "$app_id" "$rules"; then
      sed -i "\$s|^]|$rule\n]|" "$rules"
    fi
    echo "Super+V opens Satchel, as a floating window"
    ;;
  *gnome*|*unity*|*budgie*)
    base="org.gnome.settings-daemon.plugins.media-keys"
    path="/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/satchel/"
    list="$(gsettings get $base custom-keybindings)"
    if [[ "$list" != *"$path"* ]]; then
      if [ "$list" = "@as []" ] || [ "$list" = "[]" ]; then list="['$path']"; else list="${list%]}, '$path']"; fi
      gsettings set $base custom-keybindings "$list"
    fi
    gsettings set "$base.custom-keybinding:$path" name "Satchel"
    gsettings set "$base.custom-keybinding:$path" command "$bin"
    gsettings set "$base.custom-keybinding:$path" binding "<Super>v"
    # GNOME uses Super+V for the notification list; Super+M still opens it
    gsettings set org.gnome.shell.keybindings toggle-message-tray "['<Super>m']" 2>/dev/null || true
    echo "Super+V opens Satchel (notifications moved to Super+M)"
    if [ "$session" = "wayland" ]; then
      echo "Note: GNOME on Wayland does not let apps watch the clipboard. Satchel saves"
      echo "what is on the clipboard each time you open it, so open it once after copying"
      echo "something you want to keep."
    fi
    ;;
  *kde*|*plasma*)
    manual "  System Settings > Keyboard > Shortcuts > Add New > Command or Script
  Command: $bin    Shortcut: Meta+V (turn off Klipper's Meta+V first)"
    ;;
  *hyprland*)
    manual "  in ~/.config/hypr/hyprland.conf:
  bind = SUPER, V, exec, $bin
  windowrulev2 = float, class:^($app_id)\$
  windowrulev2 = center, class:^($app_id)\$"
    ;;
  *sway*)
    manual "  in ~/.config/sway/config:
  bindsym \$mod+v exec $bin
  for_window [app_id=\"$app_id\"] floating enable, move position center"
    ;;
  *i3*)
    manual "  in ~/.config/i3/config:
  bindsym \$mod+v exec $bin
  for_window [class=\"$app_id\"] floating enable, move position center"
    ;;
  *)
    manual "  bind a key (Super+V is a good choice) to run: $bin"
    ;;
esac

"$bin" --quit 2>/dev/null || true
nohup "$bin" --hidden >/dev/null 2>&1 &
echo
echo "Satchel is running."
