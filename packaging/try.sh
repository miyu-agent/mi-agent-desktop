#!/bin/bash
# 在一次性的容器里真的安装、运行、卸载：packaging/try.sh <版本> [debian ubuntu fedora opensuse arch appimage-debian appimage-arch]
# 每一种：装上，核对版本、缺的库和辅助程序，在没有屏幕的 labwc（Debian 12 是 sway）里打开窗口并截图，卸载，不留文件。
# 截图和日志在 target/try/<哪一种>/。容器用完删掉，只读地看到 dist/。要联网安装依赖。
set -euo pipefail
cd "$(dirname "$0")/.."
v=${1:?要写版本}; shift
all=(debian ubuntu fedora opensuse arch appimage-debian appimage-arch); [ $# = 0 ] || all=("$@")
engine=$(command -v docker || command -v podman) || { echo "要有 docker 或者 podman" >&2; exit 1; }
mkdir -p target/try
cat > target/try/in.sh <<'IN'
set -eu
die() { echo "没有通过：$*"; exit 1; }
n=mi-agent-desktop f=/dist/$n-$V-x86_64; export DEBIAN_FRONTEND=noninteractive
case $KIND in
debian | appimage-debian | ubuntu)
    # Debian 12 里还没有 labwc。
    wm=labwc; [ "$KIND" = ubuntu ] || wm=sway
    rm -f /etc/dpkg/dpkg.cfg.d/excludes; apt-get update -q
    look() { apt-get install -qy --no-install-recommends $wm grim python3 fonts-noto-cjk "$@"; } ;;
