# Engine oracle

What v1.0.0's engine answers and draws for every corpus file, with the clock at `2026-01-15T12:00:00Z`:

    cd <v1.0 worktree> && VIEWDOCS_SRC=$PWD npx vite-node <repo>/fixtures/oracle/export.ts -- <out> --scenes --units

Check: `VIEWDOCS_SRC=<worktree> bash fixtures/oracle/check.sh`. Bitmaps over 6,000,000 pixels are recorded as skipped;
text and links cover 20 pages, pixels 3 pages, sheets 5 sheets of A1:Z200.
