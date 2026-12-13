# Contributing to ik-ide

## 合并与自动化权限

- 欢迎提交 Issue 和 PR；`main` 仅由仓库所有者 `@2154355737` 通过 PR 合并，不接受直接推送、强制推送或删除。
- 外部 PR 需要代码所有者审查；新提交会使旧批准失效，讨论必须解决。所有者自己的 PR 可使用仅限 PR 的审查例外，但不能绕过三平台检查和测试。
- 不启用自动合并，不向机器人或 GitHub App 授予分支规则绕过权限；Actions 不得批准 PR，所有外部贡献者的工作流须经维护者批准后运行。
- 机器人可以提出建议，但不能代替代码所有者的人工审批。合并采用 squash，请使用中文标题和提交说明。

### CodeRabbit 审查

仓库通过 `.coderabbit.yaml` 配置 CodeRabbit：使用简体中文审查非草稿 PR，并跟进后续提交。关闭机器人自动批准、自动改代码和合并后操作；上下文限于本仓库。需要重审时，在 PR 中评论 `@coderabbitai review`；聊天需显式提及机器人。

首次接入需要仓库所有者在 GitHub 安装 `coderabbitai` App，仅选择 `ik-ide`，并在 CodeRabbit 确认本仓库启用。配置文件本身不等于已安装。保留现有人工审查、七项 CI 和主分支权限，不将机器人加入规则绕过名单。机器人审查暂为辅助检查，未在真实 PR 验证前不加入必需检查，以免锁死合并。

Thank you for helping improve ik-ide. This guide explains how to propose a change and what a pull
request needs before it can be merged.

## Before You Start

- Search the existing issues and pull requests first.
- Every pull request resolves an issue. If there is none yet, open one first; for a larger change,
  such as a new feature, a new module, or a change to the rendering pipeline, discuss it there
  before writing code.
- Report security problems privately as described in [SECURITY.md](SECURITY.md), not in a public
  issue.

## Issues

Use this repository's issue forms. Include the ik-ide version from Settings → About and clear
steps to reproduce the behavior.

## Branches

Start a topic branch from `main` and open pull requests against `main`.

## Setting Up

ik-ide builds with Rust 1.99.1; `rust-toolchain.toml` selects the toolchain and installs rustfmt and
clippy.

```bash
cargo run --release                 # build and run
cargo xtask test                    # test the crates changed since HEAD on macOS and Linux
```

## Before Opening a Pull Request

CI checks formatting and runs clippy, the tests, and the documentation build on macOS, Linux, and
Windows for every pull request that changes code. Run the same checks locally first; all of them
must pass without warnings:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo xtask test --all              # macOS and Linux
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

On Windows, run the workspace tests with the command used by CI.

```powershell
cargo test --workspace --locked --no-fail-fast
```

If your change can affect startup time, memory use, or scrolling, also run `cargo xtask bench` and
include the results in the pull request.

## Guidelines

- Keep each pull request focused on one change. Do not mix in unrelated refactoring or formatting.
- Run `cargo fmt` before committing. `rustfmt.toml` holds the settings, and CI rejects code that
  is not formatted.
- Add tests for fixed bugs and new behavior. Tests check behavior, not appearance: show visual
  changes with before and after screenshots in the pull request rather than tests for colors,
  animations, or layout details.
- Follow the structure of the surrounding code: put logic in the crate that owns it (see the crate
  table in the [README](../README.md)), and keep platform-specific code behind the existing platform
  modules.
- Avoid new dependencies unless they are clearly needed. ik-ide keeps its binary small and its startup
  fast, so every dependency is weighed against that.
- Interface strings live in the Fluent bundles of `ik-i18n`. Add new strings in both English
  (`en-US`) and Simplified Chinese (`zh-CN`).
- Write comments in a formal, neutral style, wrapped at 100 columns. Describe what the code does and
  why, not how it changed over time.

## Commit Messages

Write every commit subject, and every pull request title, in the form `type: subject`:

- `type` is one of `build`, `chore`, `ci`, `docs`, `feat`, `fix`, `perf`, `refactor`, `revert`,
  `style`, or `test`, in lowercase, followed by a colon and one space. There is no scope in
  parentheses.
- `subject` describes the change in the imperative mood, in printable ASCII: English letters,
  digits, spaces, and ASCII punctuation such as `,` `.` `;` `(` `)` `"`. Non-ASCII characters,
  such as CJK text, full-width punctuation, or emoji, are rejected.
- The body, if any, is free-form. Explain why the change is needed, and wrap it at 72 columns.

Examples:

- `feat: add a minimap to the editor`
- `fix: keep the cursor column after undo`
- `perf: reuse glyph caches across frames, halving redraw time`
- `docs: explain the release workflow`

Use the same format for the pull request title. PRs target `main` and must pass CI.

## License

Contributions are licensed under the [GNU General Public License, version 3 or later](../LICENSE).
