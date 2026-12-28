#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
version="${1:?vX.Y.Z}"
[[ $version =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
key="$PWD/release.pub"
test -s "$key"
base="https://github.com/MustafaKemal0146/nehir/releases/download/$version"
arch=$(uname -m)
if [[ $arch != x86_64 ]]; then
  echo "Bu sürüm yalnızca x86_64 için hazırlandı. Desteklenmeyen mimari: $arch" >&2
  exit 1
fi
. /etc/os-release
family=" ${ID:-} ${ID_LIKE:-} "
if compgen -G '/lib/ld-musl-*.so.1' >/dev/null; then family=musl; fi
case "$family" in
  *" arch "*) file=PKGBUILD; tool=makepkg;;
  *" debian "*|*" ubuntu "*) file="nehir_${version#v}_amd64.deb"; tool=apt;;
  *" opensuse"*|*" suse "*) file="nehir-${version#v}-1.$arch.rpm"; tool=zypper;;
  *" fedora "*|*" rhel "*) file="nehir-${version#v}-1.$arch.rpm"; tool=dnf;;
  *) file="nehir-${version#v}-$arch.flatpak"; tool=flatpak;;
esac
echo "$tool $file"
if [[ ${2:-} == --print-plan ]]; then exit 0; fi
command -v "$tool" >/dev/null || { echo "Önce $tool kurun." >&2; exit 1; }
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir"
for f in sha256sums.txt sha256sums.txt.sig "$file"; do
  curl --proto '=https' --proto-redir '=https' -fLsS "$base/$f" -o "$f"
done
openssl pkeyutl -verify -pubin -inkey "$key" -rawin -in sha256sums.txt -sigfile sha256sums.txt.sig
grep -Fx -- "$(sha256sum "$file")" sha256sums.txt
case $tool in
  apt) sudo apt install "./$file";;
  dnf) sudo dnf install "./$file";;
  zypper) sudo zypper install "./$file";;
  flatpak) flatpak install --user --bundle "./$file";;
  makepkg) grep -Fq "pkgver=${version#v}" PKGBUILD; makepkg -si;;
esac
