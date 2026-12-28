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
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/SOURCES"
cp -a dist/deb-stage/{usr,etc} "$work/SOURCES/"
rpmbuild -bb --define "_topdir $work" --define "nehir_version $version" packaging/nehir.spec
cp "$work"/RPMS/*/nehir-*.rpm dist/
