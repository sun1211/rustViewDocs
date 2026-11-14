# ViewDocs documentation

| Document | What it holds |
|---|---|
| [architect.md](architect.md) | System architecture for every platform |
| [convention.md](convention.md) | Repo-wide rules (wins over code; architect wins on design) |
| [plan/](plan/) | Phases, studies and status: `full-implementation-study.md` (core and engine), `desktop-app-plan.md` (UI and desktop app), `mobile-app-plan.md` (the mobile app and Detox), `pdf-view-plan.md` (PDF kind), `vector-view-plan.md` (VectorCraft kind), `design-view-plan.md` (FigCraft kind and Figma `.fig` files), `search-plan.md` (hybrid search: core, protocol, palette and list filters), `mobile-app-plan.md` (bare React Native app, `ui-native`, Detox end-to-end; planned), `vscode-extension-plan.md` (the Doc Viewer VS Code extension: worker, custom editor, workbench, release) |
| [adr/](adr/) | Architecture decision records (`0000-template.md`) |
| [research/](research/) | Engine studies; `research/<engine>/` folders are read-only upstream copies |
| [design/](design/) | Design system (`viewdocs-design-system.html`), deliberate deviations and responsive behaviour |
| [desktop/convention.md](desktop/convention.md) | Desktop app rules: processes, bridge, CSP, build, test hooks |
| [mobile/convention.md](mobile/convention.md) | Mobile app rules: host and UI runtime, no Expo, build, the Detox suite and its test hooks, the manual checklist |
| [vscode/convention.md](vscode/convention.md) | VS Code extension rules: host, worker and webview folders, the one channel, CSP, build and the three test layers, the E2E control channel and visual baselines |
| flow/, review/, issue/ | Behaviour specs, reviews, tracked issues (`issue/desktop-follow-ups.md`, `issue/desktop-performance.md`, `issue/porting-follow-ups.md`); `review/vscode-checklist.md` is the VS Code release checklist (what only a person can check, per OS) |
