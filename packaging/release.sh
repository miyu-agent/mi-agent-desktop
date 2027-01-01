#!/bin/bash
# 发行版的几步，工作流和人用的是同一份。结果在 dist/。
#   packaging/release.sh version [标签]   Cargo.toml 里的版本；写了标签就核对它是 v<版本>
#   packaging/release.sh test             在 Ubuntu 26.04 的容器里运行全部测试
#   packaging/release.sh build            在 Ubuntu 22.04 的容器里编译，glibc 2.35 以上的系统都能运行
#   packaging/release.sh pack             做 deb、rpm、Arch 的包、AppImage 和 SHA256SUMS
#   packaging/release.sh try [哪一种…]    在一次性的容器里安装、运行、截图、卸载，见 packaging/try.sh
#   packaging/release.sh draft <标签>     在 GitHub 上建草稿，或者更换草稿里的文件；已经公开的不动
# 要 docker 或者 podman；pack 还要 curl 和 mksquashfs（squashfs-tools，支持 zstd）。容器的其他参数写在 DOCKER_ARGS 里。
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/.."
REPO=miyu-agent/mi-agent-desktop name=mi-agent-desktop
# 下载的工具都固定版本，核对以后才用。
NFPM=https://github.com/goreleaser/nfpm/releases/download/v2.49.2/nfpm_2.49.2_Linux_x86_64.tar.gz
NFPM_SUM=494554fc9105c0bcea5c5e8e6cb9b4ac155ff5b22f27501c9e9e8d8803ca1c15
RUNTIME=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SUM=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
die() { echo "release.sh：$*" >&2; exit 1; }
have() { sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1; }
engine() { command -v docker || command -v podman || die "要有 docker 或者 podman"; }
# inside <镜像的系统> <命令…>：在 packaging/Dockerfile 的环境里，用自己的身份运行。下载的源码和编译结果留在 target/<系统> 里。
inside() {
    local os=$1 e; shift; e=$(engine)
    "$e" build --build-arg BASE="ubuntu:$os" -t "$name-build:$os" - < packaging/Dockerfile >&2
    mkdir -p "target/$os/home"
    "$e" run --rm ${DOCKER_ARGS:-} --user "$(id -u):$(id -g)" -v "$PWD:/src" -v "$PWD/target/$os/home:/home/me" -e HOME=/home/me -e CARGO_HOME="/src/target/$os/cargo" -e CARGO_TARGET_DIR="/src/target/$os" -e CARGO_BUILD_JOBS -e LANG=C.UTF-8 "$name-build:$os" "$@"
}
get() { # get <地址> <校验和> <放在哪里>
    [ -f "$3" ] && echo "$2  $3" | sha256sum -c --quiet 2>/dev/null && return
    mkdir -p "${3%/*}"; curl -sSfL "$1" -o "$3"; echo "$2  $3" | sha256sum -c --quiet || die "$1 的校验和不对"
}
what=${1:-}; [ $# = 0 ] || shift
v=$(have); [[ $v =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "读不出版本"
case $what in
version)
    for at in figures web; do [ "$(sed -n 's/^version = "\(.*\)"$/\1/p' $at/Cargo.toml | head -1)" = "$v" ] || die "$at/Cargo.toml 的版本不是 $v"; done
    [ -z "${1:-}" ] || [ "$1" = "v$v" ] || die "标签是 $1，Cargo.toml 里是 $v"
    echo "$v" ;;
test) inside 26.04 packaging/test.sh ;;
build)
    inside 22.04 packaging/build.sh
    # 用到的 glibc 不比说好的新。
    most=$(objdump -T "target/22.04/x86_64-unknown-linux-gnu/release/$name"{,-figures,-web} | grep -o 'GLIBC_2\.[0-9]*' | sort -uV | tail -1)
    echo "最低要求：$most"; [ "$(printf '%s\n' GLIBC_2.35 "$most" | sort -V | tail -1)" = GLIBC_2.35 ] || die "$most 比 2.35 新" ;;
pack)
    tools=target/tools work=target/pack; rm -rf "$work" dist/"$name"-* dist/SHA256SUMS; mkdir -p "$work" dist
    get "$NFPM" "$NFPM_SUM" $tools/nfpm.tar.gz; tar -xzf $tools/nfpm.tar.gz -C $tools nfpm
    get "$RUNTIME" "$RUNTIME_SUM" $tools/runtime
    SOURCE_DATE_EPOCH=$(git log -1 --format=%ct); export SOURCE_DATE_EPOCH VERSION=$v ROOT=$work/root
    umask 022
    CARGO_TARGET_DIR="$PWD/target/22.04" packaging/install.sh "$ROOT"
    find "$ROOT" -exec touch -hd "@$SOURCE_DATE_EPOCH" {} +
    for kind in deb rpm archlinux; do
        end=$kind; [ $kind != archlinux ] || end=pkg.tar.zst
        $tools/nfpm pkg -f packaging/nfpm.yaml -p $kind -t "dist/$name-$v-x86_64.$end"
        [ "$(stat -c %s "dist/$name-$v-x86_64.$end")" -gt 1000000 ] || die "$kind 包里没有文件"
    done
    # AppImage：一个能运行的文件，后面接着压缩的目录。里面没有系统的库，和其他三种包一样用系统的。
    app=$work/AppDir; cp -a "$ROOT" "$app"; rm "$app/usr/bin/litemiyu-desktop"
    ln -s usr/bin/$name "$app/AppRun"
    cp -a "$app/usr/share/applications/$name.desktop" "$app/usr/share/icons/hicolor/256x256/apps/$name.png" "$app/"
    echo "X-AppImage-Version=$v" >> "$app/$name.desktop"
    ln -s $name.png "$app/.DirIcon"
    mksquashfs "$app" "$work/app.squashfs" -root-owned -noappend -comp zstd -Xcompression-level 19 -b 256K -quiet -no-progress
    cat $tools/runtime "$work/app.squashfs" > "dist/$name-$v-x86_64.AppImage"; chmod +x "dist/$name-$v-x86_64.AppImage"
    (cd dist && sha256sum -- "$name-$v"-* > SHA256SUMS); ls -l dist ;;
try) packaging/try.sh "$v" "$@" ;;
draft)
    tag=${1:?要写标签}; [ "$tag" = "v$v" ] || die "标签是 $tag，Cargo.toml 里是 $v"
    (cd dist && sha256sum -c --quiet --strict SHA256SUMS && [ "$(wc -l < SHA256SUMS)" = 4 ]) || die "dist/ 里的文件不对"
    if said=$(gh release view "$tag" -R "$REPO" --json isDraft --jq .isDraft 2>&1); then
        [ "$said" = true ] || die "$tag 已经公开，不能再改"
        gh release upload "$tag" -R "$REPO" --clobber dist/*
    elif [[ $said == *"release not found"* ]]; then gh release create "$tag" -R "$REPO" --draft --verify-tag --title "$tag" --notes "" dist/*
    else die "查询 $tag 的发布失败：$said"; fi ;;
*) sed -n '2,9s/^# \{0,1\}//p' "$0"; exit 2 ;;
esac
