<p align="center">
  <img src="data/icons/256.png" width="128" alt="mi agent logo">
</p>

# mi agent

简体中文 | [English](README.en.md)

[mi](https://github.com/miyu-agent/mi) 的原生桌面端程序，用 Rust 编写，秒开、极速、低占用。支持 LaTeX、Mermaid、链接卡片、上下文明细、Git 和浏览器。

![对话，里面有公式、Mermaid 图和表格](data/screenshots/main.webp)

| Git | Diff | 上下文明细 |
|:-:|:-:|:-:|
| ![Git](data/screenshots/git.webp) | ![Diff](data/screenshots/diff.webp) | ![上下文明细](data/screenshots/context.webp) |
| **浏览器** | **链接卡片** | **浅色** |
| ![浏览器](data/screenshots/browser.webp) | ![链接卡片](data/screenshots/cards.webp) | ![浅色](data/screenshots/light.webp) |

怎样使用和设置，见 [使用说明](docs/使用.md)。

## 如何安装

只支持 Linux 的 Wayland 会话，处理器为 x86_64。需要先安装 mi：

```bash
curl -fsSL https://shorin.xyz/misetup | sh
```

然后选择一种方式安装 mi agent。除了 AUR，其他的都从[发行版页面](https://github.com/miyu-agent/mi-agent-desktop/releases/latest)下载。

**Arch Linux**，从 AUR 安装：

```bash
yay -S mi-agent-desktop
```

**Debian 12、Ubuntu 22.04 或更高版本**，下载 `.deb`：

```bash
sudo apt install ./mi-agent-desktop-*-x86_64.deb
```

**Fedora**，下载 `.rpm`：

```bash
sudo dnf install ./mi-agent-desktop-*-x86_64.rpm
```

**openSUSE Tumbleweed**，下载 `.rpm`：

```bash
sudo zypper install --allow-unsigned-rpm ./mi-agent-desktop-*-x86_64.rpm
```

**其他发行版**，下载 `.AppImage`，需要 glibc 2.35 或更高版本：

```bash
chmod +x mi-agent-desktop-*-x86_64.AppImage
./mi-agent-desktop-*-x86_64.AppImage
```

> 如果 AppImage 提示缺少 FUSE，请安装 `fuse3`，或者在命令后面加上 `--appimage-extract-and-run`。

安装以后从程序菜单打开 `mi agent`，或者运行 `mi-agent-desktop`。

## 赞助

如果这个项目帮到了你，欢迎请我喝杯咖啡 ☕ 你的支持会让它持续更新下去。

<img src="https://raw.githubusercontent.com/SHORiN-KiWATA/.github/main/images/wechat.jpg" width="200" alt="微信赞赏码"> <img src="https://raw.githubusercontent.com/SHORiN-KiWATA/.github/main/images/alipay.png" width="134" alt="支付宝收款码">

手机上看可以打开 [赞助页](https://github.com/SHORiN-KiWATA/.github/blob/main/SPONSOR.md)，支付宝能直接点链接付款。

## 许可证

[AGPL-3.0-or-later](LICENSE)。第三方内容的许可证见 [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt)。
