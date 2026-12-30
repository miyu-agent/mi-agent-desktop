# LiteMiyu 桌面版

[LiteMiyu](https://github.com/Shorin-Linux/yujian) 的图形界面，用清气编写。秒开、轻量、静置时不占用 CPU。

只支持 Linux 的 Wayland 会话。需要先安装 LiteMiyu，并且添加过模型（`litemiyu config`）。

现在能做的：对话、查看每一步、停止、排队、撤回、编辑和重新运行、显示图片、公式和 mermaid 图、切换模型和思考强度、切换预设、附加文件和图片、重新打开以前的会话、置顶、改名、删除、多选、按项目归类。

git、后台命令和子代理的列表、设置界面还没有。界面只有中文。

## 安装

```sh
cd packaging && makepkg -si
```

装好以后，从程序菜单打开“LiteMiyu”，或者运行 `litemiyu-desktop`。它使用已经安装的 `litemiyu`，找不到时再看 `~/.local/bin`。清气要和这个目录放在一起，或者用 `QINGQI=目录` 指定。

## 运行

```sh
cargo build --release
target/release/litemiyu-desktop
```

公式和 mermaid 图由另一个小程序 `figures` 画，需要时才启动，8 秒没有新的就退出。要看到它们，再编译一次，把它放在 `litemiyu-desktop` 旁边：

```sh
cd figures && cargo build --release
```

清气的多行输入框还在分支 `area` 上。合并以前，在 `.cargo/config.toml` 里写它所在的目录：

```toml
[patch."https://github.com/Shorin-Linux/qingqi"]
qingqi = { path = "…/qingqi/crates/ui" }
qingqi-core = { path = "…/qingqi/crates/core" }
```

## 按键

| 按键 | 作用 |
|---|---|
| Enter | 发送。AI 正在回答时先排队 |
| Shift+Enter | 换行 |
| Esc 两次 | 中断回答，排队的消息放回输入框 |
| `/` | 列出命令 |
| Ctrl+N | 新建会话 |
| Ctrl+K | 全部会话，可以搜索 |
| Ctrl+B | 收起或者展开左栏 |
| Ctrl+Home、Ctrl+End | 对话的开头、结尾 |
| Ctrl+Q、Ctrl+W | 退出 |

## 设置

把 [data/settings.conf](data/settings.conf) 复制到 `~/.config/litemiyu-desktop/settings.conf` 再修改，窗口再次得到焦点时生效。`litemiyu-desktop --settings` 输出同样的内容。

## 文件

| 位置 | 内容 |
|---|---|
| `~/.config/litemiyu-desktop/settings.conf` | 设置 |
| `~/.local/state/litemiyu-desktop/state` | 项目、置顶、未读、左栏是否展开 |
| `~/.cache/litemiyu-desktop/litemiyu.log` | LiteMiyu 的错误输出 |

对话由 LiteMiyu 保存，桌面版不另外保存一份。

代码怎么分、为什么这样做，见 [docs/结构.md](docs/结构.md)。
