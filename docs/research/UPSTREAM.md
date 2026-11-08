# Reference engine revisions (ADR 0018)

The Rust engines are the **behaviour reference** for `@viewdocs/engine-ts`. They are read-only copies: nothing is
built or vendored from them. Ported code cites the engine and a crate, type or function (`// Engine: $WORDCRAFT
layout::para`), and this file records the revision those citations refer to.

| Engine | Folder | Revision | Commit date | Licence (from the root manifest) |
|---|---|---|---|---|
| WordCraft | `research/wordcraft/` | `a88e005256087285bc7d34310cc0f5f932bc8562` | 2026-10-31 | MIT OR Apache-2.0 |
| DeckCraft | `research/deckcraft/` | `e6908295439bdb5dad0b334f104c3a52f04a6d94` | 2026-10-31 | MIT OR Apache-2.0 |
| GridCraft | `research/gridcraft/` | `15c9d8c10b84e2a8e06cccfa012ab97906809869` | 2026-10-31 | MIT OR Apache-2.0 |
| PdfCraft | `research/pdfcraft/` | `adbf1dc01fefbdad070f676d16f442a76ee0c31d` | 2026-11-07 | MIT OR Apache-2.0 (the vendored `hayro-*` and `vello_*` crates: Apache-2.0 OR MIT) |

**Moving to a newer revision** is its own change: update this table, re-read the parity notes of the engine, and
list in the PR which ported areas changed upstream.
