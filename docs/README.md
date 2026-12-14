# ViewDocs documentation

| Document | What it holds |
|---|---|
| [architect.md](architect.md) | System architecture for every platform |
| [convention.md](convention.md) | The one convention file: repo-wide rules (§0 to §19; wins over code, architect wins on design) and the platform rules: desktop §20, mobile §21, VS Code §22 |
| [plan/](plan/) | Phases, studies and status: `full-implementation-study.md` (core and engine), `desktop-app-plan.md` (UI and desktop app), `mobile-app-plan.md` (the mobile app and Detox), `pdf-view-plan.md` (PDF kind), `vector-view-plan.md` (VectorCraft kind), `design-view-plan.md` (FigCraft kind and Figma `.fig` files), `search-plan.md` (hybrid search: core, protocol, palette and list filters), `mobile-app-plan.md` (bare React Native app, `ui-native`, Detox end-to-end; planned), `vscode-extension-plan.md` (the Doc View VS Code extension: worker, custom editor, workbench, release), `rust-migration/` (desktop app rebuilt as one native Rust app; start at its `README.md`) |
| [adr/](adr/) | Architecture decision records (`0000-template.md`) |
| [research/](research/) | Engine studies; `research/<engine>/` folders are read-only upstream copies; [`read-render-logic-review-2026-11-18.md`](research/read-render-logic-review-2026-11-18.md) checks how files are read and drawn (with reproducible probes in `read-render-probes/`) |
| [design/](design/) | Design system (`viewdocs-design-system.html`), deliberate deviations and responsive behaviour |
| flow/, review/, issue/ | Behaviour specs, reviews, tracked issues (`issue/desktop-follow-ups.md`, `issue/desktop-performance.md`, `issue/porting-follow-ups.md`); `review/vscode-checklist.md` is the VS Code release checklist (what only a person can check, per OS) |
