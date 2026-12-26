# Reference engine revisions (ADR 0018)

The Rust engines were the **behaviour reference** for `$SRC` `packages/engine-ts`, which `engine/` was ported from. They are read-only copies: nothing is
built or vendored from them. Ported code cites the engine and a crate, type or function (`// Engine: $WORDCRAFT
layout::para`), and this file records the revision those citations refer to.

| Engine | Folder | Revision | Commit date | Licence (from the root manifest) |
|---|---|---|---|---|
| WordCraft | `research/wordcraft/` | `a88e005256087285bc7d34310cc0f5f932bc8562` | 2026-10-31 | MIT OR Apache-2.0 |
| DeckCraft | `research/deckcraft/` | `e6908295439bdb5dad0b334f104c3a52f04a6d94` | 2026-10-31 | MIT OR Apache-2.0 |
| GridCraft | `research/gridcraft/` | `15c9d8c10b84e2a8e06cccfa012ab97906809869` | 2026-10-31 | MIT OR Apache-2.0 |
| PdfCraft | `research/pdfcraft/` | `adbf1dc01fefbdad070f676d16f442a76ee0c31d` | 2026-11-07 | MIT OR Apache-2.0 (the vendored `hayro-*` and `vello_*` crates: Apache-2.0 OR MIT) |
| VectorCraft | `research/vectorcraft/` | `0a702cc0a5f36346b420b7effc5698ef36b05b2d` | 2026-11-08 | MIT OR Apache-2.0 (workspace version 0.21.0) |
| FigCraft | `research/figcraft/` | `3635c23070994b3fd6abef8c30d6d15afe186ea3` | 2026-11-07 | MIT OR Apache-2.0 (workspace version 0.15.0) |

**Moving to a newer revision** is its own change: update this table, re-read the parity notes of the engine, and
list in the PR which ported areas changed upstream.
