#!/bin/bash
# 把编译好的程序和其他文件放进一个目录：packaging/install.sh <目录>。每一种包都用它，文件列在这一处。
set -euo pipefail
to=$(realpath -m "${1:?要写放进哪个目录}"); cd "$(dirname "$0")/.."
name=mi-agent-desktop from=${CARGO_TARGET_DIR:-$PWD/target}/$(uname -m)-unknown-linux-gnu/release
put() { install -Dm"$1" "$2" "$to/usr/$3"; }
put 755 "$from/$name" bin/$name
# 以前的名字。
ln -sf $name "$to/usr/bin/litemiyu-desktop"
put 755 "$from/$name-figures" lib/$name/figures
put 755 "$from/$name-web" lib/$name/web
put 644 data/$name.desktop share/applications/$name.desktop
put 644 data/settings.conf share/doc/$name/settings.conf
put 644 LICENSE share/licenses/$name/LICENSE
put 644 THIRD-PARTY-LICENSES.txt share/licenses/$name/THIRD-PARTY-LICENSES.txt
put 644 data/$name.svg share/icons/hicolor/scalable/apps/$name.svg
for size in 16 24 32 48 64 128 256; do put 644 data/icons/$size.png share/icons/hicolor/${size}x$size/apps/$name.png; done
