#!/bin/bash
# 编译三个程序：packaging/build.sh，结果在 target/<目标>/release/。先 cargo fetch --locked 过的不再联网。
# SMALL=1：有带 rust-src 的 nightly 时连标准库一起编译，程序更小。平时用稳定版。
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/target}
target=$(uname -m)-unknown-linux-gnu how=(--locked)
RUSTFLAGS="-Clink-arg=-fuse-ld=lld -Clink-arg=-Wl,-z,relro,-z,now,--icf=all --remap-path-prefix=$PWD=mi-agent-desktop --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"
# 这种写法 glibc 2.36 才认识，在更旧的系统上编译时不用。
[ "$(printf '%s\n' 2.36 "$(getconf GNU_LIBC_VERSION | cut -d' ' -f2)" | sort -V | head -1)" != 2.36 ] || RUSTFLAGS+=" -Clink-arg=-Wl,-z,pack-relative-relocs"
if [ -n "${SMALL:-}" ] && [[ $(rustc --version) == *nightly* ]] && [ -f "$(rustc --print sysroot)/lib/rustlib/src/rust/library/Cargo.lock" ]; then
    RUSTFLAGS+=" -Zunstable-options -Cpanic=immediate-abort -Cforce-unwind-tables=no"
    export CARGO_PROFILE_RELEASE_PANIC=immediate-abort
    how+=(-Z panic-immediate-abort -Z build-std=std,panic_abort -Z build-std-features=optimize_for_size)
fi
export RUSTFLAGS
# 画公式和图的、运行浏览器的各是单独的程序，不和窗口编在一起。
for at in . figures web; do (cd "$at" && cargo build --release --target "$target" "${how[@]}"); done
