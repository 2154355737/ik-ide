# 检查、测试与自动发布

本仓库独立维护，不同步、不合并、不向原项目推送。`LICENSE`、`NOTICE` 和源代码中的原作者署名保留。

## 自动流程

1. 推送到 `main` 或提交 PR 时，自动检查格式、版本、发行说明、Clippy 和文档，并在 Windows、macOS、Linux 上运行整个 workspace 的测试。
2. `main` 的同一提交通过检查和三平台测试后，`Ik · 自动发布` 读取 `VERSION`，创建 `v<版本>` 标签并显式启动 `Ik · Release`。
3. 发布流程再次执行质量门禁，构建并验证六种目标的安装包与远程服务器，汇总 SHA-256 校验和。
4. 所有产物齐全后自动上传草稿、更新独立的签名更新通道，并公开正式发行版，无需人工发布草稿。

发布过的版本不会被覆盖。日常提交不必改版本；准备新版本时，同步修改 `VERSION`、Cargo 版本和 `release/notes/{zh-cn,en}.md`。使用 `node release/common/version.mjs --check` 检查一致性。已有标签指向不同提交且尚未发布时会拒绝继续，避免悄悄移动标签。

可以在 Actions 中选择已有版本标签手动运行 `Ik · Release`，重试失败的发布。普通 PR 不会获得签名密钥，也不会创建标签或发行版。自动入口仅接受本仓库 `main` 的 push 检查结果，并核对提交 SHA；不同提交的成功记录不能混用。

## 仓库设置

| 设置 | 内容 |
| --- | --- |
| 仓库变量 `IK_IDE_RELEASES_ENABLED` | `true` |
| 仓库变量 `IK_IDE_UPDATE_BASE_URL` | `https://github.com/<owner>/<repo>/releases` |
| `release` 环境 Secret `IK_IDE_UPDATE_PRIVATE_KEY` | 本项目独立生成的 32 字节 Ed25519 seed，以 Base64 保存 |

可复用的打包工作流必须显式声明并接收密钥；仅在环境中配置而不由调用方传递会得到空值。当前仓库同时配置同一更新密钥的仓库 Secret，调用方仅传递各平台所需密钥，环境同名密钥优先。所有打包任务仅接受版本标签。

`release` 环境仅允许 `v*` 标签部署，不配置人工审核才能实现全自动发布。密钥不进入仓库、构建产物或日志，跨版本必须保持稳定；更换密钥需要另外设计已安装客户端的信任迁移。

没有 Apple 或 Windows 商业签名凭据时，macOS 使用 ad-hoc 签名，Windows 安装包无 Authenticode 签名；系统可能提示来源未知。这不等同于签名更新失效：各平台更新包与更新清单仍使用独立 Ed25519 密钥签名。

可选的 `release` 环境 Secrets：

- Apple 本地签名：`APPLE_CERTIFICATE`、`APPLE_CERTIFICATE_PASSWORD`、`APPLE_ID`、`APPLE_PASSWORD`。
- Apple 外部签名服务：`SIGN_AND_NOTARIZE_SCRIPT_URL`、`SIGN_AND_NOTARIZE_BASE_URL`、`SIGN_AND_NOTARIZE_API_TOKEN`、`SIGN_AND_NOTARIZE_HELPER_URL`，必须完整配置。
- Windows 签名：`WINDOWS_CERTIFICATE`、`WINDOWS_CERTIFICATE_PASSWORD`。

不使用原项目的服务地址、证书或签名密钥。公开分发和免登录自动更新需要公开仓库；私有仓库的下载需要 GitHub 访问权限。

## 安装包与更新

| 平台 | 目标 | 产物 |
| --- | --- | --- |
| macOS | Apple silicon、Intel | DMG |
| Linux | x86_64、ARM64 | AppImage、deb、rpm，稳定数字版本另有 Arch 包 |
| Windows | x86_64、ARM64 | NSIS、MSI、便携 ZIP |

所有包附带终端辅助程序。六种远程服务器单独作为 Release 资产发布，SSH 使用时下载并校验 SHA-256。Linux 构建保持 glibc 2.28 基线；macOS 保持 macOS 11 基线。Windows 验证安装、卸载和更新路径；Linux 验证基线与容器安装；macOS 验证架构、最低系统版本和配置的签名。

`updates-stable` 与 `updates-beta` 是自动维护的更新通道 Release，不是人工安装版本，且不会被设为最新正式发行版。通道保存旧版服务器和安装包，先上传新包、最后替换签名 appcast，避免清单指向尚未上传的文件。两个通道相互隔离。

## 文件布局

| 文件 | 用途 |
| --- | --- |
| `.github/workflows/ik-check.yml` | 格式、版本、发布脚本测试、Clippy 与文档 |
| `.github/workflows/ik-test.yml` | 三平台 workspace 测试、Windows ConPTY 与 SSH 冒烟测试 |
| `.github/workflows/ik-auto-release.yml` | 同一提交门禁、创建标签、显式调度发布 |
| `.github/workflows/ik-release.yml` | 测试、六目标构建、验证、自动发布与更新通道 |
| `.github/workflows/ik-release-{prepare,macos,linux,windows}.yml` | 可复用构建任务 |
| `.github/workflows/ik-release-arch-repo.yml` | 可选的 Arch 仓库签名 |
| `release/common/` | 版本、签名、产物清单、校验和、发布与回归测试 |

Arch 仓库签名仍需独立配置 `IK_IDE_ARCH_REPO_ENABLED=true` 及 OpenPGP 密钥、口令、指纹；未配置时不执行。Arch 软件包本身不依赖这项可选设置。

## 本地验证

```text
cargo fmt --all --check
node --test release/common/*.test.mjs
node release/common/version.mjs --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --no-fail-fast
cargo build --locked -p ik-ide -p ik-pty
```

Windows 测试创建临时 Git 仓库，Git 的全局 `core.autocrlf` 应为 `false`；CI 在检出前显式设置。本地也可用临时 `GIT_CONFIG_GLOBAL` 文件隔离配置，而不修改用户的全局设置。
