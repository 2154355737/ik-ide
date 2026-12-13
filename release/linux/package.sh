#!/usr/bin/env bash
# Native Rust packages: an AppImage with bundled libraries, and a system-managed deb.
set -euo pipefail
target="${1:?a Rust target triple is required}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
source release/linux/target.sh
source release/linux/baseline.env
version="$(node release/common/version.mjs)"
deb_version="${version//-/~}"
release="$root/target/$target/release"
bundle="$release/bundle"
tools="$root/target/release-tools"
stem="ik-ide-$version-$platform"
workdir="$(mktemp -d)"
trap 'rm -rf "$workdir"' EXIT
appdir="$workdir/ik-ide.AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/icons/hicolor/256x256/apps"
install -m755 "$release/ik-ide" "$release/ik-ide-pty" "$appdir/usr/bin/"
install -m644 "$bundle/icons/ik-ide.png" "$appdir/usr/share/icons/hicolor/256x256/apps/ik-ide.png"
install -m644 release/linux/ik-ide.desktop "$appdir/usr/share/applications/ik-ide.desktop"
desktop-file-validate "$appdir/usr/share/applications/ik-ide.desktop"

# Keep the deb independent of AppImage's patched RPATHs and bundled libraries.
deb="$workdir/deb"
mkdir -p "$deb/DEBIAN" "$deb/usr/share/doc/ik-ide" "$bundle/deb" "$bundle/appimage"
cp -a "$appdir/usr" "$deb/"
# File manager context menus and the ik-ide:// link handler belong to the installed package only: the
# AppImage installs nothing.
install -m644 release/linux/ik-ide-url-handler.desktop "$deb/usr/share/applications/"
# The .winc-project type; the shared-mime-info trigger updates the database.
install -Dm644 release/linux/ik-ide.xml "$deb/usr/share/mime/packages/ik-ide.xml"
install -Dm644 crates/winc-app/assets/file-icons/project.svg \
  "$deb/usr/share/icons/hicolor/scalable/mimetypes/application-x-ik-ide-project.svg"
desktop-file-validate "$deb/usr/share/applications/ik-ide-url-handler.desktop"
install -Dm644 release/linux/file-manager/ik-ide-open-file.desktop release/linux/file-manager/ik-ide-open-folder.desktop \
  -t "$deb/usr/share/kio/servicemenus"
install -Dm644 release/linux/file-manager/*.nemo_action -t "$deb/usr/share/nemo/actions"
install -Dm644 LICENSE NOTICE -t "$appdir/usr/share/doc/ik-ide/"
install -m644 LICENSE NOTICE "$deb/usr/share/doc/ik-ide/"
cat > "$deb/DEBIAN/control" <<EOF
Package: ik-ide
Version: $deb_version
Section: editors
Priority: optional
Architecture: $deb_arch
Maintainer: Ki <2154355737@qq.com>
Depends: libc6 (>= $GLIBC_FLOOR), libgcc-s1, fontconfig, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0
Recommends: fonts-dejavu-core, poppler-utils
Description: A lighter, faster desktop code editor
 A native Rust editor with its own rendering engine, Git integration and terminal.
EOF
dpkg-deb --root-owner-group --build "$deb" "$bundle/deb/$stem.deb"

APPIMAGE_EXTRACT_AND_RUN=1 "$tools/linuxdeploy.AppImage" --appimage-extract-and-run \
  --appdir "$appdir" --executable "$appdir/usr/bin/ik-ide" --executable "$appdir/usr/bin/ik-ide-pty" \
  --desktop-file "$appdir/usr/share/applications/ik-ide.desktop" \
  --icon-file "$appdir/usr/share/icons/hicolor/256x256/apps/ik-ide.png" \
  --exclude-library 'libwayland-*' 2>&1 | tee "${LINUXDEPLOY_DEBUG_LOG:-$workdir/linuxdeploy.log}"
rm -f "$appdir/AppRun"
install -m755 release/linux/AppRun "$appdir/AppRun"
# The architecture of the AppImage is named rather than inferred from the files in the AppDir.
ARCH="$machine" APPIMAGE_EXTRACT_AND_RUN=1 "$tools/appimagetool.AppImage" --appimage-extract-and-run \
  --runtime-file "$tools/runtime" "$appdir" "$bundle/appimage/$stem.AppImage"
