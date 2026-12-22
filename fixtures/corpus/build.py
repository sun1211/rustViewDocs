# Freezes the corpus from a capture folder: `python3 fixtures/corpus/build.py <capture> <e2e> <perf>`.
# Run once; the builders use random salts, so a second capture gives other bytes for encrypted files.
import json, re, shutil, sys
from hashlib import sha256
from pathlib import Path

capture, e2e, perf = map(Path, sys.argv[1:4])
here = Path(__file__).parent
KINDS = {"word": "docx doc docm dotx rtf odt html htm md txt", "sheet": "xlsx xls xlsm csv tsv ods", "slides": "pptx ppt odp",
         "pdf": "pdf", "vector": "vectorcraft", "design": "figcraft fig"}
kind_of = {ext: kind for kind, exts in KINDS.items() for ext in exts.split()}
MAGIC = [(b"\x89PNG", "png"), (b"\xff\xd8", "jpg"), (b"GIF8", "gif"), (b"BM", "bmp"), (b"II*\0", "tif"), (b"MM\0*", "tif")]
rows, names, done = [], set(), set()

def add(folder, name, data, password, source, covers):
    digest = sha256(data).hexdigest()
    if (folder, digest, password) in done:
        return
    done.add((folder, digest, password))
    stem, dot, ext = re.sub(r"[^\w .()+-]", "_", name).rpartition(".")
    stem, ext = (stem, dot + ext) if dot else (ext, "")
    # Two builders may use one file name for different bytes: the hash keeps both
    file = f"{stem[:60]}-{digest[:8]}{ext}"
    if file in names:
        file = f"{stem[:60]}-{digest[:8]}-p{len(names)}{ext}"
    names.add(file)
    (here / folder).mkdir(exist_ok=True)
    (here / folder / file).write_bytes(data)
    rows.append((f"{folder}/{file}", name, password, source, covers, len(data)))

for line in (capture / "seen.jsonl").read_text().splitlines():
    e = json.loads(line)
    data = (capture / "blobs" / e["sha"]).read_bytes()
    if e["type"] == "image":
        ext = next((x for magic, x in MAGIC if data.startswith(magic)), "bin")
        add("images", f"image.{ext}", data, "", e["file"], e["test"])
    else:
        add(kind_of.get(e["name"].rpartition(".")[2].lower(), "other"), e["name"], data, e.get("password", ""), e["file"], e["test"])
for folder, source in ((e2e, "apps/desktop/e2e fixtures"), (perf, "apps/desktop/e2e perf fixtures")):
    for f in sorted(p for p in folder.rglob("*") if p.is_file()):
        add(kind_of.get(f.suffix[1:].lower(), "other"), f.name, f.read_bytes(), "", source, f.name)

cell = lambda s: s.replace("|", "/").replace("\n", " ")
head = ["# Corpus manifest", "", "Exported once from v1.0.0 (`7ee47e8`) and frozen. `password` values are test data of the v1.0 builders.", "",
        "| File | Original name | Password | Builder | Covers | Bytes |", "|---|---|---|---|---|---|"]
(here / "MANIFEST.md").write_text("\n".join(head + ["| " + " | ".join(cell(str(v)) for v in r) + " |" for r in sorted(rows)]) + "\n")
count = {}
for r in rows:
    count[r[0].split("/")[0]] = count.get(r[0].split("/")[0], 0) + 1
print(len(rows), "files", count)
