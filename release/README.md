# Ik checks and releases

The release workflows are disabled by default. In this repository, set
`IK_IDE_RELEASES_ENABLED=true` and `IK_IDE_UPDATE_BASE_URL` to your own HTTPS update directory.
Use ik-ide signing keys; do not reuse the upstream service or signing credentials.

Changes to `main` run **Ik · Check** and **Ik · Test**; they never create a tag or release.
**Ik · Release** builds from an explicit `v<version>` tag in this repository, runs the tests,
and assembles a draft GitHub Release. Review and publish the draft manually. No workflow pulls
changes from or publishes to the original repository.

## Layout

| Path | Contents |
| --- | --- |
| `.github/workflows/ik-check.yml` | Formatting, version and UTC build metadata, Clippy and docs |
| `.github/workflows/ik-test.yml` | Windows, macOS and Linux workspace tests; Windows ConPTY and SSH smoke tests |
| `.github/workflows/ik-release.yml` | Entry point: validate the tag, test, build six targets, and prepare the draft |
| `.github/workflows/ik-release-arch-repo.yml` | Optionally stages the signed Arch repository after a stable release is published |
| `.github/workflows/ik-release-{prepare,macos,linux,windows}.yml` | Reusable jobs called by `ik-release.yml` |
| `.github/actions/build-setup/` | Shared source check and toolchain setup; pins the release Rust version |
| `release/macos/` | `package.sh` (app, dmg, appcast), `verify.sh`, and Apple signing setup |
| `release/linux/` | `package.sh` (AppImage and deb), the glibc baseline (`baseline.*`), pinned packaging tools, desktop entry and AppRun |
| `release/linux/arch/` | Arch package recipe, repository staging and installer template |
| `release/windows/` | `package.ps1` (NSIS, MSI, portable zip), `sign.ps1`, `verify.ps1`, installer templates |
| `release/common/` | Shared by all platforms: version, build config, update signing, remote servers, asset staging, publication |

## Version and source

`VERSION` is the public label used by About, `ik-ide --version`, Git tags and release assets.
The first label is `0.01`; tools that require a three-part version (Cargo, Windows MSI and macOS
bundle metadata) use its normalized form `0.1.0`.

1. Update `VERSION`, `[workspace.package].version` in `Cargo.toml`, and both files in `release/notes/`.
   Update the local packages in the lockfile with `cargo update --workspace`.
2. Run `node release/common/version.mjs --check` and `cargo test --workspace --locked`.
   Commit the changes and push them to this repository's `main`.
3. Tag the checked commit (for example, `git tag -a v0.01 -m "Ik 0.01"`) and push that tag to this
   repository. To retry manually, use `gh workflow run ik-release.yml --ref v0.01` here.

The workflow rejects the wrong tag or source commit and verifies the tag again before uploading.
It never creates or moves tags itself.

## Signing configuration

Store private values as **Secrets**
of the `release` environment (**Settings → Environments → release**), not as repository Secrets,
Variables or committed files. The environment admits only `v*` tags and needs a maintainer's
approval, so a workflow changed on a branch cannot read the keys. Each release run waits for that
approval before the platform builds start, and the Arch repository run waits again.

| Secrets | Purpose |
| --- | --- |
| `IK_IDE_UPDATE_PRIVATE_KEY` | Required: contents of a current Sparkle exported key file, base64 encoding a 32-byte Ed25519 seed |
| `SIGN_AND_NOTARIZE_SCRIPT_URL`, `SIGN_AND_NOTARIZE_BASE_URL`, `SIGN_AND_NOTARIZE_API_TOKEN`, `SIGN_AND_NOTARIZE_HELPER_URL` | Optional external Apple signing provider; configure all four together |
| `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_ID`, `APPLE_PASSWORD` | Optional local Apple Developer ID provider; certificate is a base64-encoded P12 |
| `WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD` | Optional Windows Authenticode provider; certificate is a base64-encoded PFX |

A complete external signing provider takes priority over local Apple credentials. Partial provider
configuration fails; with no Apple provider, packages are ad-hoc signed. Without a Windows
certificate, installers are unsigned. Updater signatures remain mandatory on every platform.

`IK_IDE_UPDATE_PRIVATE_KEY` is a **Sparkle seed** that signs every update package and appcast. Store
it in the `release` environment; it is never shared with other projects. With the pinned Sparkle
tools, generate a dedicated ik-ide key and export it using
`generate_keys --account com.ki.ik-ide`, followed by
`generate_keys --account com.ki.ik-ide -x <private-key-file>`. Use the exported file's contents as
the Secret; do not commit it. Older 96-byte Sparkle exports are rejected.
Keep this key across releases: an installed application trusts the public key embedded in its build.

The build derives `IK_IDE_UPDATE_PUBLIC_KEY` from that seed and `IK_IDE_UPDATE_CHANNELS` from
`IK_IDE_UPDATE_BASE_URL` and the version. A release build sets `IK_IDE_REPOSITORY` to its own
repository for the About and Releases links.

## Artifacts and updates

