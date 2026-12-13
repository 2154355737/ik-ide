<p align="center">
  <img src="./crates/ik-app/assets/icon.svg" alt="ik-ide" width="128" />
</p>

<h1 align="center">ik-ide</h1>

[简体中文](README.zh-CN.md)

ik-ide is a Rust desktop editor built with winit and [CPUI](https://github.com/DEEIX-AI/cpui) and maintained independently from [Winc](https://github.com/DEEIX-AI/Winc).

- **Maintainer:** Ki · QQ 2154355737
- **Original authors:** Chenyme and DEEIX AI

## Features

| Area | Capabilities |
| --- | --- |
| Editing | Multiple cursors, find and replace, split panes, native input methods, smooth scrolling in gigabyte-sized files, and a Vim mode that also works in previews, the file tree, and Git logs |
| Syntax | Highlighting for common programming, markup, data, and configuration languages, with lightweight go-to-definition and find usages that need no language server |
| Formatting | Whole-file formatting through rustfmt, Prettier, Black, Ruff, gofmt, and other external tools |
| Preview | Markdown with math and Mermaid diagrams, images, SVG, PDF and LaTeX (macOS and Windows, and PDF on Linux with poppler-utils), Word documents, and spreadsheets, with the source one click away |
| Git | Side-by-side diffs with word-level highlights, all uncommitted changes in one tab, staging by hunk, committing selected lines, push, a commit graph, and blame |
| Project | A file tree, quick open, and project search that follows `.gitignore`, in the sidebar or a dialog, with results as a list or a tree |
| Terminal | An integrated terminal with split panes and tab groups that loads project Python environments automatically; save run configurations in `.winc/run.json`, or run the current Python or shell script in the terminal |
| Agent | Chat with local Codex in a right-hand editor dock, attach selected code, stream responses, review tool activity, and approve or stop a task |
| Remote | SSH remote: edit, search, format, use Git, and open terminals in folders on Linux, macOS and Windows hosts; on Windows, open folders in WSL distributions |
| Interface | Sixteen built-in light and dark themes, your own themes from JSON files, and a complete interface in English and Simplified Chinese |
| Modules | Git, the terminal, SSH remote, and Agent can be toggled separately; the start page sets up appearance, theme, and language on first launch |
| Updates | Signed in-app updates when an ik-ide release channel is configured, with the release notes shown after each update |

On touchscreens, tap to press buttons and place the caret, double-tap to select a word, swipe to scroll, drag scrollbars and dividers, and hold for 500 ms to open the context menu. On Windows, the title bar and window edges also respond to touch, with the same snapping as the mouse.

Image, SVG, and PDF previews zoom with Ctrl (⌘ on macOS) and the wheel, a pinch, or Ctrl/⌘ with `+`, `-`, and `0`, keeping the point under the pointer in place. Scroll or drag to pan, and double-click to fit the window again.

## Platforms

| Platform | Requirements | Package |
| --- | --- | --- |
| macOS | macOS 11 or later, Apple silicon or Intel | Disk image |
| Linux | x86_64 or ARM64, glibc 2.28 or later, X11 or Wayland | AppImage, deb, rpm, Arch repository |
| Windows | Windows 10 1809 or later, x86_64 or ARM64 | NSIS, MSI, portable ZIP |

Start with the source build below. The upstream download site and packages do not distribute ik-ide. A portable ZIP uses the `data` directory beside `ik-ide.exe`; other builds use a separate user profile.

Existing `.winc/` and `.winc-project` formats are supported. Installers register `ik-ide://`; the command line also accepts old `winc://` links.

## Codex

Install the Codex CLI with `app-server` support and sign in with `codex login`. Enable Agent in Settings → Agent. ik-ide looks for `codex` on `PATH` by default; set the Codex CLI path to use a specific installation the next time Codex starts. Open a local folder, then click Codex in the status bar. The command palette also has **Codex: Toggle Chat** and **Codex: Add Selection to Chat**. Enter sends; Shift+Enter adds a line. While a task is running, Enter or the additional send button queues the message in that chat. Queued messages run in order after completion; choose **Steer now** to send one into the current turn, or remove it. Stop, errors and disconnects pause the queue until an explicit retry. The queue is kept in memory, not across app restarts. The composer’s quick/slash menu also lists configured MCP servers and enabled installed skills; selecting one inserts a reference for the next message. SSH and WSL projects are not supported.

Enable Codex during first-run setup, or open it from the start page, welcome page, or command palette. When disabled, these entries open its settings. Codex submenus in files, folders, tabs, search results, Git diffs and commits, terminals, and Markdown prepare a draft to explain, review, fix, or test the selected content. The Markdown selection toolbar can also add context directly. These actions preserve your draft and wait for you to send it. Context is captured when the menu opens and stays within the current local project and chat. The chat panel requires an open local folder and closes when the folder is closed.

Settings → Agent lists user MCP servers and locally discovered user and workspace skills. Use the MCP form to add, edit, enable, or remove a standard I/O or HTTP server. Toggle a skill, remove its user override, or add a rule by name or `SKILL.md` path without editing TOML. The page also provides model defaults and shortcuts to instructions, command rules, and advanced configuration. ik-ide does not change Codex's configuration precedence, project trust, or per-chat permissions, and does not restart an active server when you edit these settings.

Chat shows command progress and keeps the output and exit code available after the reply. In a new chat with **Full Access** and the Terminal module enabled, Codex can run a command such as `cargo build` in a dedicated ik-ide terminal tab. Ask it to use the IDE terminal. Restricted modes keep using Codex's sandbox; these commands still appear in chat.

**Manage sessions**, next to **New chat**, lists saved Codex sessions for the current folder. Open a session to continue it, or use **Archive** to move it to **Archived**. **Restore** moves it back without deleting the conversation.

Choose a model and permission mode below the input before sending. **Workspace** allows workspace writes and asks before escalation; **Read only** does not allow escalation. Approval cards stay in the conversation, and completed turns fold their operations into an expandable summary. Drag the dock’s left edge to resize, or double-click it to restore the default width. The panel remembers its open state, width, and right-docked or maximized layout when you next open a local project.

## Command Line

```bash
ik-ide .                  # open the current folder
ik-ide -a .               # add the current folder to the current window
ik-ide file.rs:12:5       # open a file at a line and column
ik-ide --wait file        # wait until the tab closes, for example as the Git editor
cargo build 2>&1 | ik-ide -   # read standard input
```

Windows installers and Linux system packages add the command to PATH; portable ZIPs do not. On macOS and AppImage, install the ik-ide command from the command palette.

On macOS the app is launched by the system and does not inherit the environment of your shell. Run `ik-ide --new-instance` to keep it.

## Building from Source

ik-ide builds with Rust 1.99.1; `rust-toolchain.toml` selects the toolchain automatically.

```text
cargo build --locked -p ik-ide -p ik-pty
cargo run --locked -p ik-ide -- --new-instance
```


For versioning, signing configuration and release workflows, see [Releasing ik-ide](release/README.md).

## Development

```bash
cargo xtask test                    # test the crates changed since HEAD on macOS and Linux
cargo xtask test --all              # test the whole workspace on macOS and Linux
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo xtask bench                   # measure startup, memory, and scrolling against budgets
```

On Windows, use `cargo test --workspace --locked --no-fail-fast` to test the whole workspace.

The interface is written in Rust. Windows come from winit, and rendering is done on the CPU by [CPUI](https://github.com/DEEIX-AI/cpui)'s renderer, `cpui-render`. On macOS, frames are written directly to an IOSurface.

The workspace is split into crates by responsibility:

| Crate | Responsibility |
| --- | --- |
| `ik-core` | Text, editing, undo, and diffing, independent of the interface |
| `ik-syntax` | Syntax highlighting: language definitions compiled ahead of time into DFA tables |
| `ik-editor` | Editor logic: documents, file tree, search, Git, and formatting |
| `ik-vim` | Vim mode without the interface: key notation, the command table, parsing, and evaluation |
| `ik-backend` | File system access for local paths and for paths on remote hosts |
| `ik-server` | The server process that runs on a remote host and serves file operations over SSH |
| `ik-watch` | Watches folders on the machine that holds them (WSL distributions, remote hosts) |
| `ik-preview` | Previews for images, SVG, Markdown, PDF, Word documents, and spreadsheets |
| `ik-typeset` | Layout for the Markdown preview |
| `ik-pty` | Terminal emulation and the pseudo-terminal helper process |
| `ik-config` | Configuration and state files |
| `ik-i18n` | Interface strings (Fluent bundles) |
| `ik-version` | The product version, read from the `VERSION` file |
| `ik-app` | The application: windows, events, and views |
| `ik-ide` | The executable's entry point, which only calls into `ik-app` |
| `xtask` | Development automation: tests, benchmarks, and packaging |

## Contributing

Read the [contribution guide](.github/CONTRIBUTING.md) before opening a pull request. For security reports, contact the maintainer privately as described in the [security policy](.github/SECURITY.md).

## License

ik-ide is distributed under [GPL-3.0-or-later](LICENSE). Upstream Winc versions before 0.2.0 were released under Apache License 2.0. See [NOTICE](NOTICE) for the original copyright and third-party notices.
