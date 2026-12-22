#!/usr/bin/env bash
# Card P0-07: every corpus file has an oracle folder (answer or typed error), and a second export is byte-identical.
#   VIEWDOCS_SRC=<v1.0 worktree> bash fixtures/oracle/check.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
: "${VIEWDOCS_SRC:?set VIEWDOCS_SRC to a v1.0 worktree with built packages}"
missing=0
while IFS= read -r f; do
  [ -s "$here/$f/info.json" ] || { echo "no oracle: $f"; missing=1; }
done < <(cd "$here/../corpus" && find . -mindepth 2 -type f ! -name '.*' | sed 's#^\./##')
[ "$missing" = 0 ] || exit 1
# A crash of v1.0 itself (not a typed error) is not an expected answer
if grep -rqE '"error":"(TypeError|RangeError|ReferenceError)"' "$here" --include='*.json'; then echo "untyped error in the oracle"; exit 1; fi
again="$(mktemp -d)"
trap 'rm -rf "$again"' EXIT
(cd "$VIEWDOCS_SRC" && npx vite-node "$here/export.ts" -- "$again" --scenes --units >/dev/null 2>&1)
# The committed folder also holds the exporter itself and this script
diff -r -x .DS_Store -x export.ts -x check.sh -x capture -x README.md "$here" "$again"
echo "oracle: OK ($(find "$again" -type f | wc -l | tr -d ' ') files)"