| Platform | Release filenames, prefixed with `ik-ide-<version>-` |
| --- | --- |
| macOS Apple silicon | `macos-arm64.dmg` |
| macOS Intel | `macos-x64.dmg` |
| Linux x86_64 | `linux-x64.AppImage`, `linux-x64.deb`, `linux-x64.rpm` |
| Linux ARM64 | `linux-arm64.AppImage`, `linux-arm64.deb`, `linux-arm64.rpm` |
| Windows x86_64 | `windows-x64-setup.exe`, `windows-x64.msi`, `windows-x64-portable.zip` |
| Windows ARM64 | `windows-arm64-setup.exe`, `windows-arm64.msi`, `windows-arm64-portable.zip` |

All packages include the terminal helper. They do not include the remote servers, the programs
ik-ide uploads to an SSH host. The **Remote servers** jobs build them once for every host system, each
build records their sizes and SHA-256 (`IK_IDE_REMOTE_SERVERS`, from `release/common/servers.mjs`),
and they become six release assets of their own, `ik-ide-server-<version>-<system>`
(`Linux-x86_64`, `Linux-aarch64`, `Darwin-arm64`, `Darwin-x86_64`, `Windows-x86_64`,
`Windows-aarch64`). When a host lacks the current server, the app looks for it in its install
location (or `WINC_SERVER_DIR`, for a distribution that packages the servers itself), then in its
cache, and otherwise downloads that one from the update channel and checks it against the record.
macOS containers use the same final app and retain the
macOS 11 minimum. Linux programs are compiled in a manylinux_2_28 image (`release/linux/baseline.sh`),
so they need glibc 2.28 or newer whatever the runner has; `verify-baseline.sh` fails the build when
a program needs a newer one, and the deb declares the same version. Each architecture is compiled
and packaged on a runner of its own kind. The rpm wraps the same binaries in a Fedora container:
rpmbuild derives the glibc requirement, and the window system libraries loaded at run time are
required by soname, so it installs on Fedora 40 or newer, RHEL 8 or newer and openSUSE Tumbleweed;
it is installed into AlmaLinux 8, which has glibc 2.28, as part of the build. Debian and RPM
prerelease versions use `~` so the final release sorts after its betas.
Stable numeric releases also include `ik-ide-<version>-1-x86_64.pkg.tar.zst` and
`ik-ide-<version>-1-aarch64.pkg.tar.zst`, each built from the Linux binaries of its architecture.
Arch Linux ARM has no official container image, so the aarch64 package is built and verified in
one imported from its root filesystem, whose signature is checked against the fingerprint of its
build system key. The Arch packages use pacman for updates.

Each release also has six signed appcasts for the in-app updater: `appcast-macos-arm64.xml`,
`appcast-macos-x86_64.xml`, `appcast-linux.xml` (x86_64), `appcast-linux-arm64.xml`,
`appcast-windows.xml` (x86_64), and `appcast-windows-arm64.xml`. They list the dmg, the
AppImage, and the NSIS and MSI installers, each with its EdDSA signature; the deb, the rpm and the
portable zip are downloads only. Installs that cannot update themselves (deb, rpm, the Arch
package, the portable zip) still read their platform's appcast and only notify: the update button
opens the downloads page, or suggests `pacman -Syu` for the Arch package. `SHA256SUMS` covers the assets assembled before publication.

### Update channel

Serve stable files under `IK_IDE_UPDATE_BASE_URL` and prerelease files under
`IK_IDE_UPDATE_BASE_URL/beta`. Deploy signed appcasts with the assets they list, and retain
`ik-ide-server-<version>-<system>` for installed versions. The workflows create artifacts; they
do not deploy them. The in-app update notes come from `release/notes/en.md` and
`release/notes/zh-cn.md`. Prepend each release with a `## <version> · <date>` heading.

Windows NSIS installations are per-user; MSI installations are per-machine and use the fixed
UpgradeCode `4AB556DF-9EC2-58E4-8D10-96C0971339B4`. Keep the code stable across releases.
The updater uses the `ik-ide-installation` marker to select and verify the correct installer.

### Arch repository

The signing workflow is also opt-in. Set the repository variable `IK_IDE_ARCH_REPO_ENABLED=true`
and add `IK_IDE_ARCH_SIGNING_PRIVATE_KEY`, `IK_IDE_ARCH_SIGNING_PASSPHRASE`, and
`IK_IDE_ARCH_SIGNING_FINGERPRINT` in the release environment,
using an ik-ide-specific OpenPGP key. Deploy the signed archive under
`IK_IDE_UPDATE_BASE_URL/arch`, uploading package files before publishing the indexes and matching
signatures. The generated installer pins the independent URL and signing fingerprint.

## Verification and publication

Before uploading, macOS checks both container contents, architectures, minimum system versions,
signatures and notarization where configured. Linux checks the newest glibc symbol the programs
need, the AppImage for bundled Wayland libraries, inspects the deb, installs the rpm in clean
containers, and installs the stable Arch packages in clean containers. Windows checks
signatures and exercises NSIS/MSI installation and the update launcher using paths containing spaces.

The single publication job requires all six verified target artifacts. It refuses missing,
duplicate or unexpected assets, multiple drafts for the tag, and replacing an already published
Release. Retrying a draft replaces the same expected asset names. Publishing remains a manual
action after reviewing the draft, release notes and checksums.
