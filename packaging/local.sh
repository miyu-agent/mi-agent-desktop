#!/bin/bash
# 把这里的最后一个提交打成 Arch 的包，在自己的电脑上试用：packaging/local.sh [放在哪里，默认 dist/]
# 没提交的改动不在里面。会运行测试（TEST=0 不运行），从不安装，装的命令最后会写出来。
# 有带 rust-src 的 nightly 时用它，程序更小（SMALL= 用稳定版）。QINGQI=目录：用那里的清气，不用 Cargo.lock 里固定的提交。
set -euo pipefail
repo=$(realpath "$(dirname "$0")/.."); out=$(realpath -m "${1:-$repo/dist}"); mkdir -p "$out"
work=$(mktemp -d "$out/.local-XXXXXX"); trap 'rm -rf "$work"' EXIT
rust=stable; SMALL=${SMALL-1}
if [ -n "$SMALL" ] && [ -f "$(rustc +nightly --print sysroot 2>/dev/null)/lib/rustlib/src/rust/library/Cargo.lock" ]; then rust=nightly; fi
sed -e 's/^pkgname=.*/pkgname=mi-agent-desktop/' -e '/^source=/c source=("$_pkgname::git+file://'"$repo"'#commit='"$(git -C "$repo" rev-parse HEAD)"'")' \
    -e '/^provides=/c provides=("litemiyu-desktop=$pkgver")' -e "/^conflicts=/c conflicts=('litemiyu-desktop')\\nreplaces=('litemiyu-desktop')" \
    -e "s/RUSTUP_TOOLCHAIN=stable/RUSTUP_TOOLCHAIN=$rust SMALL=$SMALL/" "$repo/packaging/aur/mi-agent-desktop-git/PKGBUILD" > "$work/PKGBUILD"
if [ -n "${QINGQI:-}" ]; then
    q=$(realpath "$QINGQI")
    sed -i -e "/^prepare()/,/^}/s|^  local at|  mkdir -p .cargo; printf '[patch.\"https://github.com/Shorin-Linux/qingqi\"]\\\\nqingqi = { path = \"$q/crates/ui\" }\\\\nqingqi-core = { path = \"$q/crates/core\" }\\\\n' > .cargo/config.toml; cargo fetch\\n  local at|" "$work/PKGBUILD"
fi
if [ "${TEST:-1}" != 0 ]; then
    cat >> "$work/PKGBUILD" <<'P'

check() {
  cd "$_pkgname"
  CARGO_TARGET_DIR="$PWD/target" packaging/test.sh
}
P
fi
(cd "$work" && BUILDDIR="$work/build" SRCDEST="$work/src" PKGDEST="$out" SRCPKGDEST="$work" makepkg -f --noprogressbar)
made=$(ls -t "$out"/mi-agent-desktop-*.pkg.tar.zst | head -1)
echo "安装：sudo pacman -U $made"
