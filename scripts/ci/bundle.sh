#!/usr/bin/env bash
# Builds the release plug-in bundles into target/bundled/: SauceEQ.clap and SauceEQ.vst3.
#
#   scripts/ci/bundle.sh linux-x86_64 | windows-x86_64 | macos-universal
#
# macos-universal uses the bundler's own `bundle-universal` command: it builds
# x86_64-apple-darwin and aarch64-apple-darwin and joins the two libraries with `lipo`.
set -euo pipefail

platform="${1:?usage: $0 linux-x86_64 | windows-x86_64 | macos-universal}"
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

case "$platform" in
  linux-x86_64 | windows-x86_64)
    cargo xtask bundle sauceeq-plugin --release
    ;;
  macos-universal)
    rustup target add x86_64-apple-darwin aarch64-apple-darwin
    cargo xtask bundle-universal sauceeq-plugin --release
    ;;
  *)
    echo "bundle: unknown platform '$platform'" >&2
    exit 2
    ;;
esac

for b in SauceEQ.clap SauceEQ.vst3; do
  [ -e "target/bundled/$b" ] || { echo "bundle: target/bundled/$b was not made" >&2; exit 1; }
done
if [ "$platform" = macos-universal ]; then
  # Both slices must be in the plug-in binaries.
  for bin in target/bundled/SauceEQ.clap/Contents/MacOS/SauceEQ \
    target/bundled/SauceEQ.vst3/Contents/MacOS/SauceEQ; do
    archs="$(lipo -archs "$bin")"
    echo "bundle: $bin: $archs"
    [[ "$archs" == *x86_64* && "$archs" == *arm64* ]] || { echo "bundle: $bin is not universal" >&2; exit 1; }
  done
fi
echo "bundle: $platform done"
ls -la target/bundled
