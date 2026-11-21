# Changelog

All notable changes to Doc View are listed here. The extension follows [Semantic Versioning](https://semver.org/); the 0.x versions were pre-releases and 1.0.0 is the first stable release.

## 1.0.0 (2026-11-21)

- **The first stable release.** The version drops the pre-release label. Nothing was added or removed for the reader since 0.1.5: the formats, the look and the settings are the same.
- **Still not checked, as in 0.1.0:** remote windows (Dev Container, SSH, WSL) and Restricted Mode have not been run, and the automated suites and the picture baselines were run on macOS only. The extension declares support for remote windows and untrusted workspaces.
- **A long-run resource check found no leak.** In a soak of about 85 minutes (idle, opening and closing the six heaviest test documents, a back-to-back load, then recovery) the extension host's JavaScript heap stayed at 41–42 MB, and the engine worker stops five minutes after the last editor closes. Two things stay after that and are not Doc View's to free: up to 57 MB that the shared extension host's allocator keeps once the worker has stopped (148 MB after the hour, against 91 MB at the start), and the one webview process VS Code keeps after the last Doc View editor closes (115–290 MB). While a very large document is open the shared host can peak high (about 610 MB for a Word file with six 12-megapixel photos); it is bounded by the picture budget and given back as above, once the worker has stopped. The details are in `docs/issue/vscode-resource-use-long-run.md` in the repository.
- For developers: the viewer code shared with the desktop and mobile apps now has only a light and a dark app theme, with no "Auto". The extension is unaffected: it follows the VS Code colour theme or the `docViewer.theme` pin, and shows no theme choice of its own. The soak is `apps/vscode/scripts/long-soak.mjs`; it is not part of the pass/fail suites and is not in the package.

## 0.1.5 (2026-11-19)

- **A new look.** The top bar, sidebar, find bar and status bar are now rounded floating panels on a calmer canvas, instead of full-width strips. The colours of the light, dark and high-contrast themes were re-tuned (the accent colour reaches a contrast of 5.7:1 on panels in light and 7.0:1 in dark), the main button is near-black (near-white in dark), controls are 40 px with rounder corners and softer shadows, and the loading bar is drawn in a rose, violet and sky gradient. Dialogs, notifications, and the empty and error screens follow. Pages stay white in the dark theme.
- In a narrow editor the sidebar is a full-height drawer (under 1200 px), and under 768 px the bars go flat and full width.
- **Excel drawings.** Sheets now draw cylinders, arcs, adjustable callouts, elbow and curved connectors, rotated, flipped and cropped pictures, pictures inside groups, and EMF and WMF pictures.
- The Marketplace page has new screenshots in the new look and a contact address.

## 0.1.4 (2026-11-18)

- **Excel drawings.** Shapes, text boxes and connectors in a sheet, including grouped ones, are drawn. Until now only pictures and charts showed.
- For developers: the build scripts run `tsc` and `vite-node` through Node instead of `npx`, which failed on Windows (`npx.cmd`, `ENOENT`).

## 0.1.3 (2026-11-16)

- **Excel formula bar.** Long cell text is shown whole. The bar is now a text area with a caret that scrolls sideways; arrow keys, `Shift`+arrows and `Ctrl/⌘ A` move and select, the mouse selects, and a chevron opens it to every line. `Ctrl/⌘ C` copies the selected text instead of the cell range when the focus is in a field. The shown text is capped at Excel's limit of 32,767 characters per cell, so a crafted file cannot freeze the field. The bar stays read-only: every edit is refused.

## 0.1.2 (2026-11-14)

- **A smaller package.** The bundled fonts, 80% of the download, are stored brotli-compressed: the VSIX goes from 5.30 to 4.42 MB and the installed extension from 12 to 6 MB on disk. The worker decodes them in parallel and uses a font only if its checksum equals the one in the manifest; the font bytes are identical after decoding. Starting the engine takes about 20 ms longer.
- The Marketplace page was rewritten: a hero screenshot, what you get, light and dark themes, supported formats, how it stays safe, requirements, settings and commands.

## 0.1.1

- The repository has no tag and no version change for 0.1.1, so its content is not recorded separately; whatever it contained is part of 0.1.2.

## 0.1.0 (2026-11-14, pre-release)

- First version: Word, Excel, PowerPoint, PDF, VectorCraft and design (FigCraft, Figma `.fig`) files open read-only in VS Code, with the same viewer as the ViewDocs desktop app.
- A custom read-only editor per file; binary formats open by default, text-like formats (`txt`, `md`, `html`, `csv`, `tsv`, `rtf`, VectorCraft, FigCraft) through *Open With…* or *Open Preview to the Side*.
- Paged Word and PDF view, sheet grid, slides and slide show, vector and design canvases, search, outline, thumbnails, zoom, go to, properties and copy.
- *Search Open Documents* across every open tab.
- The document engine runs in a worker thread: a damaged or hostile file costs that worker, never the VS Code extension host. It restarts by itself and stops after five minutes without a document.
- Follows the VS Code colour theme (light, dark, high contrast), or a pinned light or dark theme.
- Declares support for untrusted workspaces, virtual file systems and remote windows (the extension runs on the local side and reads files through VS Code's file system). Documents open from a virtual file system; remote windows and Restricted Mode have not been checked yet. No telemetry, no network, no editing, no saving.
