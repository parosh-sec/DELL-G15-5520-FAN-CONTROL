#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(target/release/g15ctl --version | cut -d' ' -f2)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ "$(dpkg --print-architecture)" == amd64 ]]
mkdir -p target/packages
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
chmod 755 "$root"
install -d "$root/DEBIAN" "$root/usr/bin" "$root/usr/lib/g15-play"
install -m755 target/release/{g15-play,g15ctl} "$root/usr/lib/g15-play/"
ln -s ../lib/g15-play/g15-play "$root/usr/bin/g15-play"
install -Dm644 packaging/g15-play.desktop "$root/usr/share/applications/g15-play.desktop"
install -Dm644 packaging/g15-play.svg "$root/usr/share/icons/hicolor/scalable/apps/g15-play.svg"
install -Dm644 ../LICENSE "$root/usr/share/doc/g15-play/copyright"
cat > "$root/DEBIAN/control" <<EOF
Package: g15-play
Version: $version
Section: utils
Priority: optional
Architecture: amd64
Maintainer: G15 Play Project <parosh-sec@users.noreply.github.com>
Homepage: https://github.com/parosh-sec/DELL-G15-5520-FAN-CONTROL
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= 2.35), libgcc-s1, libgl1, libegl1, libx11-6, libx11-xcb1, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libxcursor1, libxi6, libxrandr2
Description: Thermal dashboard for Dell G15 5520
 View available sensors and use supported kernel power profiles.
 Linux hardware support is experimental. Direct fan control and
 Game Shift are unavailable.
EOF
dpkg-deb --root-owner-group -Zxz --build "$root" "target/packages/g15-play_${version}_amd64.deb"
