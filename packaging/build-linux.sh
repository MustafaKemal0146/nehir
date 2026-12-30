#!/usr/bin/env bash
# Stage the common tree once, then produce the distribution packages.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(awk -F'"' '/^version =/{print $2;exit}' Cargo.toml)
packaging/build-deb.sh "$version"
arch=$(uname -m)
deb=nehir_${version}_$(dpkg --print-architecture).deb
sed -e "s/@VERSION@/$version/g" -e "s/@ARCH@/$arch/g" -e "s/@DEB@/$deb/g" \
    -e "s/@HASH@/$(sha256sum "dist/$deb"|cut -d' ' -f1)/g" packaging/PKGBUILD.in > dist/PKGBUILD
if [[ ${1:-} == --arch-only ]]; then exit 0; fi
# In-app updates of per-user installs (~/.local/opt) replace these files.
if [[ -d extension/dist/chrome ]]; then
  local=$(mktemp -d)
  install -m755 "${REL:-target/release}/nehir" "${REL:-target/release}/nehir-native-host" "${REL:-target/release}/nehir-mcp" "$local/"
  install -m644 assets/nehir-256.png "$local/nehir.png"
  mkdir -p "$local/extension/dist"
  cp -a extension/dist/chrome "$local/extension/dist/"
  tar -C "$local" --owner=0 --group=0 -czf "dist/nehir-${version}-${arch}-local.tar.gz" .
  rm -rf "$local"
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/SOURCES"
cp -a dist/deb-stage/{usr,etc} "$work/SOURCES/"
rpmbuild -bb --define "_topdir $work" --define "nehir_version $version" packaging/nehir.spec
cp "$work"/RPMS/*/nehir-*.rpm dist/
