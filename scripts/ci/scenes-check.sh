#!/usr/bin/env bash
# Scene check: renders every scene listed in HASHES with the headless renderer and compares the
# sha256 of the fresh render and of the committed png with HASHES (the `scenes` step of
# `cargo xtask verify`). Exits 1 naming every problem.
#
#   SCENES_DIR=<dir> scripts/ci/scenes-check.sh
#
# SCENES_DIR is the directory holding HASHES and `<scene-id>/sauceeq.png`, relative to the
# workspace root. Empty or unset: the directory of the one tracked file `*/scenes/HASHES`.
# SCENES_OUT is where the fresh renders go (default `target/scene-check`); they are kept, so a
# failing run can upload them.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

dir="${SCENES_DIR:-}"
if [ -z "$dir" ]; then
  mapfile -t found < <(git ls-files -- '*scenes/HASHES')
  [ "${#found[@]}" -eq 1 ] || {
    echo "scenes-check: SCENES_DIR is empty and ${#found[@]} tracked scenes/HASHES files were found" >&2
    exit 2
  }
  dir="$(dirname "${found[0]}")"
fi
hashes="$dir/HASHES"
[ -f "$hashes" ] || { echo "scenes-check: no $hashes" >&2; exit 2; }
out="${SCENES_OUT:-target/scene-check}"
rm -rf "$out"
mkdir -p "$out"

features=render
render=(cargo run -p sauceeq-ui --features "$features" --bin render-scenes --)

sha() { sha256sum "$1" | cut -d' ' -f1; }

# HASHES: `<sha256>  <scene-id>` per line, `#` comments and blank lines skipped.
declare -A want=()
ids=()
while IFS= read -r line; do
  line="${line%"${line##*[![:space:]]}"}"
  case "$line" in '' | '#'*) continue ;; esac
  h="${line%%  *}" id="${line#*  }"
  [[ "$h" =~ ^[0-9a-f]{64}$ && -n "$id" && "$id" != *[[:space:]]* ]] || {
    echo "scenes-check: bad HASHES line: $line" >&2
    exit 1
  }
  [ -z "${want[$id]:-}" ] || { echo "scenes-check: duplicate scene id $id" >&2; exit 1; }
  want[$id]="$h"
  ids+=("$id")
done <"$hashes"

# `--list` prints `<id>  <w>x<h> @ <scale>`.
mapfile -t listed < <("${render[@]}" --list | awk '/ @ / && /^[a-z]/ { print $1 }')
[ "${#listed[@]}" -gt 0 ] || { echo "scenes-check: render-scenes --list printed no scenes" >&2; exit 1; }
declare -A is_listed=()
for id in "${listed[@]}"; do is_listed[$id]=1; done

problems=()
render_ids=()
for id in "${ids[@]}"; do
  if [ -n "${is_listed[$id]:-}" ]; then render_ids+=("$id"); else problems+=("$id in HASHES but not in the renderer's list"); fi
done
for id in "${listed[@]}"; do
  [ -n "${want[$id]:-}" ] || problems+=("$id has no HASHES line")
done

if [ "${#render_ids[@]}" -gt 0 ] && ! "${render[@]}" --out-dir "$out" "${render_ids[@]}"; then
  problems=("render-scenes failed" "${problems[@]}")
fi

for id in "${render_ids[@]}"; do
  for kind in rendered committed; do
    if [ "$kind" = rendered ]; then f="$out/$id/sauceeq.png"; else f="$dir/$id/sauceeq.png"; fi
    if [ ! -f "$f" ]; then
      problems+=("$id: $kind png missing")
    elif got="$(sha "$f")" && [ "$got" != "${want[$id]}" ]; then
      problems+=("$id: $kind ${got:0:12} != HASHES ${want[$id]:0:12}")
    fi
  done
done

if [ "${#problems[@]}" -gt 0 ]; then
  printf 'scenes-check: %s\n' "${problems[@]}" >&2
  echo "scenes-check: FAIL — ${#problems[@]} problem(s); renders in $out" >&2
  exit 1
fi
echo "scenes-check: pass — ${#render_ids[@]} scenes: rendered + committed png match HASHES"
