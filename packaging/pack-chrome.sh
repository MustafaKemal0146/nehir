#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../extension"
key=$(realpath "${1:?Chrome key required}")
test "$(openssl pkey -in "$key" -pubout -outform DER | openssl base64 -A)" = "$(tr -d '[:space:]' < chrome-key.pub.b64)"
profile=$(mktemp -d)
trap 'rm -rf "$profile"' EXIT
"${CHROME_BIN:-chromium}" --user-data-dir="$profile" --no-first-run --pack-extension="$PWD/dist/chrome" --pack-extension-key="$key"
test -s dist/chrome.crx