fedora) look() { dnf install -yq labwc xorg-x11-server-Xwayland grim python3 google-noto-sans-cjk-fonts "$@"; } ;;
opensuse)
    # 官方的地址连不上时，OPENSUSE_MIRROR=https://…/tumbleweed/repo/oss 换一个。
    [ -z "$OPENSUSE_MIRROR" ] || { rm -f /etc/zypp/repos.d/* /etc/zypp/services.d/*; zypper -nq addrepo "$OPENSUSE_MIRROR" oss; }
    look() { zypper -nq install --no-recommends findutils labwc xwayland grim python3 google-noto-sans-sc-fonts "$@"; } ;;
arch | appimage-arch) pacman -Syu --noconfirm > /dev/null; look() { pacman -S --noconfirm --needed labwc xorg-xwayland grim python noto-fonts-cjk "$@"; } ;;
esac
case $KIND in
debian | ubuntu) apt-get install -qy "$f.deb"; own() { dpkg -L $n; }; sure() { [ -z "$(dpkg -V $n)" ]; }; del() { apt-get purge -qy $n; } ;;
fedora) dnf install -yq "$f.rpm"; own() { rpm -ql $n; }; sure() { rpm -V $n; }; del() { dnf remove -yq $n; } ;;
opensuse) zypper -nq --no-gpg-checks install --allow-unsigned-rpm "$f.rpm"; own() { rpm -ql $n; }; sure() { rpm -V $n; }; del() { zypper -nq remove $n; } ;;
arch) pacman -U --noconfirm "$f.pkg.tar.zst"; own() { pacman -Qlq $n; }; sure() { pacman -Qkk $n > /dev/null; }; del() { pacman -Rs --noconfirm $n; } ;;
# 图形界面的系统里本来就有的几个库，容器里没有。
appimage-debian) apt-get install -qy --no-install-recommends libwayland-client0 libfontconfig1 libfreetype6 libharfbuzz0b libxkbcommon0 ;;
appimage-arch) pacman -S --noconfirm --needed wayland fontconfig freetype2 harfbuzz libxkbcommon ;;
esac > /out/install.log 2>&1 || { tail -30 /out/install.log; die "装不上"; }
case $KIND in
appimage-*)
    (cd /tmp && "$f.AppImage" --appimage-extract > /dev/null); at=/tmp/squashfs-root/usr
    [ -z "$(find /tmp/squashfs-root -xtype l)" ] || die "有断开的链接"
    # 容器里没有 FUSE，解开以后再运行。
    run() { APPIMAGE_EXTRACT_AND_RUN=1 "$f.AppImage" "$@"; } ;;
*) at=/usr; run() { $n "$@"; }; sure || die "包管理器核对不过"; [ "$(litemiyu-desktop --version)" = "$n $V" ] || die "旧命令不能用" ;;
esac
[ "$(run --version)" = "$n $V" ] || die "版本是 $(run --version)"
for p in bin/$n lib/$n/figures lib/$n/web; do
    miss=$(ldd "$at/$p" | grep 'not found' || true); [ -z "$miss" ] || die "$p 缺 $miss"
done
# 辅助程序真的做一件事：画一个公式和一张图，回答 AI 有哪些工具。
for q in '{"kind":"math","text":"\\frac{a}{b}","ink":"#ffffff","to":"/tmp/f.svg"}' '{"kind":"mermaid","text":"flowchart LR\n A-->B","to":"/tmp/m.svg"}'; do
    said=$(echo "$q" | "$at/lib/$n/figures"); case $said in *error*) die "figures：$said" ;; esac
done
grep -q '<svg' /tmp/f.svg && grep -q '<svg' /tmp/m.svg || die "figures 没有画出来"
echo '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}' | "$at/lib/$n/web" mcp /nowhere | grep -q '"tools"' || die "web 没有回答"
look > /out/look.log 2>&1 || { tail -30 /out/look.log; die "装不上 $wm"; }
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 LANG=C.UTF-8 LANGUAGE=zh_CN LC_MESSAGES=
mkdir -p $HOME/.config/labwc /tmp/run; chmod 700 /tmp/run
echo '<labwc_config><windowRules><windowRule identifier="mi-agent-desktop" serverDecoration="no"><action name="Maximize"/></windowRule></windowRules></labwc_config>' > $HOME/.config/labwc/rc.xml
# 装好的带着容器里没有的权限，不能直接运行，复制的没有。
wm=${wm:-labwc}; cp "$(command -v $wm)" /tmp/$wm
mkdir -p $HOME/.config/sway; printf 'default_border none\noutput * bg #405060 solid_color\n' > $HOME/.config/sway/config
# sway 不肯由 root 运行，主机上有 Nvidia 驱动时也要另外说明。
as=(/tmp/$wm); [ $wm != sway ] || { chown -R 1000:1000 $HOME /tmp/run; as=(setpriv --reuid 1000 --regid 1000 --clear-groups /tmp/sway --unsupported-gpu); }
"${as[@]}" > /out/$wm.log 2>&1 & lab=$!
for i in $(seq 50); do s=$(ls /tmp/run | grep -m1 '^wayland-[0-9]$') && break; sleep .1; done
export WAYLAND_DISPLAY=$s; sleep .5
grim /out/empty.png
case $KIND in appimage-*) APPIMAGE_EXTRACT_AND_RUN=1 "$f.AppImage" > /out/said.log 2>&1 & ;; *) $n > /out/said.log 2>&1 & ;; esac; p=$!
sleep 5; kill -0 $p || { cat /out/said.log; die "窗口没有留着"; }
grim /out/window.png; kill $p; wait $p 2> /dev/null || true; kill $lab; wait $lab 2> /dev/null || true
[ "$(sha256sum < /out/empty.png)" != "$(sha256sum < /out/window.png)" ] || die "没有画出窗口"
case $KIND in appimage-*) ;; *)
    del > /out/remove.log 2>&1 || { cat /out/remove.log; die "卸载不了"; }
    left=$(find /usr /etc -name '*mi-agent-desktop*' -o -name 'litemiyu-desktop*'); [ -z "$left" ] || die "没有卸载干净：$left" ;;
esac
. /etc/os-release; echo "$KIND：通过（$PRETTY_NAME，$(ldd --version | sed -n '1s/.* //p')）"
IN
one() {
    local out=$PWD/target/try/$1; rm -rf "$out"; mkdir -p "$out"
    "$engine" run --rm ${DOCKER_ARGS:-} -v "$PWD/dist:/dist:ro" -v "$PWD/target/try/in.sh:/in.sh:ro" -v "$out:/out" -e KIND="$1" -e V="$v" -e OPENSUSE_MIRROR="${OPENSUSE_MIRROR:-}" "$2" bash -c "bash /in.sh; r=\$?; chown -R $(id -u):$(id -g) /out; exit \$r"
}
bad=0
for kind in "${all[@]}"; do
    case $kind in
    debian | appimage-debian) image=debian:12 ;; ubuntu) image=ubuntu:24.04 ;; fedora) image=fedora:latest ;;
    opensuse) image=opensuse/tumbleweed:latest ;; arch | appimage-arch) image=archlinux:latest ;; *) echo "不认识 $kind" >&2; exit 2 ;;
    esac
    one $kind $image || { echo "$kind：没有通过" >&2; bad=1; }
done
exit $bad
