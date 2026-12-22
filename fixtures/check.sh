#!/usr/bin/env bash
# Card P0-06: the baseline files exist and have the shape later steps rely on
set -euo pipefail
cd "$(dirname "$0")"
for f in perf/mac-primary.json perf/README.md data/v1.0/dev/settings.json data/README.md src-e2e-baseline.md; do
  [ -s "$f" ] || { echo "missing: $f"; exit 1; }
done
python3 - <<'PY'
import json, re, sys
json.load(open("perf/mac-primary.json"))
store = json.load(open("data/v1.0/dev/settings.json"))
# ARCHITECTURE §13: the key holds a JSON string, not an object
assert isinstance(store, dict) and isinstance(store.get("settings.json"), str), "settings.json is not a JSON string"
json.loads(store["settings.json"])
cases = re.findall(r"^\| \[F-[A-Z]+-\d+\]", open("src-e2e-baseline.md").read(), re.M)
if len(cases) != 185:
    sys.exit(f"baseline lists {len(cases)} cases, not 185")
PY
echo "fixtures: OK"
