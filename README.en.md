<p align="center">
  <img src="data/icons/256.png" width="128" alt="mi agent logo">
</p>

# mi agent

[简体中文](README.md) | English

The native desktop app for [mi](https://github.com/miyu-agent/mi), written in Rust. It opens instantly, is fast and uses few resources. It supports LaTeX, Mermaid, link cards, a detailed view of the context, Git and a browser.

![A conversation with a formula, a Mermaid diagram and a table](data/screenshots/main.webp)

| Git | Diff | Context |
|:-:|:-:|:-:|
| ![Git](data/screenshots/git.webp) | ![Diff](data/screenshots/diff.webp) | ![Context](data/screenshots/context.webp) |
| **Browser** | **Link cards** | **Light theme** |
| ![Browser](data/screenshots/browser.webp) | ![Link cards](data/screenshots/cards.webp) | ![Light theme](data/screenshots/light.webp) |

The [user guide](docs/使用.md) is in Chinese only. The app itself is in English unless your system is set to Chinese.

## Installation

mi agent runs on x86_64 Linux in a Wayland session. Install mi first:

```bash
curl -fsSL https://shorin.xyz/misetup | sh
```

Then install mi agent in one of these ways. Except for the AUR, download the file from the [releases page](https://github.com/miyu-agent/mi-agent-desktop/releases/latest).

**Arch Linux**, from the AUR:

```bash
yay -S mi-agent-desktop
```

**Debian 12, Ubuntu 22.04 or later**, with the `.deb`:

```bash
sudo apt install ./mi-agent-desktop-*-x86_64.deb
```

**Fedora**, with the `.rpm`:

```bash
sudo dnf install ./mi-agent-desktop-*-x86_64.rpm
```

**openSUSE Tumbleweed**, with the `.rpm`:

```bash
sudo zypper install --allow-unsigned-rpm ./mi-agent-desktop-*-x86_64.rpm
```

**Other distributions**, with the `.AppImage`, which needs glibc 2.35 or later:

```bash
chmod +x mi-agent-desktop-*-x86_64.AppImage
./mi-agent-desktop-*-x86_64.AppImage
```

> If the AppImage says that FUSE is missing, install `fuse3`, or add `--appimage-extract-and-run` to the command.

Open `mi agent` from the application menu, or run `mi-agent-desktop`.

## Sponsor

If this project has helped you, you are welcome to buy me a coffee ☕ Your support keeps it going.

<img src="https://raw.githubusercontent.com/SHORiN-KiWATA/.github/main/images/wechat.jpg" width="200" alt="WeChat reward code"> <img src="https://raw.githubusercontent.com/SHORiN-KiWATA/.github/main/images/alipay.png" width="134" alt="Alipay code">

On a phone you can open the [sponsor page](https://github.com/SHORiN-KiWATA/.github/blob/main/SPONSOR.md), where the Alipay link can be tapped.

## License

[AGPL-3.0-or-later](LICENSE). The licenses of third-party content are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
