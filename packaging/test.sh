#!/bin/bash
# 全部测试：packaging/test.sh。不联网的话先 cargo fetch --locked。要装 git（2.40 以上）、python3（带 cairo 和 Pillow）和 packaging/Dockerfile 里列的库。
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/target}
packaging/licenses.py --check
# 不做只让程序变小的优化，时间少一半。
unset RUSTFLAGS
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
for at in . figures web; do (cd "$at" && cargo test --locked --release); done
(cd web && cargo build --locked --release)
python3 web/test/run.py "$CARGO_TARGET_DIR/release/mi-agent-desktop-web"
