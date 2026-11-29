#!/usr/bin/env bash
# The Ubuntu 22.04 packages the build needs, on top of a bare `ubuntu:22.04` image. Found by
# building in a clean container: `cargo clippy`, `cargo test --workspace`, the scene renders and
# `cargo xtask bundle sauceeq-plugin --release` need nothing beyond a C toolchain, pkg-config, git
# and curl (the window system is loaded at run time, not linked). A GitHub `ubuntu-22.04` runner
# has all of them; the script installs any that are missing, so the same list holds for a container.
#
#   sudo scripts/ci/linux-deps.sh      # root in a container
set -euo pipefail

PACKAGES=(
  build-essential
  ca-certificates
  curl
  git
  pkg-config
)

missing=()
for p in "${PACKAGES[@]}"; do
  dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q 'install ok installed' || missing+=("$p")
done
if [ "${#missing[@]}" -eq 0 ]; then
  echo "linux-deps: all present (${PACKAGES[*]})"
  exit 0
fi
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends "${missing[@]}"
echo "linux-deps: installed ${missing[*]}"
