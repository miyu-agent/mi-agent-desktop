# LiteMiyu 桌面版

[LiteMiyu](https://github.com/Shorin-Linux/yujian) 的图形界面，用清气编写。秒开、轻量、静置时不占用 CPU。

只支持 Linux 的 Wayland 会话。需要先安装 LiteMiyu，并且添加过模型（`litemiyu config`）。

现在能做的：对话、查看每一步、停止、回答时插话、撤回、编辑和重新运行、显示图片、公式和 mermaid 图、切换模型和思考强度、切换预设、附加文件和图片、重新打开以前的会话、置顶、改名、删除、多选、按项目归类、在右栏里浏览网页。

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

浏览器页也由另一个小程序 `web` 运行，同样再编译一次，把 `litemiyu-desktop-web` 放在 `litemiyu-desktop` 旁边：

```sh
cd web && cargo build --release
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
| Enter | 发送。AI 在思考或回答时立刻停下，带着新消息继续；在运行命令时等命令结束。LiteMiyu 没有这个接口时，等这一轮结束再发送 |
| Shift+Enter、Alt+Enter、Ctrl+J | 换行 |
| Ctrl+Enter | 不等正在运行的命令：中断它，把等待的消息和输入框里的内容合成一条立即发送。其他时候和 Enter 相同 |
| Esc 两次 | 中断回答，等待的消息放回输入框 |
| `/` | 列出命令 |
| Ctrl+R | 查找说过的话 |
| ↑、↓ | 输入框里前一条、后一条说过的话。先是刚清空的内容 |
| Ctrl+C | 复制选中的文字。没有选中时清空输入框 |
| Ctrl+S | 暂存输入框里的内容，再按一次取回 |
| Ctrl+W、Alt+Backspace | 删除一个词。输入框为空时 Ctrl+W 关闭窗口 |
| Ctrl+A、Ctrl+E | 全选，移到末尾 |
| Alt+↑、Alt+↓ | 左栏里的上一个、下一个会话 |
| Ctrl+N | 新建会话 |
| Ctrl+K | 全部会话，可以搜索 |
| Ctrl+B | 收起或者展开左栏 |
| Ctrl+Shift+B | 收起或者展开右栏 |
| Ctrl+Home、Ctrl+End | 对话的开头、结尾 |
| Ctrl+Q | 退出 |

在全部会话页：↑ ↓ 选择，Enter 打开，Home、End 到开头和结尾，PgUp、PgDn 翻页，Tab 换筛选，Delete 删除，Esc 返回。项目页用方向键和 Enter。

## 打开文件

回答和命令里写到的文件，存在就能点。文本、Markdown 和图片在右栏打开，HTML 和网址在右栏的浏览器页打开，PDF 和其他文件用系统的默认程序打开。没有浏览器页时，HTML 和网址也用默认程序打开，右键可以打开所在目录。LiteMiyu 的 `tui.opener` 写了别的程序就用它。能运行的文件不直接打开，只打开它所在的目录。一轮里改动的文件列在回答末尾。

### 这一轮改了什么

LiteMiyu 不报告文件的改动，所以桌面版在一轮开始和结束时各记一次目录里的内容，比较以后得到新建、修改、删除和加减的行数。记录写在 `~/.cache/litemiyu-desktop/turns`，不写进你的仓库，14 天没有用过就清理，清理以后仍然显示行数，看不到差异。

- 仓库以外的目录只在不超过 4000 个文件、64 MB 时记录。
- 被 git 忽略的文件、超过 4 MB 的文件和目录外的文件没有行数，回答或者命令里写到时只列出名字。
- 同一时间别的程序在这个目录里的改动也会算进来。
- 第一条命令在记录完成以前就开始时，这一轮没有行数。

### 分支

输入框下面的分支名在一轮结束、窗口得到焦点和切换会话时更新，`*` 表示有没提交的改动。点它可以切换分支，输入新名字可以新建。没提交的改动按 git 自己的规则带过去，会冲突时不切换。不会自动暂存、丢弃或者强制切换。

## 右栏

“改动”列出没提交的文件，勾选就是暂存，写说明，按“提交”或 Ctrl+Enter 提交已经暂存的内容。暂存以后又改过的文件列出两次。全选时不包括名字像存放密钥的新文件（`.env`、`*.pem` 等），它们的内容也不会交给 AI。“让 AI 写”用当前会话的模型写提交说明，会用模型额度，写完先放在输入框里。推送和放弃改动先确认，从不强制推送；放弃新文件时移到回收站。“提交记录”列出最近 200 个提交，点开看文件和差异。

“上下文”列出上下文里有什么、各占多少，点右下角的数字也能打开。总数由模型报告，各部分是按字数估算的。点一类看里面的每一项，点一项看原文；“原始内容”按发送的顺序列出全部。LiteMiyu 支持 `_litemiyu/session/context` 时列出下一次请求的完整内容，不支持时按对话估算，提示词和工具的说明合成一项。

“后台”列出子代理和后台命令：点子代理在中间打开它的对话，点命令看输出，鼠标移上去可以停止。“文件”显示打开的文件和差异。窗口窄时右栏浮在对话上面，输入框下面的“x 个后台任务”打开它。

## 浏览器页

右栏最后的地球图标。它用你安装的 Chrome 或 Chromium 显示网页，桌面版里没有另装浏览器。两个都没有安装时不显示这一页，不支持 Firefox。需要 `libjpeg-turbo`。

- 地址栏里写网址、`localhost:5173`、文件的完整路径，或者要搜索的内容。用什么搜索在设置里改。
- 你和 AI 用的是同一个浏览器。AI 可以打开网页、读内容、点击、填写和截图，正在做什么写在页面下方，点“停下”它就不能再操作，关闭浏览器再打开也一样，直到你点“让它继续”。密码、验证码和银行卡号的输入框它不能填也读不到，按类型和名称识别，名称不明显的可能认不出。它只能在本机的网页里运行代码。
- 在网页上点右键，选“在消息里引用这里”，可以把点中的部分写进输入框，让 AI 修改。
- 登录、Cookie 和浏览记录保存在单独的目录里，和你平时用的 Chrome 分开，所以网站要重新登录一次。Chrome 不允许别的程序控制平时用的那一份。
- 打开第一个网页时才启动 Chrome，关闭最后一个标签页、在菜单里选“关闭浏览器”，或者关闭窗口，它就退出。切到别的页时不再传画面。
- 同时开着两个桌面版窗口时，只有先打开的那个能用浏览器页。
- 网页要求使用摄像头、麦克风、位置和通知时一律拒绝。日期和颜色的选择框、网页自己的弹出窗口以外的浏览器界面（例如扩展和打印）没有。

| 按键 | 作用 |
|---|---|
| Ctrl+L | 地址栏。Alt+Enter 在新标签页里打开 |
| Ctrl+T、Ctrl+W | 新建、关闭标签页 |
| Ctrl+Tab、Ctrl+Shift+Tab | 下一个、上一个标签页 |
| Alt+←、Alt+→ | 后退、前进 |
| Ctrl+R、F5，Ctrl+Shift+R、Ctrl+F5 | 刷新，不用缓存刷新 |
| Ctrl++、Ctrl+-、Ctrl+0 | 放大、缩小、原始大小 |

这些按键在点过网页或者地址栏以后有效，其他按键交给网页。Ctrl+N、Ctrl+Q 和 Ctrl+Shift+B 始终是窗口的。

## 设置

把 [data/settings.conf](data/settings.conf) 复制到 `~/.config/litemiyu-desktop/settings.conf` 再修改，窗口再次得到焦点时生效。`litemiyu-desktop --settings` 输出同样的内容。

## 文件

| 位置 | 内容 |
|---|---|
| `~/.config/litemiyu-desktop/settings.conf` | 设置 |
| `~/.local/state/litemiyu-desktop/state` | 项目、置顶、未读、左栏是否展开 |
| `~/.local/state/litemiyu-desktop/history.jsonl` | 在桌面版里说过的话，Ctrl+R 用。LiteMiyu 自己的那份只读 |
| `~/.local/state/litemiyu-desktop/turns/` | 每个会话最近 300 轮改动了哪些文件 |
| `~/.cache/litemiyu-desktop/turns/` | 比较改动用的内容，可以随时删除 |
| `~/.local/share/litemiyu-desktop/browser/` | 浏览器页的登录、Cookie 和缓存，由 Chrome 写入。关闭浏览器以后可以删除 |
| `~/.cache/litemiyu-desktop/litemiyu.log` | LiteMiyu 的错误输出 |

对话由 LiteMiyu 保存，桌面版不另外保存一份。

代码怎么分、为什么这样做，见 [docs/结构.md](docs/结构.md)。
