<p align="center">
  <img src="./crates/ik-app/assets/icon.svg" alt="ik-ide" width="128" />
</p>

<h1 align="center">ik-ide</h1>

[English](README.md)

ik-ide 是以 Rust、winit 和 [CPUI](https://github.com/DEEIX-AI/cpui) 构建的桌面编辑器，独立维护自 [Winc](https://github.com/DEEIX-AI/Winc)。

- **维护者：** Ki · QQ 2154355737
- **原作者：** Chenyme 和 DEEIX AI

## 功能

| 方面 | 能力 |
| --- | --- |
| 编辑 | 多光标、查找替换、拆分窗格、系统输入法、GB 级文件中流畅滚动，以及可用于预览、文件树和 Git 日志的 Vim 模式 |
| 语法 | 常见编程语言、标记语言、数据和配置格式的高亮，以及不依赖语言服务器的跳转定义和查找用法 |
| 格式化 | 调用 rustfmt、Prettier、Black、Ruff、gofmt 等外部工具格式化整个文件 |
| 预览 | Markdown（含公式和 Mermaid 图）、图片、SVG、PDF 和 LaTeX（macOS 和 Windows；Linux 上预览 PDF 需安装 poppler-utils）、Word 文档、表格，随时切回源代码 |
| Git | 并排差异（词级高亮）、在一个标签页中查看全部未提交的更改、按块暂存、按行勾选提交、推送、提交图、逐行追溯 |
| 项目 | 文件树、快速打开、遵循 `.gitignore` 的项目搜索，可在侧栏或对话框中使用，结果以列表或树形显示 |
| 终端 | 内置终端，支持拆分窗格和标签页组，自动加载项目内的 Python 虚拟环境；在 `.winc/run.json` 中保存运行配置，或在终端中直接运行当前的 Python、shell 脚本 |
| Agent | 在编辑区右侧与本地 Codex 对话，可附上手动选中的代码，查看实时回复与命令、文件变更，并审批或停止任务 |
| 远程 | SSH 远程：在 Linux、macOS 和 Windows 主机的目录中编辑、搜索、格式化、使用 Git 和终端；Windows 上可打开 WSL 发行版中的目录 |
| 界面 | 十六套内置的浅色和深色主题，支持用 JSON 文件自定义主题，完整的英文和简体中文界面 |
| 模块 | Git、终端、SSH 远程和 Agent 均可单独开关；首次启动时在开始页设置外观、主题和语言 |
| 更新 | 配置 ik-ide 发布通道后可使用签名更新，更新后可在应用内查看更新日志 |

触摸屏上可点按按钮和定位光标、双击选词、滑动滚动、拖动滚动条和分隔条，长按 500 毫秒打开右键菜单。Windows 上的标题栏和窗口边缘也支持触摸操作，吸附效果与鼠标一致。

图片、SVG 和 PDF 预览可按住 Ctrl（macOS 为 ⌘）滚动、双指捏合，或按 Ctrl/⌘ 加 `+`、`-`、`0` 缩放，鼠标所指的位置保持不动。放大后滚动或拖动查看，双击恢复适应窗口。

## 平台

| 平台 | 要求 | 安装包 |
| --- | --- | --- |
| macOS | macOS 11 及以上，Apple 芯片或 Intel | 磁盘映像 |
| Linux | x86_64 或 ARM64，glibc 2.28 及以上，X11 或 Wayland | AppImage、deb、rpm、Arch 软件源 |
| Windows | Windows 10 1809 及以上，x86_64 或 ARM64 | NSIS、MSI、便携 ZIP |

从下文的源代码构建步骤开始。原项目的下载站与软件包不是 ik-ide 的发布渠道。便携 ZIP 会使用 `ik-ide.exe` 旁边的 `data` 目录；其他构建使用独立的用户配置目录。

项目原有的 `.winc/` 和 `.winc-project` 格式保持兼容。系统集成登记 `ik-ide://`，也可以把旧 `winc://` 链接作为命令行参数传给 ik-ide。

## Codex

使用 Codex 时，先安装支持 `app-server` 的 Codex CLI，并用 `codex login` 登录。在「设置 → Agent」启用 Agent。ik-ide 默认从 `PATH` 查找 `codex`；也可以填写 CLI 路径，下次启动 Codex 时使用指定的安装。打开本地文件夹后，点击状态栏的「Codex」打开聊天栏。也可在命令面板使用「Codex：切换聊天栏」或「Codex：将选区添加到聊天」。回车发送，Shift+Enter 换行。任务进行中，回车或额外的发送按钮将消息加入当前会话的队列；任务完成后按顺序发送，也可点击「立即引导」送入当前任务，或移除。停止、出错或断线后队列暂停，需手动重试。队列仅在内存中保留，不跨应用重启恢复。输入框的快捷／斜杠菜单底部还可选择已配置的 MCP 服务器和已启用的本地技能，为下一条消息插入引用。SSH 和 WSL 项目暂不支持。

首次引导页可以启用 Codex；开始页、欢迎页和命令面板提供统一入口，未启用时会打开配置页。文件、目录、标签页、搜索结果、Git 差异／提交、终端以及 Markdown 右键菜单提供 Codex 子菜单，可添加上下文，或预填解释、审查、修复和补测试的草稿。Markdown 选区工具栏也可直接添加选区。所有入口都保留现有草稿，由用户检查后发送；上下文记录菜单打开时的内容，并限制在当前本地项目和会话内。未打开本地文件夹时不能展开聊天栏；关闭文件夹会同时收起聊天栏。

「设置 → Agent」会列出用户 MCP 服务器和本机发现的用户、工作区技能。MCP 支持用表单新增、编辑、移除标准输入输出或 HTTP 服务器，也可直接开关。技能可以开关、移除用户覆盖，或按名称、`SKILL.md` 路径添加规则，不必编辑 TOML。该页仍提供模型默认值及项目指令、命令规则和进阶配置入口。ik-ide 不改变 Codex 的配置优先级、项目可信状态或会话权限，也不会因修改设置而重启正在运行的服务。

聊天中可以查看命令进度，回复结束后仍可展开查看输出和退出码。启用终端模块、新建会话并选择「完全访问」后，可以让 Codex 在 ik-ide 的独立终端标签里执行 `cargo build` 等命令。受限模式仍由 Codex 沙箱执行，命令也会显示在聊天中。

打开「新会话」右侧的「会话管理」，可以继续当前文件夹中已保存的 Codex 会话。对单条会话执行「归档」后，可以在「已归档」中恢复，会话内容不会被删除。

发送前可在输入框下方切换模型和权限。「工作区」允许在工作区内写入，提权时需审批；「只读」不允许提权。审批卡片保留在对话中，每轮结束后可展开操作总结查看详情。拖动聊天栏左侧分隔条调整宽度，双击恢复默认宽度。面板的打开状态、宽度与右侧／最大化布局会自动保存，下次打开本地项目时恢复。

## 命令行

```bash
ik-ide .                  # 打开当前目录
ik-ide -a .               # 将当前目录添加到当前窗口
ik-ide file.rs:12:5       # 打开文件并跳到指定的行和列
ik-ide --wait file        # 等标签页关闭后再退出，例如作为 Git 的编辑器
cargo build 2>&1 | ik-ide -   # 读取标准输入
```

Windows 安装包及 Linux 系统包会添加命令行入口；便携 ZIP 不会。macOS 与 AppImage 可以在命令面板安装 ik-ide 命令。

macOS 上的应用由系统启动，不继承 shell 的环境变量；需要保留时使用 `ik-ide --new-instance`。

## 从源代码构建

需要 Rust 1.99.1，`rust-toolchain.toml` 会自动选用工具链。

```text
cargo build --locked -p ik-ide -p ik-pty
cargo run --locked -p ik-ide -- --new-instance
```


版本同步、签名配置和发布流程见[发布说明](release/README.md)。

## 开发

```bash
cargo xtask test                    # 在 macOS 和 Linux 上只测和 HEAD 相比改动涉及的 crate
cargo xtask test --all              # 在 macOS 和 Linux 上测试整个 workspace
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo xtask bench                   # 测启动、内存、滚动，对照性能预算
```

在 Windows 上，运行 `cargo test --workspace --locked --no-fail-fast` 测试整个 workspace。

界面由 Rust 编写，窗口用 winit，渲染由 [CPUI](https://github.com/DEEIX-AI/cpui) 的渲染层 `cpui-render` 在 CPU 上完成。

代码按 crate 分层：

| crate | 职责 |
| --- | --- |
| `ik-core` | 文本、编辑、撤销、差异等与界面无关的基础 |
| `ik-syntax` | 语法高亮：语言定义在构建前编译成 DFA 查找表 |
| `ik-editor` | 文档、文件树、查找、Git、格式化等编辑器逻辑 |
| `ik-vim` | Vim 模式的无界面部分：按键记法、命令表、命令的解析与求值 |
| `ik-backend` | 文件系统的访问入口，区分本机路径与远端主机上的路径 |
| `ik-server` | 运行在远端主机上的服务进程，经 SSH 为本机执行文件操作 |
| `ik-watch` | 在文件所在的机器上监视目录（WSL 发行版内、远端主机上） |
| `ik-preview` | 图片、SVG、Markdown、PDF、Word 文档、表格预览 |
| `ik-typeset` | Markdown 预览的排版 |
| `ik-pty` | 终端仿真和伪终端的辅助进程 |
| `ik-config` | 配置和状态文件 |
| `ik-i18n` | 界面文案（Fluent 语言包） |
| `ik-version` | 产品版本号，取自 `VERSION` 文件 |
| `ik-app` | 应用本体：窗口、事件、各个界面 |
| `ik-ide` | 可执行文件的入口，只调用 `ik-app` |
| `xtask` | 开发自动化：测试、基准、打包 |

## 参与贡献

欢迎贡献。提交合并请求前请阅读 [贡献指南](.github/CONTRIBUTING.md)。报告安全问题请按 [安全策略](.github/SECURITY.md) 私下联系维护者。

## 许可证

ik-ide 以 [GPL-3.0-or-later](LICENSE) 发布。Winc 原项目在 0.2.0 之前以 Apache License 2.0 发布。原版权及第三方声明见 [NOTICE](NOTICE)。
