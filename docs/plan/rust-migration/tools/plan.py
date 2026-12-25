#!/usr/bin/env python3
"""Deterministic helper of the Rust migration plan (WORKFLOW.md). One small output per need.

  plan.py next                    steps that may start now (dependencies CLOSED), one line each; those this system can run first
  plan.py brief <step>            everything one step needs: design sections, card, $REF path, tests to port, handoffs
  plan.py cases <step> [--titles] the $SRC tests the step must port, with real counts
  plan.py start <step>            status IN-PROGRESS and an empty record results/<step>.md (WORKFLOW S4)
  plan.py set <step> <status>     change the status board: CLOSED <sha> | GAP <line> | IN-PROGRESS | TODO
  plan.py check                   validate board, graph, cards, test ownership, links and size budgets (exit 1 on error)
"""
import functools
import json
import re
import subprocess
import sys
from pathlib import Path

PLAN = Path(__file__).resolve().parent.parent
ROOT = PLAN.parent.parent.parent
SRC = "7ee47e8"  # $SRC pin: main @ v1.0.0
STATES = ("TODO", "IN-PROGRESS", "CLOSED", "GAP")
# Without an owner answer a step gets 2 evaluate rounds (WORKFLOW §1); each "## Owner answer" grants one more
FREE_ROUNDS = 2
# Largest size in bytes of the files a session reads whole; growth past this needs pruning, not a higher limit
BUDGETS = {"RULES.md": 15_000, "WORKFLOW.md": 14_000, "README.md": 13_000, "results/*.md": 12_000}
CARD_PARTS = ("**Implement**", "**Test**", "**Evaluate**")
RECORD = """# {sid} · {title}

## Implement (round 1)
- commits:
- files:
- assumptions:
- questions: none

## Test (round 1)
- ported: unit / e2e (plan.py cases: {cases})
- written:
- run:
- failures and class:

## Evaluate (round 1)
| Item | Criteria | Command | Evidence (verbatim) | Log | Verdict |
|---|---|---|---|---|---|

Red checks:
Full CI:
Verdict:

## Handoff
-
"""
# Largest brief: past this a step is too big, or its Reads name sections it does not need
BRIEF_BUDGET = 26_000


def die(msg):
    sys.exit(f"plan.py: {msg}")


def read(rel):
    return (PLAN / rel).read_text(encoding="utf8")


@functools.cache
def src(path):
    """File content at the pinned $SRC commit, so a later change of this branch cannot move the expected values."""
    return subprocess.run(["git", "show", f"{SRC}:{path}"], cwd=ROOT, capture_output=True, text=True, check=True).stdout


@functools.cache
def src_files(folder):
    out = subprocess.run(["git", "ls-tree", "-r", "--name-only", SRC, folder], cwd=ROOT, capture_output=True, text=True, check=True)
    return out.stdout.split()


# ── board and cards ────────────────────────────────────────────────────────────────────────────────

ROW = re.compile(r"^\| (P\d+-\d\d) \| (.*?) \| (.*?) \| ([SML]) \| (.*?) \| (.*?) \| (.*?) \|$", re.M)


def steps():
    """STATUS.md rows → {id: {title, on, risk, deps, reads, status}}"""
    board = {}
    for sid, title, on, risk, deps, reads, status in ROW.findall(read("STATUS.md")):
        ids = []
        # "P6-03..06" is a range of steps in one phase
        for phase, first, last in re.findall(r"P(\d+)-(\d\d)(?:\.\.(\d\d))?", deps):
            ids += [f"P{phase}-{n:02d}" for n in range(int(first), int(last or first) + 1)]
        board[sid] = dict(title=title, on=on, risk=risk, deps=ids, reads=[t for t in reads.split() if t != "—"], status=status)
    return board


def phase_file(sid):
    return next((PLAN / "stages").glob(sid.split("-")[0] + "-*.md"))


def card(sid):
    """The step's section in its phase file: from `### <sid> ·` to the next `##`/`###` heading"""
    text = phase_file(sid).read_text(encoding="utf8")
    m = re.search(rf"^### {re.escape(sid)} ·.*?(?=^##+ |\Z)", text, re.M | re.S)
    return m[0].strip() if m else ""


def section(text, key):
    """The markdown section whose heading starts with the number or name `key`, up to the next heading of its level."""
    m = re.search(rf"^(#+) (?:Appendix )?{re.escape(key)}(?:[. ]|$).*$", text, re.M)
    if not m:
        return None
    end = re.search(rf"^#{{1,{len(m[1])}}} ", text[m.end():], re.M)
    return text[m.start(): m.end() + end.start() if end else len(text)].strip()


