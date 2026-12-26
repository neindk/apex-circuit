#!/usr/bin/env bash
# Build a self-contained macOS release archive for the current CPU architecture.
set -euo pipefail

cd "$(dirname "$0")/.."

cargo build --release

ARCH="$(uname -m)"
NAME="apex-circuit-macos-${ARCH}"
OUT="dist/${NAME}"

rm -rf "${OUT}" "dist/${NAME}.zip"
mkdir -p "${OUT}"
cp target/release/asphalt-legend "${OUT}/apex-circuit"
chmod +x "${OUT}/apex-circuit"
cp README.md "${OUT}/README.md"
cp -R licenses "${OUT}/licenses"
cp -R docs "${OUT}/docs"

(
  cd dist
  zip -r -q "${NAME}.zip" "${NAME}"
)

echo "Packaged dist/${NAME}.zip"
