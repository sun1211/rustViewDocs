# Writes src-e2e-baseline.md: the 185 v1.0 E2E cases of the plan with their result in two runs of `pnpm e2e`
import re, sys
from pathlib import Path
here = Path(__file__).parent
sys.path.insert(0, str(here.parent / "docs/plan/rust-migration/tools"))
import plan
runs = []
for n in (1, 2):
    text = (here.parent / f"target/vd/P0-06/e2e-{n}.log").read_text()
    runs.append({" ".join(m[2].split()): m[1] for m in re.finditer(r"^\s*(ok|fail|FAIL|✗)\s+(.+?) \(\d+ ms\)\s*$", text, re.M)})
rows, unknown = [], 0
for level, path, names, _ in plan.owned():
    if level != "e2e":
        continue
    for title in names:
        # A case is matched by its full title, so two cases sharing an id stay apart
        # A title over several scale factors ("[1, 2]x") runs once per factor: all of them must be there and pass
        lists = re.search(r"\[([\d., ]+)\]", title)
        wanted = [title.replace(lists[0], v.strip()) for v in lists[1].split(",")] if lists else [title]
        found = []
        for r in runs:
            got = [next((r[k] for k in r if k.endswith(w)), "not found") for w in wanted]
            found.append("ok" if all(g == "ok" for g in got) else ", ".join(got))
        unknown += found.count("not found")
        ident = re.match(r"(.*?)(\[F-[A-Z]+-\d+\])\s*(.*)", title)
        ident, rest = (ident[2], ident[1] + ident[3]) if ident else ("(no id)", title)
        rows.append(f"| {ident} | {Path(path).stem} | {rest.replace('|', '/')} | {found[0]} | {found[1]} |")
head = ["# v1.0 E2E baseline", "",
        "`pnpm e2e` twice in the v1.0 worktree (`7ee47e8`) on `mac-primary`, 2026-12-22: `221/221 passed` both times.",
        "Only the 1080×1920 display was connected, so the 1280-wide window of the suite was clamped to 1080.",
        "Regenerate: `python3 fixtures/baseline.py`.", "",
        "| Case | Spec | Title | Run 1 | Run 2 |", "|---|---|---|---|---|"]
(here / "src-e2e-baseline.md").write_text("\n".join(head + rows) + "\n")
print(len(rows), "cases;", unknown, "not found; with id:", sum(not r.startswith("| (no id)") for r in rows))
