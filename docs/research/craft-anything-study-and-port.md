# Craft Anything: how it detects a target and "ports" it, and how to use the idea in your stack

Source studied: `docs/research/craft-anything` (v0.2.0, Rust 1.97, MIT OR Apache-2.0, "early alpha").
Question: *"it helps to port anything: how does it detect and port?"*

**How reliable this is:** the mechanics below were read from the source (detection code, workflow code, prompts, tables, docs). Nothing was compiled or run. Quality claims about results come from the project's own `docs/STATUS.md`, not from my testing.

---

## 1. What it is, and what it is not

Craft Anything is **not a source-to-source translator**. It is an orchestrator around an AI coding agent:

1. **Study** a *target* (a website, an app, a game, or a file) with inspection tools and record evidence.
2. **Build** a new project from scratch with a coding agent (Claude Code is fully wired) in the language or engine the request names.
3. **Check** the build against the original with measurable comparisons.
4. **Refine**: feed the measured differences back to the agent, for up to `max_rounds` (default 6).

So "port" means *re-create from observed behaviour and appearance*, not "convert these Rust files to TypeScript". That distinction decides whether it fits your work (§8).

Size: about 160k lines of Rust in 13 crates (`engine` 50.6k, `formats` 39.8k, `ai` 16.0k, `ui-egui` 16.5k, `analysis` 9.1k, `engines` 7.9k, `testkit` 8.0k, `disasm` 5.3k, `js` 5.1k, `platform` 4.6k, `setup` 2.8k, `mcp` 1.2k, `evidence` 0.9k). It ships a desktop app, a CLI and an MCP server over one engine of 284 "tools" (each is a CLI command and an MCP tool). Everything is a tool; every result is an *evidence record* with confidence and limitations.

## 2. Two modes, and why they matter for porting

| Mode | What may be read | Use |
|---|---|---|
| **Clean room** (default) | Nothing *inside* the original: not its code, files or page source. Only what a visitor sees: screenshots, visible text, measured layout, colours, fonts, spacing, opened menus, a picture of an app's window. Only the tools listed in `crates/engine/src/clean_room.rs` run; everything else (including `core_target_triage`) is refused with a hint to enable Deep mode | when you may not or do not want to look inside |
| **Deep** (`--deep`) | Every tool: binaries are disassembled/decompiled with the built-in engine (Ghidra adds to it when installed), JavaScript is read, a website's start page is watched, game files are inventoried | your own software, or software you are allowed to examine |

A rule of the project: it never bypasses DRM, logins or anti-cheat; the agent is told not to copy logos, photos or text unless you confirm you own them.

## 3. How it detects (the part to reuse)

Detection happens at four levels.

### 3.1 What is this file? (`engine/src/target.rs::sniff`)

First bytes, with the file name used only to break ties:

| Signature | Kind |
|---|---|
| `SQLite format 3\0` | Sqlite |
| `\x7fELF` | Elf |
| `MZ` | Pe, or **Managed** (.NET) when the PE has a CLI header (`pe_is_managed`) |
| `FEEDFACE/FEEDFACF/CEFAEDFE/CFFAEDFE` | MachO |
| `CAFEBABE` | JavaClass if `.class` or a plausible class version, else MachOFat (universal binary) |
| `\0asm` | Wasm |
| `dex\n` | Dex |
| `PK\x03\x04` / `PK\x05\x06` | Apk (`.apk .aab .xapk`, or has `AndroidManifest.xml`), Jar (`.jar .war`), else Zip |
| `.asar` or asar header | Asar (packed Electron app) |
| `bplist00` or `.plist` with `<plist` | Plist |
| `.har` | NetworkCapture |
| `.com` and ≤ 0xff00 bytes | DosCom |
| `.js .mjs .cjs .html .htm .ts` | Script |
| a directory | Directory |
| otherwise | Unknown |

Targets are loaded whole into memory with a **2 GiB cap** (`MAX_TARGET_BYTES`) and given an id from the SHA-256, so a changed file on disk is detected (`check_unchanged`).

### 3.2 What was it made with? (`core_target_triage` → `analysis::native::triage`)

