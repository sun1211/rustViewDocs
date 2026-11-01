# `@viewdocs/core` dependencies

Every runtime dependency must run unchanged on Node, browsers/Workers and Hermes (convention §5.1, §18).

| Package | Used for | Node | Browser | Hermes | Licence |
|---|---|---|---|---|---|
| `zod` 4 | `settings.json` schema validation (architect §5.3), protocol schemas later | yes | yes | yes (pure JS, no `eval`) | MIT |
| `zustand` 5 (`zustand/vanilla` only) | vanilla stores (architect §4.6) | yes | yes | yes | MIT |

Dev only (workspace root): `typescript`, `vitest`, `eslint`, `typescript-eslint`, `dependency-cruiser`, `turbo`.
