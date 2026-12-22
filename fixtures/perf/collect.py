# Turns the bench logs of the $SRC worktree into fixtures/perf/mac-primary.json
import json, re
from pathlib import Path
L = Path("target/vd/P0-06")
def read(n): return (L / f"{n}.log").read_text()
startup = {m[1].strip(): float(m[2]) for m in re.finditer(r"^(\S.*?)\s{2,}median\s+(\d+) ms", read("bench-startup"), re.M)}
engine = {m[1].strip(): {"value": float(m[2]), "unit": m[3]} for m in re.finditer(r"^(\S.*?: \S+)\s+([\d.]+) (ms|KiB)\s*$", read("bench-engine"), re.M)}
def first(n): return {m[1]: int(m[2]) for m in re.finditer(r"^== (.+?): first pixels after (\d+) ms", read(n), re.M)}
p, i, s = read("bench-perf"), read("bench-interact"), read("bench-show")
g = lambda pat, text: int(re.search(pat, text)[1])
data = {
 "machine": "mac-primary (Apple M1, macOS 27)", "date": "2026-12-22",
 "source": "v1.0.0 @ 7ee47e8", "displays": "1x only; see README.md",
 "startupMedianMs (5 runs)": startup,
 "engine (median of 5)": engine,
 "callsFirstPixelsMs": first("bench-calls"),
 "callsRetinaFirstPixelsMs": first("bench-calls-retina"),
 "perf": {"word3000ParagraphsFirstPageMs": g(r"first page after (\d+) ms", p), "scrollSlowestFrameMs": g(r"slowest (\d+) ms", p),
          "sheet200kGridMs": g(r"grid after (\d+) ms", p), "jumpToRowMs": g(r"show its value: (\d+) ms", p)},
 "interactMedianOf3": {"renderRequestsSent": g(r"requests sent (\d+)", i), "ranToTheEnd": g(r"ran to the end (\d+)", i),
          "zoomWhileIndexingMs": g(r"while indexing (\d+) ms", i), "zoomAfterIndexingMs": g(r"after indexing (\d+) ms", i)},
 "slideShowMedianOf5": {"coldFadeFramesPerSecond": g(r"cold fade.*?median (\d+)", s), "warmFadeFramesPerSecond": g(r"warm fade.*?median (\d+)", s)},
}
log = read("settings")
runs = json.loads(re.search(r"^R1 (.*)$", log, re.M)[1])
data["R1OneWordFileIdle"] = {"runs": runs, "footprintMbMedian": sorted(r["footprintMb"] for r in runs)[1], "note": "sum of footprint over the 5 processes after 20 s idle"}
data["installedSize (pnpm dist, arm64)"] = {"appKiB": 269184, "dmgBytes": 114574523, "zipBytes": 120559933}
Path("fixtures/perf/mac-primary.json").write_text(json.dumps(data, indent=2) + "\n")
print(len(startup), "startup,", len(engine), "engine rows; R1", data["R1OneWordFileIdle"]["footprintMbMedian"])
