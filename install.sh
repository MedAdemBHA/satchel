#!/usr/bin/env bash
# Install Clip for the current user: ~/.local/bin/clip, start at login,
# and on COSMIC bind Super+V and make the popup float.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
bin="$HOME/.local/bin/clip"
app_id="io.github.MedAdemBHA.Clip"

need() { command -v "$1" >/dev/null 2>&1 || { echo "Missing: $1 ($2)"; missing=1; }; }
missing=0
need python3 "python3"
need wl-paste "wl-clipboard"
python3 -c 'import gi; gi.require_version("Gtk", "4.0"); from gi.repository import Gtk' 2>/dev/null \
  || { echo "Missing: GTK 4 for Python (Debian/Ubuntu/Pop: python3-gi gir1.2-gtk-4.0, Fedora: python3-gobject gtk4, Arch: python-gobject gtk4)"; missing=1; }
[ "$missing" = 0 ] || exit 1
python3 -c 'import pygments' 2>/dev/null || echo "Optional: install pygments (python3-pygments) for code colors"

mkdir -p "$HOME/.local/bin" "$HOME/.config/autostart" "$HOME/.local/share/applications"
install -m 755 "$here/clip.py" "$bin"
echo "Installed $bin"

cat > "$HOME/.config/autostart/clip.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Clip
Comment=Clipboard history popup
Exec=$bin --hidden
X-GNOME-Autostart-enabled=true
EOF

cat > "$HOME/.local/share/applications/$app_id.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Clip
Comment=Clipboard history popup
Exec=$bin
Icon=edit-paste
Terminal=false
Categories=Utility;
NoDisplay=true
EOF

if [ "${XDG_CURRENT_DESKTOP:-}" = "COSMIC" ]; then
  cfg="$HOME/.config/cosmic"
  shortcuts="$cfg/com.system76.CosmicSettings.Shortcuts/v1/custom"
  rules="$cfg/com.system76.CosmicSettings.WindowRules/v1/tiling_exception_custom"
  mkdir -p "$(dirname "$shortcuts")" "$(dirname "$rules")"

  line="    (modifiers: [Super], key: \"v\"): Spawn(\"$bin\"),"
  if [ ! -s "$shortcuts" ]; then
    printf '{\n%s\n}\n' "$line" > "$shortcuts"
    echo "Bound Super+V"
  elif grep -q 'modifiers: \[Super\], key: "v"' "$shortcuts"; then
    if grep -q "Spawn(\"$bin\")" "$shortcuts"; then
      echo "Super+V already opens Clip"
    else
      cp "$shortcuts" "$shortcuts.bak"
      sed -i "s|(modifiers: \[Super\], key: \"v\"): .*|${line# *}|" "$shortcuts"
      echo "Super+V was bound to something else, now opens Clip (old file: $shortcuts.bak)"
    fi
  else
    cp "$shortcuts" "$shortcuts.bak"
    sed -i "\$s|^}|$line\n}|" "$shortcuts"
    echo "Bound Super+V"
  fi

  rule="    (appid: \"$app_id\", titles: [\".*\"]),"
  if [ ! -s "$rules" ]; then
    printf '[\n%s\n]\n' "$rule" > "$rules"
  elif ! grep -q "$app_id" "$rules"; then
    sed -i "\$s|^]|$rule\n]|" "$rules"
  fi
  echo "Clip opens as a floating window"
else
  echo "Not on COSMIC: bind a shortcut such as Super+V to run: $bin"
fi

"$bin" --quit 2>/dev/null || true
nohup "$bin" --hidden >/dev/null 2>&1 &
echo "Clip is running. Press Super+V."