def resolve(token):
    """Reads tokens: A7.4 = ARCHITECTURE §7.4 · B:commit,stash = Appendix B rows · R:ui = stages/RECIPES.md section"""
    if token.startswith("B:"):
        wanted = token[2:].split(",")
        rows = [r for r in section(read("ARCHITECTURE.md"), "B").split("\n") if r.startswith("|")]
        return "\n".join(rows[:2] + [r for r in rows[2:] if any(f"`{w}`" in r.split("|")[1] for w in wanted)])
    if token.startswith("R:"):
        return section(read("stages/RECIPES.md"), token[2:])
    return section(read("ARCHITECTURE.md"), token[1:])


# ── test ownership ─────────────────────────────────────────────────────────────────────────────────

@functools.cache
def test_map():
    return json.loads(read("tools/test-map.json"))


@functools.cache
def unit_cases():
    """{$SRC test file: [runtime case names]}, exported with `vitest list --json` at the pin"""
    return json.loads(read("tools/unit-cases.json"))


@functools.cache
def e2e_cases():
    """{spec: [case names]} from the $SRC spec files: one `await test(...)` per case. A `${dpr}` name runs once per ratio."""
    out = {}
    for path in src_files("apps/desktop/e2e/specs/"):
        text = src(path)
        ratios = re.search(r"for \(const dpr of (\[.*?\])\)", text)
        names = [m[1] for m in re.findall(r"""^\s*await test\(\s*(["`])(.*?)\1,""", text, re.M)]
        out[Path(path).name.removesuffix(".spec.mjs")] = [n.replace("${dpr}", ratios[1]) if ratios else n for n in names]
    return out


def owner(spec, n):
    """Owner step of case `n`: one step for the whole file, or a map of case ranges"""
    if isinstance(spec, str):
        return spec
    hits = [sid for rng, sid in spec.items() if in_range(rng, n)]
    return hits[0] if len(hits) == 1 else None


def in_range(rng, n):
    first, _, last = rng.partition("-")
    return int(first) <= n <= int(last or first)


def owned():
    """Every test file with its names and owner spec: [(level, path, names, spec)]"""
    tm = test_map()
    return [("unit", f, names, tm["unit"].get(f, "")) for f, names in unit_cases().items()] + \
        [("e2e", f"apps/desktop/e2e/specs/{s}.spec.mjs", names, tm["e2e"].get(s, "")) for s, names in e2e_cases().items()]


def cases(sid, titles=False):
    out, total = [], {"unit": 0, "e2e": 0}
    for level, path, names, spec in owned():
        mine = [(n, t) for n, t in enumerate(names, 1) if owner(spec, n) == sid]
        if mine:
            total[level] += len(mine)
            part = "" if len(mine) == len(names) else " cases " + ",".join(str(n) for n, _ in mine)
            out.append(f"{level:4} {len(mine):3} {path}{part}")
            out += [f"       {n}. {t}" for n, t in mine] if titles else []
    return [f"unit {total['unit']} · e2e {total['e2e']}"] + out


# ── commands ───────────────────────────────────────────────────────────────────────────────────────

# The names the board uses for the systems of Python
SYSTEM = {"darwin": "mac", "win32": "win", "linux": "linux"}.get(sys.platform, sys.platform)


def runs_here(on):
    """Whether this system is one of `Runs on`: `any`, `desktop` (each of the three), or a list of names"""
    return bool({"any", "desktop", SYSTEM} & set(re.split(r",\s*", on)))


def cmd_next():
    board = steps()
    ready = [(sid, s) for sid, s in board.items()
             if s["status"] == "TODO" and all(board[d]["status"].startswith("CLOSED") for d in s["deps"])]
    # What this system can do comes first; the rest is still listed, or it would be forgotten
    for sid, s in sorted(ready, key=lambda step: not runs_here(step[1]["on"])):
        note = "" if runs_here(s["on"]) else f" · not on this system ({SYSTEM})"
        print(f"{sid} · {s['on']} · {s['risk']} · {s['title']}{note}")


def brief(sid):
    board = steps()
    if sid not in board:
        die(f"unknown step {sid}")
    s = board[sid]
    # Stable text first (same for neighbouring steps), the step itself next, changing handoffs last
    out = [f"<!-- {token} -->\n{resolve(token)}\n" for token in s["reads"]]
    out.append(f"# Brief {sid} · {s['title']} (risk {s['risk']}, runs on {s['on']}, depends on {', '.join(s['deps']) or '—'})")
    # The phase's path prefix note: without it the card's short $SRC paths do not resolve
    paths = re.search(r"^\*\*Paths:\*\* .*?(?=\n\n)", phase_file(sid).read_text(encoding="utf8"), re.M | re.S)
    out += [f"\n{paths[0]}"] if paths else []
    out.append(f"\n{card(sid)}")
    # docs/research is git-ignored, so a step worktree has no $REF: point at the main checkout (first entry of the list)
    main = subprocess.run(["git", "worktree", "list", "--porcelain"], cwd=ROOT, capture_output=True, text=True, check=True).stdout
    out.append(f"\n**$REF:** {main.splitlines()[0].removeprefix('worktree ')}/docs/research (read-only)")
    out.append("\n**Port these $SRC tests** (real counts; titles: `plan.py cases " + sid + " --titles`)")
    out += cases(sid)
    for dep in s["deps"]:
        note = PLAN / "results" / f"{dep}.md"
        handoff = section(note.read_text(encoding="utf8"), "Handoff") if note.exists() else None
        if handoff:
            out.append(f"\n{handoff.replace('## Handoff', f'## Handoff of {dep}')}")
    return "\n".join(out)


def evaluate_rounds(text):
    """[(round, section text)] of every `## Evaluate (round n)` section of a record"""
    return [(int(m[1]), m[2]) for m in re.finditer(r"^## Evaluate \(round (\d+)\)\n(.*?)(?=^## |\Z)", text, re.M | re.S)]


def cmd_start(sid):
    board = steps()
    if sid not in board:
        die(f"unknown step {sid}")
    open_deps = [d for d in board[sid]["deps"] if not board[d]["status"].startswith("CLOSED")]
    if open_deps:
        die(f"{sid} depends on {open_deps}, not CLOSED")
    if not board[sid]["status"].startswith(("TODO", "GAP")):
        die(f"{sid} is {board[sid]['status']}")
    note = PLAN / "results" / f"{sid}.md"
    # git does not keep the empty folder, so a fresh clone has none
    note.parent.mkdir(exist_ok=True)
    if not note.exists():
        note.write_text(RECORD.format(sid=sid, title=board[sid]["title"], cases=cases(sid)[0]), encoding="utf8")
        print(f"wrote results/{note.name}")
    cmd_set(sid, "IN-PROGRESS")


def cmd_set(sid, status):
    board = steps()
    if sid not in board or status.split()[0] not in STATES:
        die(f"unknown step or status; states: {', '.join(STATES)}")
    if status.startswith(("CLOSED", "GAP")) and len(status.split()) < 2:
        die("CLOSED needs a commit, GAP needs its first failing row")
    if status.startswith("CLOSED"):
        # CLOSED is earned: finished dependencies and a last evaluate round with every row PASS
        note = PLAN / "results" / f"{sid}.md"
        open_deps = [d for d in board[sid]["deps"] if not board[d]["status"].startswith("CLOSED")]
        if open_deps:
            die(f"{sid} depends on {open_deps}")
        if not note.exists():
            die(f"no results/{sid}.md (run `start` first)")
        text = note.read_text(encoding="utf8")
        rounds = evaluate_rounds(text)
        if not rounds:
            die(f"results/{sid}.md has no Evaluate section")
        n, last = rounds[-1]
        answers = len(re.findall(r"^## Owner answer", text, re.M))
        if n > FREE_ROUNDS + answers:
            die(f"round {n} without an owner answer: after round {FREE_ROUNDS} stop and ask (WORKFLOW §8)")
        verdicts = re.findall(r"^\|.*\| (PASS|FAIL|NOT VERIFIED) \|$", last, re.M)
        if not verdicts or set(verdicts) != {"PASS"}:
            die(f"results/{sid}.md round {n}: rows must all be PASS (found {sorted(set(verdicts)) or 'none'})")
        if not re.search(r"^Verdict: CLOSE\b", last, re.M):
            die(f"results/{sid}.md round {n}: no `Verdict: CLOSE` line")
    text = read("STATUS.md")
    (PLAN / "STATUS.md").write_text(re.sub(rf"^(\| {sid} \|.*\| ).*? \|$", lambda m: m[1] + status + " |", text, flags=re.M), encoding="utf8")
    print(f"{sid} → {status}")


def cmd_check():
    board, errors = steps(), []
    err = errors.append
    # 1. Graph: known ids, no cycle, and the release step closes over every other step
    closure = {}

    def ancestors(sid, path=()):
        if sid in path:
            err(f"dependency cycle: {' → '.join((*path, sid))}")
            return set()
        if sid not in closure:
            closure[sid] = set().union(*[{d} | ancestors(d, (*path, sid)) for d in board[sid]["deps"]] or [set()])
        return closure[sid]

    for sid, s in board.items():
        for d in s["deps"]:
            if d not in board:
                die(f"{sid} depends on unknown {d}")
    for sid in board:
        ancestors(sid)
    last = list(board)[-1]
    for sid in set(board) - closure[last] - {last}:
        err(f"{last} can finish while {sid} is open")
    # 2. Cards: one section per board step with its 3 parts, and every Reads token resolves
    rows = re.findall(r"^### (P\d+-\d\d) ·", "\n".join(p.read_text(encoding="utf8") for p in (PLAN / "stages").glob("P*.md")), re.M)
    for sid in set(rows) ^ set(board):
        err(f"{sid} is only in {'a phase file' if sid in rows else 'STATUS.md'}")
    for sid in set(rows) & set(board):
        missing = [p for p in CARD_PARTS if p not in card(sid)]
        if missing:
            err(f"{sid}: card has no {', '.join(missing)}")
    for sid, s in board.items():
        for token in s["reads"]:
            if not resolve(token) or (token.startswith("B:") and len(resolve(token).split("\n")) < 2 + len(token.split(","))):
                err(f"{sid}: Reads token {token} does not resolve")
        if s["status"].split()[0] not in STATES:
            err(f"{sid}: bad status {s['status']}")
        # A misspelt system would never come up in `next`
        if not set(re.split(r",\s*", s["on"])) <= {"any", "desktop", "mac", "win", "linux", "owner"}:
            err(f"{sid}: bad Runs on {s['on']}")
    # 3. Tests: every $SRC test file is listed, and every case has exactly one existing owner
    tm, listed = test_map(), unit_cases()
    folders = [f"packages/{p}/test" for p in ("core", "engine-ts", "node", "protocol", "react", "ui-dom")] + ["apps/desktop/test"]
    on_disk = {f for d in folders for f in src_files(d) if re.search(r"\.test\.tsx?$", f)}
    for f in (on_disk ^ set(tm["unit"])) | (on_disk ^ set(listed)):
        err(f"unit test file not in $SRC, test-map.json and unit-cases.json alike: {f}")
    for spec in set(e2e_cases()) ^ set(tm["e2e"]):
        err(f"e2e spec not in both $SRC and test-map.json: {spec}")
    count = {"unit": 0, "e2e": 0, "none": 0}
    for level, path, names, spec in owned():
        for n in range(1, len(names) + 1):
            o = owner(spec, n)
            count["none" if o == "none" else level] += 1
            if o != "none" and o not in board:
                err(f"case without one existing owner step: {path} {n} ({o})")
        for rng in spec if isinstance(spec, dict) else ():
            if not in_range(rng, int(rng.split("-")[0])) or int(rng.split("-")[-1]) > len(names):
                err(f"range outside the file: {path} {rng}")
    # 4. Viewer API: each remote method of $SRC has a home in ARCHITECTURE Appendix B
    body = src("packages/protocol/src/method-names.ts").split("METHOD_NAMES = [", 1)[1].split("]", 1)[0]
    appendix = section(read("ARCHITECTURE.md"), "B")
    for n in re.findall(r'"(\w+)"', body) + ["onChange"]:
        if not re.search(rf"\b{n}\b", appendix):
            err(f"ViewerApi method without a feature in Appendix B: {n}")
    # A brief that outgrows its budget is a step too big to hold in one session's head
    for sid in board:
        size = len(brief(sid).encode())
        if size > BRIEF_BUDGET:
            err(f"brief {sid} is {size} bytes, budget {BRIEF_BUDGET}: split the step or name fewer Reads")
    # 5. Docs: relative links work and prompt files stay inside their budget
    for p in [*PLAN.rglob("*.md"), ROOT / "docs" / "README.md"]:
        for link in re.findall(r"\]\(([^)#:]+?)(?:#[^)]*)?\)", p.read_text(encoding="utf8")):
            if not (p.parent / link).exists():
                err(f"{p.relative_to(ROOT)}: broken link {link}")
    for pattern, limit in BUDGETS.items():
        for p in PLAN.glob(pattern):
            if p.stat().st_size > limit:
                err(f"{p.relative_to(PLAN)} is {p.stat().st_size} bytes, budget {limit}: prune it")
    # 6. A finished phase has its checklist ticked
    for p in (PLAN / "stages").glob("P*.md"):
        mine = [s for sid, s in board.items() if sid.startswith(p.name.split("-")[0] + "-")]
        if all(s["status"].startswith("CLOSED") for s in mine) and "- [ ]" in p.read_text(encoding="utf8"):
            err(f"{p.name}: all steps CLOSED but the phase gate has open boxes")
    print("\n".join(errors) if errors else f"OK · {len(board)} steps · {count['unit']} unit and {count['e2e']} e2e cases owned · {count['none']} not ported")
    sys.exit(1 if errors else 0)


def main(argv):
    match argv:
        case ["next"]: cmd_next()
        case ["brief", sid]: print(brief(sid))
        case ["cases", sid]: print("\n".join(cases(sid)))
        case ["cases", sid, "--titles"]: print("\n".join(cases(sid, titles=True)))
        case ["start", sid]: cmd_start(sid)
        case ["set", sid, *status] if status: cmd_set(sid, " ".join(status))
        case ["check"]: cmd_check()
        case _: sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
