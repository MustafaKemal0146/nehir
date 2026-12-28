#!/usr/bin/env bash
# A prebuilt application needs only the platform runtime at assembly time.
set -euo pipefail
cd "$(dirname "$0")/.."
arch=$(uname -m)
[[ $arch == x86_64 ]] || { echo "Flatpak: x86_64" >&2; exit 1; }
version=$(awk -F'"' '/^version =/{print $2;exit}' Cargo.toml)
id=org.nehir.app
runtime=org.gnome.Platform
branch=50
mkdir -p dist
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app=$work/app
flatpak build-init "$app" "$id" "$runtime" "$runtime" "$branch"
install -Dm755 "${REL:-target/release}/nehir" "$app/files/bin/nehir"
install -Dm644 LICENSE "$app/files/share/licenses/$id/LICENSE"
# Export portable PNG icons even on runners without an SVG loader.
install -Dm644 assets/nehir.svg "$app/files/share/nehir/nehir.svg"
for s in 16 32 48 96 128 256 512; do
  install -Dm644 "assets/nehir-$s.png" "$app/files/share/icons/hicolor/${s}x${s}/apps/$id.png"
done
install -Dm644 packaging/$id.desktop "$app/files/share/applications/$id.desktop"
sed -i "s/^Icon=nehir$/Icon=$id/" "$app/files/share/applications/$id.desktop"
flatpak build-finish --command=nehir --share=network --share=ipc --socket=wayland --socket=fallback-x11 \
  --device=dri --filesystem=xdg-download --talk-name=org.freedesktop.Notifications "$app"
flatpak build-export "$work/repo" "$app" stable
flatpak build-bundle "$work/repo" "dist/nehir-$version-$arch.flatpak" "$id" stable \
  --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo
