#!/bin/sh
# Bungkus target/release/madify menjadi paket .deb di folder dist. Jalankan dari folder repo, di Debian 13.
set -e
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
A=$(dpkg --print-architecture)
T=$(mktemp -d)
D=$T/pkg
install -Dm755 target/release/madify "$D/usr/bin/madify"
install -Dm644 linux/madify.desktop "$D/usr/share/applications/madify.desktop"
install -Dm644 assets/icon.png "$D/usr/share/pixmaps/madify.png"
install -Dm644 LICENSE "$D/usr/share/doc/madify/copyright"
mkdir -p "$D/DEBIAN" "$T/debian" dist
touch "$T/debian/control"
LIBS=$(cd "$T" && dpkg-shlibdeps -O pkg/usr/bin/madify | sed -n 's/^shlibs:Depends=//p')
# antiX tidak memasang Recommends, jadi pemutar video masuk Depends.
cat > "$D/DEBIAN/control" <<C
Package: madify
Version: $V
Architecture: $A
Section: web
Priority: optional
Maintainer: VitalyTz <17824843+VitalyTz@users.noreply.github.com>
Installed-Size: $(du -sk "$D/usr" | cut -f1)
Depends: $LIBS, fonts-material-design-icons-iconfont, fonts-noto-core | fonts-liberation | fonts-dejavu-core, xdg-utils, ca-certificates, gstreamer1.0-plugins-good, gstreamer1.0-plugins-bad, gstreamer1.0-libav
Recommends: fonts-wqy-microhei, fonts-noto-color-emoji
Provides: www-browser
Description: Lightweight web browser written in Rust
 Madify draws its own interface and opens web sites with WebKitGTK.
C
dpkg-deb --root-owner-group --build "$D" "dist/madify_${V}_$A.deb"
rm -rf "$T"