For native kinds it parses the binary and adds `hints` in categories `language`, `runtime`, `framework`, `packer`, `protector`, `installer` (Go, Rust, .NET, Electron, Flutter, Delphi, packers…). The report says, in plain English, the OS (Linux vs Android from `liblog.so`/`libandroid`; Windows; Mac vs iPhone/iPad from the Mach-O platform; DOS), architecture and bits, a library vs program vs object file vs crash dump, the toolchain, whether it is packed or stripped, and where function names survive (.NET metadata, Go's pclntab). It then **recommends toolsets and next tools** (for example `.NET` → managed tools; `Apk` → `android_package_show`; `Asar`/`Script` → `js_app_map`; `Wasm` → `formats_wasm_module_show`; `Sqlite` → `db_sqlite_show`). The result is "detected from the first bytes" with `Confidence::Inferred`.

### 3.3 Game engine detection (`engines/src/game.rs::detect`)

For a folder (up to 4 levels, 30k files), recognised by telltale files, without running anything. 12 engines: Unreal (`Content/Paks/*.pak` or `*-Shipping.exe`, version read from the exe), Unity (`UnityPlayer.dll`, `GameAssembly.dll` = IL2CPP, `Managed/Assembly-CSharp.dll`, `*_Data/globalgamemanagers`, version from the header), Godot (`.pck` header or embedded in the exe), Source (`gameinfo.txt`, `_dir.vpk`), Cube, GameMaker (`data.win`), RPG Maker, Ren'Py, MonoGame/XNA/FNA, LÖVE, CryEngine, Cocos. It also inventories libraries from assembly names (URP, Cinemachine, Netcode, Mirror, Photon, Steamworks…) and gives a note useful for rebuilding ("its C# was compiled to native code (IL2CPP)…").

Also: `locate.rs` finds the *real* program behind a launcher script (`.bat .cmd .sh .ps1`), and climbs from an inner folder (`Engine`, `Binaries`, `Win64`, `Content`, `Paks`…) to the game's root, at most two levels, so a pick can't widen to a whole library.

### 3.4 What kind of thing should be built? (`TargetKind::detect` scoring)

Separate from file detection: the **request + target + stack** decide the kind. Each kind returns a score; the highest wins.

| Kind | Score |
|---|---|
| Website | 100 if the target is a URL; 50 if the request says "website / web page / webpage / landing page / site" |
| Game | 200 if the chosen stack is a game engine; 60 if the request says "game, gameplay, steam, level, player" |
| App (fallback) | 1 (whatever is not recognised as something else) |

Then the **stack**: a language/framework/engine named in the request wins over the kind's default; `stacks.toml` matches the request's lower-case words against each stack's `asked_by` phrases (first stack in file order wins). Defaults: website → "Builder's choice" (it matches what the original uses, seen in the capture), app → Rust + egui (or Rust console if Deep mode finds a console program), game → the original's own engine if Unreal or Godot (Deep), else Unity. A finished build is recorded under the stack it really used, found from `package.json` dependencies listed in `uses`.

Stacks in `stacks.toml` today (11): Builder's choice, Electron, Next.js + TypeScript, Python, React + TypeScript (Vite), Rust (console), Rust + egui, Rust + macroquad, Unity, Unreal Engine, Godot; libraries: shadcn/ui, Tailwind CSS. **No React Native stack yet.**

## 4. How it ports (the pipeline)

`crates/ai/src/rebuild/` (about 6k lines with tests). One worker thread; the UI or CLI drains `RunEvent`s (`Step`, `Agent`, `Ask`, `Checked`, `Preview`, `Finished`).

### 4.1 Study (`study.rs`)

- **Website** (works in Clean room): open the URL in a private browser, then `web_site_capture` records, at three widths (desktop, tablet, phone): screenshots, rendered HTML, design tokens (hex colours, spacing, content widths, fonts), CSS breakpoints, per-section layout (padding, gap, content column, items per row), page health (script errors, failed requests) and an accessibility outline. Then `web_page_states_capture` opens menus, pop-ups and tabs one at a time (on desktop and on a phone width), and up to 12 linked pages are captured too. In Deep mode, `how-it-works.md` adds the JavaScript's modules, routes, requests and libraries, and ten seconds of what the start page did.
- **Local program** in Deep mode: `core_target_triage`, optional Ghidra analysis (it waits for it), a game's file inventory and engine detection, `js_app_map` for Electron/Node apps, and (with runtime study on) it starts the original once for a window picture and UI tree, or runs a console program with sample inputs and records stdout/exit codes.
- **Local program** in Clean room: only the person's pictures and words, plus a picture of the window when allowed.

Everything is written to `capture/` (read-only evidence for the builder) with a `README.md` summary first.

### 4.2 Build (`brief.rs`)

The builder (an agent CLI, run headless with `--output-format stream-json`, the project folder as working directory) gets one brief assembled from: the request, the target, `capture/` guidance, the kind's goal, the stack's `steps`, shared `RULES`, and the kind's own sections. Key rules in the brief:

- The request wins over defaults; edit only `app/`; everything else is read-only evidence.
- Recreate layout, style and behaviour yourself; don't copy logos, photos, brand names or long text without confirmation.
- Ask the person (`core_person_ask`) only for choices that change the result, with 2–4 short choices; never silently drop a requested feature.
- Never start dev servers or watchers; Craft Anything serves and checks the build.
- A checklist with TodoWrite; call `rebuild_check` itself to test against the original; finish with 3–5 plain sentences.

The agent gets Craft Anything's tools through `--mcp-config` (the project's own MCP server) with `--strict-mcp-config`. Writes and commands go through a permission tool (`core_action_approve`), which allows edits inside `app/` and a fixed list of build commands (`npm install`, `npm run build`, `cargo build`…), refuses dev servers, and asks the person for anything else. See `docs/claude-code.md` for the terms-of-use reasoning (it runs the user's unmodified `claude` binary and never touches credentials).

### 4.3 Check (`kinds/*`, `check.rs`)

Checks are `Check` trait objects returned by the kind (`run(&mut CheckCx) -> CheckResult`; they decide on `passed` and `similarity`, never on text):

| Kind | Checks |
|---|---|
| Website | `WebVisualCheck`: serves `app/dist` on loopback, captures it the same way, compares per width. `layout_similarity` is the share of 16 px tiles with matching mean colour, plus perceptual similarity; also text similarity (`200·shared/(a+b)`), structure similarity, missing headings/words, and menus/pop-ups compared |
| App | `BuildCheck` (runs the project's build: `cargo build`, `npm run build`, or the engine's own), `RunsCheck` (console programs compared by recorded runs), `ScreenshotCheck`, and in Deep mode `MechanicsCheck` (`app/mechanics.json` must be readable and sourced, and fails while a number found in the original isn't used in the code) |
| Game | build check with the engine's batch build (Unity `-batchmode … CraftBuild.Build`, Unreal `RunUAT BuildCookRun`, Godot `--headless --import` then a 120 s run, error lines decide), a **self-test** (`--self-test`: scripted input, did the player move, act, HUD draw), `MechanicsCheck`, `CreditsCheck` |
| Any | optional WASM `checks` from plugins |

### 4.4 Refine

A check that is not good enough produces a message (`TargetKind::refine`) with the measured note; the agent fixes `app/`, builds again, and the next round starts. Builds run in parallel up to a limit (default 2). A project folder holds `craft.json` (request, target, status, history), `capture/`, `app/`, `checks/round-N/`, `investigation.cany/` (evidence), `inbox/` (questions and approvals), `feed.json`, `usage.json`, `questions.json`.

### 4.5 Commands

```sh
craft-anything-cli doctor                                       # checks install, agents and engines
craft-anything-cli commands                                     # every tool, by toolset
craft-anything-cli mcp                                          # serve the tools to any MCP client
craft-anything-cli rebuild https://example.com "Recreate this website"
craft-anything-cli rebuild - "A snake game in Rust" --rounds 1
craft-anything-cli rebuild https://example.com "Make the header blue" --continue-in ""
craft-anything-cli rebuild - "Add a contact form" --project-folder "" --existing edit
```

`--deep` / `--clean-room` choose the mode for one run. Tool ids map to CLI names (`core_target_triage` → `core-target-triage`).

## 5. Reliability: what the project itself says works

From `docs/STATUS.md` (2026-10-23; 923 tests; live runs 2026-10-18 on Windows 10):

- **Websites are the strongest case**: a clone reached "Ready" at 96% likeness in 1.5 minutes (checked at three widths).
- **Apps**: a small desktop app was rebuilt in Rust + egui in 9 minutes, "checked only by building".
- **Games**: a rebuild in Rust reached Build and was stopped before Check. Self-test is "the build's own report"; Craft Anything doesn't watch the game play.
- Building with API-key backends is built but not run live; Codex adapter unverified.
- Website checks compare the start page and up to 12 linked pages; app/game checks are weaker (build success, screenshot compare, self-test).
- Alpha overall.

## 6. Extension seams (how you would make it port *your* things)

`docs/extending.md` lists where each addition goes. The ones that matter for porting:

| You want | Where | How |
|---|---|---|
| A new kind of thing to make (for example "port a Rust library to TypeScript") | `crates/ai/src/rebuild/kinds/` | implement `TargetKind`: `id`, `words`, `detect(&DetectCx) -> Option<u32>`, `default_stack`, `named_stack`, `goal`, `brief_sections`, `checks`, `refine`; register in `KindRegistry` |
| A way to judge a build (for example "TS output equals the Rust golden output") | same folder | implement `Check` (`run(&mut CheckCx)`, `applies`, wrap in `DeepOnly` if it reads the original) and return it from your kind's `checks` |
| A stack (React Native, Expo, a Node library) | `crates/ai/src/rebuild/stacks.toml` | one `[[stack]]`: `name`, `steps`, `asked_by` phrases, `engine`, `uses` (package.json deps) |
| A tool | `crates/engine/src/tools/<area>.rs` | a `ToolSpec` and one registration line; Deep-only until listed in `clean_room.rs` |
| A coding agent | `crates/ai/src/cli_agents/adapters.rs` | implement `AgentAdapter` (args, stream parsing, resume, sign-in check) |
| A plugin without forking | Settings or `config.toml` | an external **MCP server** (stdio or Streamable HTTP, tools appear as `<id>_<tool>`), or a **WASM component** (feature `wasm-plugins`, wasmtime) exporting `craft-anything:plugin/tools` and optionally `…/checks`; plugins get no files, network or clock, a fuel limit and 256 MiB |

Design rules worth copying: decide on typed fields never English text; data tables over code (stacks, engines, prices); every persisted file has a version, schema and migration; everything runs headless first; external programs only through one process wrapper with deadlines and caps; no secrets in the repo.

## 7. Using it in your stack (Node/TypeScript, Electron, React, React Native)

Three levels of adoption, from least to most work:

1. **Use it as an external tool.** Install the CLI, run `craft-anything-cli mcp`, and call it from your Node tooling or from Claude Code as an MCP server. Good for: `core_target_triage` on unknown files, website captures, and clone-style rebuilds (the React + TypeScript (Vite) and Electron stacks already exist).
2. **Add your targets as data.** Add `[[stack]]` entries (for example "React Native (Expo)") with the `steps` you want the builder to follow and `asked_by` phrases, so a request such as "in React Native" selects it. This needs a source build of Craft Anything (the file is compiled in).
3. **Write a kind and checks** (§6) for a new workflow such as "port a Rust crate".

You can also **reimplement the detection layer in TypeScript**; it is small, and the byte-signature table above is the core. Starting point:

```ts
type Kind = 'sqlite'|'elf'|'pe'|'managed'|'macho'|'machofat'|'javaclass'|'wasm'|'dex'|'apk'|'jar'|'zip'|'asar'|'plist'|'har'|'doscom'|'script'|'directory'|'unknown';
const starts = (b: Uint8Array, m: number[]) => m.every((v, i) => b[i] === v);
export function sniff(bytes: Uint8Array, name: string, isManagedPe = (b: Uint8Array) => false, hasZipEntry = (b: Uint8Array, e: string) => false): Kind {
  const n = name.toLowerCase(), ascii = (s: string) => [...s].map(c => c.charCodeAt(0));
  if (starts(bytes, ascii('SQLite format 3\0'))) return 'sqlite';
  if (starts(bytes, [0x7f, 0x45, 0x4c, 0x46])) return 'elf';
  if (starts(bytes, [0x4d, 0x5a])) return isManagedPe(bytes) ? 'managed' : 'pe';           // MZ
  if ([[0xfe,0xed,0xfa,0xce],[0xfe,0xed,0xfa,0xcf],[0xce,0xfa,0xed,0xfe],[0xcf,0xfa,0xed,0xfe]].some(m => starts(bytes, m))) return 'macho';
  if (starts(bytes, [0xca, 0xfe, 0xba, 0xbe])) return n.endsWith('.class') ? 'javaclass' : 'machofat'; // refine with a class-version check
  if (starts(bytes, [0x00, 0x61, 0x73, 0x6d])) return 'wasm';
  if (starts(bytes, ascii('dex\n'))) return 'dex';
  if (starts(bytes, [0x50, 0x4b, 0x03, 0x04]) || starts(bytes, [0x50, 0x4b, 0x05, 0x06])) {
    if (/\.(apk|aab|xapk)$/.test(n) || hasZipEntry(bytes, 'AndroidManifest.xml')) return 'apk';
    return /\.(jar|war)$/.test(n) ? 'jar' : 'zip';
  }
  if (n.endsWith('.asar')) return 'asar';
  if (starts(bytes, ascii('bplist00'))) return 'plist';
  if (n.endsWith('.har')) return 'har';
  if (/\.(js|mjs|cjs|html|htm|ts)$/.test(n)) return 'script';
  return 'unknown';
}
```

The Rust crate `formats` (L0: "standalone parsers, no workspace deps, no I/O") is designed to build to WASM, and `xtask wasm` checks layers L0–L2, so a WASM build of its detectors is plausible for a Node or browser tool. This is my reading of its layering rules; verify with a spike.

## 8. Does it fit "porting WordCraft/DeckCraft/GridCraft to a TypeScript stack"?

Honestly: **only partly.**

| Need | Fit |
|---|---|
| Source-to-source translation of Rust code to TypeScript | **No.** There is no translator. The builder agent would have to read the source itself, which only works in Deep mode (`Read`/`Glob`/`Grep` are pre-allowed there; in Clean room reading the target folder is refused). No kind exists for it |
| Recreating a *website* or a small app from how it looks and behaves | **Yes**, this is the main use |
| Detecting what a file or folder is, and what to inspect next | **Yes**: the sniff + triage + engine-detection layer (§3), reusable as-is or as a TS port |
| A Study → Build → Check → Refine harness around Claude Code with a human approval inbox | **Yes**, and the extension seams make a custom port workflow feasible |
| Judging a port | Your checks would be new: for example render the same corpus with the Rust engine and the TS-backed engine and compare images or formatted text (the approach the other three research docs recommend as the "oracle") |

Suggested use alongside the earlier plans:

1. For the Rust engines (Word/Deck/Grid) follow the Path A plans (keep Rust, expose through a TS API). Craft Anything isn't needed for that.
2. Use Craft Anything where its strengths apply: triaging unknown input files, studying competitor or legacy **websites** for the React/Electron shells, and recreating UI shells from screenshots.
3. If you want an automated TS-port loop, build a custom `TargetKind` ("rust-port") whose `Check` runs your golden-image comparison (render with the Rust engine vs the TS-wrapped engine) and returns `similarity`; its `refine` message feeds the diffs to the agent. The existing `RunsCheck`, `ScreenshotCheck` and `MechanicsCheck` show the shape.

## 9. Risks and cautions

1. **Alpha, and uneven**: websites best; apps and games mostly "it builds".
2. **Clean room vs Deep** changes what the agent can see; for open or owned source, Deep mode is the only way to give it the code, and it widens the permissions (read-only `Read/Glob/Grep` are pre-allowed in Deep mode).
3. **Licensing/IP**: the tool warns against copying branding and content. Check the licence of what you port. The Craft Anything code itself is MIT OR Apache-2.0. If you contribute to it, its AGENTS.md forbids copying code from other projects and naming other reverse-engineering products in source, docs, UI or commit messages.
4. **Cost and time**: each build is an agent run plus up to 6 refinement rounds; game engines need large installs (Unity ~10 GB, Unreal ~60 GB).
5. **Third-party terms**: using Claude Code as the builder is under the user's own agreement (see `docs/claude-code.md`); don't route credentials through your own app.
6. **Build requirements**: Rust 1.97+; the Linux desktop app needs system libraries (listed in the README). I did not inspect its dependency pins.
7. **Where I could not verify**: exact CLI flag names for the triage command (use `craft-anything-cli commands`), WASM buildability of `formats`, and whether the website capture runs without a local browser install (`doctor` reports engines).

## 10. Where to look in the source

`README.md` · `AGENTS.md` (rules, layers) · `docs/STATUS.md` (what works, how verified) · `docs/extending.md` · `docs/tools.md` (all tools by toolset) · `docs/claude-code.md` · `docs/file-formats.md` · `docs/pitfalls.md` · `crates/engine/src/target.rs` (sniff) · `crates/engine/src/tools/native_formats.rs` (`core_target_triage`, `non_native_triage`) · `crates/analysis/src/native.rs` (`triage`, hints) · `crates/engines/src/game.rs` (engine detection) · `crates/engine/src/clean_room.rs` · `crates/ai/src/rebuild/{mod,study,brief,check,locate,stacks}.rs`, `stacks.toml`, `kinds/{mod,website,app,game,mechanics,self_test}.rs` · `crates/ai/src/cli_agents/` (agent adapters) · `crates/mcp/` · `apps/craft-anything-cli/src/rebuild_cmd.rs`.
