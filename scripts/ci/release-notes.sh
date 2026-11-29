#!/usr/bin/env bash
# Prints a release's notes: the tag's section of CHANGELOG.md, then the platform notes
# (scripts/ci/platform-notes.md). Fails when the section is missing or empty.
#
#   scripts/ci/release-notes.sh v0.1.0-alpha [CHANGELOG.md]   # section `## [0.1.0-alpha] …`
set -euo pipefail

tag="${1:?usage: $0 <tag> [changelog]}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
changelog="${2:-$here/../../CHANGELOG.md}"
version="${tag#v}"
[ -f "$changelog" ] || { echo "release-notes: no $changelog" >&2; exit 1; }

# The lines after `## [<version>]` up to the next `## ` heading, without link reference lines
# (`[x]: url`) and HTML comments; leading and trailing blank lines dropped.
section="$(awk -v want="## [$version]" '
  index($0, "## ") == 1 { if (inside) exit; if (index($0, want) == 1) { inside = 1; found = 1; next } }
  inside && !/^\[[^]]+\]: / && !/^<!--.*-->$/ { print }
  END { if (!found) exit 3 }
' "$changelog")" || {
  rc=$?
  if [ "$rc" -eq 3 ]; then
    echo "release-notes: $changelog has no section '## [$version]' for tag $tag" >&2
  else
    echo "release-notes: reading $changelog failed ($rc)" >&2
  fi
  exit 1
}
section="$(sed -e '/./,$!d' <<<"$section")" # leading blank lines
section="$(printf '%s' "$section")"          # trailing blank lines (command substitution)
if ! grep -q '[^[:space:]]' <<<"$section"; then
  echo "release-notes: the section '## [$version]' of $changelog is empty" >&2
  exit 1
fi
# A section of headings alone (`### Added` with nothing under it) is empty too.
if ! grep -v '^#' <<<"$section" | grep -q '[^[:space:]]'; then
  echo "release-notes: the section '## [$version]' of $changelog has headings but no entries" >&2
  exit 1
fi

printf '%s\n\n' "$section"
sed "s/<version>/$tag/g" "$here/platform-notes.md"
