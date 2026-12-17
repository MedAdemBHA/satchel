#!/usr/bin/env bash
# Fills the AUR and Homebrew files for a published release.
# Usage: packaging/update.sh 0.3.0   -> writes packaging/out/{PKGBUILD,.SRCINFO,satchel.rb}
set -euo pipefail
v="$1"; here="$(cd "$(dirname "$0")" && pwd)"; out="$here/out"; tmp="$(mktemp -d)"
mkdir -p "$out"
base="https://github.com/MedAdemBHA/satchel/releases/download/v$v"
sha() { curl -fsSL "$1" -o "$tmp/f" && sha256sum "$tmp/f" | cut -d' ' -f1; }
deb=$(sha "$base/Satchel_${v}_amd64.deb")
lic=$(sha "https://raw.githubusercontent.com/MedAdemBHA/satchel/v$v/LICENSE")
arm=$(sha "$base/Satchel_${v}_aarch64.dmg")
x64=$(sha "$base/Satchel_${v}_x64.dmg")
sed -e "s/@VERSION@/$v/" -e "s/@DEB_SHA@/$deb/" -e "s/@LICENSE_SHA@/$lic/" "$here/aur/PKGBUILD" > "$out/PKGBUILD"
sed -e "s/@VERSION@/$v/" -e "s/@ARM_SHA@/$arm/" -e "s/@X64_SHA@/$x64/" "$here/homebrew/satchel.rb" > "$out/satchel.rb"
cat > "$out/.SRCINFO" <<SRC
pkgbase = satchel-bin
	pkgdesc = Keyboard-first clipboard history with previews, for X11 and Wayland
	pkgver = $v
	pkgrel = 1
	url = https://github.com/MedAdemBHA/satchel
	arch = x86_64
	license = MIT
	depends = webkit2gtk-4.1
	depends = gtk3
	depends = libayatana-appindicator
	depends = wl-clipboard
	optdepends = xdotool: paste on Enter under X11
	optdepends = wtype: paste on Enter under Wayland
	optdepends = ydotool: paste on Enter under Wayland when wtype does not work
	provides = satchel
	conflicts = satchel
	source = Satchel_${v}_amd64.deb::$base/Satchel_${v}_amd64.deb
	source = LICENSE::https://raw.githubusercontent.com/MedAdemBHA/satchel/v$v/LICENSE
	sha256sums = $deb
	sha256sums = $lic

pkgname = satchel-bin
SRC
rm -rf "$tmp"
echo "wrote $out"
