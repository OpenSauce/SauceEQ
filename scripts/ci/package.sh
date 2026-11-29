#!/usr/bin/env bash
# Packs target/bundled/SauceEQ.clap + SauceEQ.vst3 (with LICENSE and CHANGELOG.md) into one release
# archive under dist/, and writes its sha256 beside it (`sha256sum -c` format).
#
#   scripts/ci/package.sh <tag> linux-x86_64     # dist/SauceEQ-<tag>-linux-x86_64.tar.gz
#   scripts/ci/package.sh <tag> windows-x86_64   # dist/SauceEQ-<tag>-windows-x86_64.zip
#   scripts/ci/package.sh <tag> macos-universal  # dist/SauceEQ-<tag>-macos-universal.zip
set -euo pipefail

tag="${1:?usage: $0 <tag> <platform>}"
platform="${2:?usage: $0 <tag> <platform>}"
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

name="SauceEQ-$tag-$platform"
stage="dist/stage/$name"
rm -rf "dist/stage"
mkdir -p "$stage"
for b in SauceEQ.clap SauceEQ.vst3; do
  [ -e "target/bundled/$b" ] || { echo "package: target/bundled/$b missing — run scripts/ci/bundle.sh" >&2; exit 1; }
  cp -R "target/bundled/$b" "$stage/"
done
cp LICENSE CHANGELOG.md "$stage/"

case "$platform" in
  linux-x86_64)
    archive="$name.tar.gz"
    tar -C dist/stage -czf "dist/$archive" "$name"
    ;;
  windows-x86_64)
    archive="$name.zip"
    (cd dist/stage && 7z a -tzip -bso0 "../$archive" "$name")
    ;;
  macos-universal)
    archive="$name.zip"
    # ditto keeps the bundles' symlinks and modes, as Finder's own "Compress" does.
    (cd dist/stage && ditto -c -k --sequesterRsrc --keepParent "$name" "../$archive")
    ;;
  *)
    echo "package: unknown platform '$platform'" >&2
    exit 2
    ;;
esac
rm -rf dist/stage

if command -v sha256sum >/dev/null; then
  (cd dist && sha256sum "$archive" >"$archive.sha256")
else
  (cd dist && shasum -a 256 "$archive" >"$archive.sha256")
fi
echo "package: dist/$archive"
cat "dist/$archive.sha256"
