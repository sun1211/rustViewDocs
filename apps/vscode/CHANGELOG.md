# Changelog

All notable changes to Doc Viewer are listed here. The extension follows [Semantic Versioning](https://semver.org/); the first releases are pre-releases.

## 0.1.0 (pre-release)

- First version: Word, Excel, PowerPoint, PDF, VectorCraft and design (FigCraft, Figma `.fig`) files open read-only in VS Code, with the same viewer as the ViewDocs desktop app.
- A custom read-only editor per file; binary formats open by default, text-like formats (`txt`, `md`, `html`, `csv`, `tsv`, `rtf`, VectorCraft, FigCraft) through *Open With…* or *Open Preview to the Side*.
- Paged Word and PDF view, sheet grid, slides and slide show, vector and design canvases, search, outline, thumbnails, zoom, go to, properties and copy.
- *Search Open Documents* across every open tab.
- The document engine runs in a worker thread: a damaged or hostile file costs that worker, never the VS Code extension host. It restarts by itself and stops after five minutes without a document.
- Follows the VS Code colour theme (light, dark, high contrast), or a pinned light or dark theme.
- Declares support for untrusted workspaces, virtual file systems and remote windows (the extension runs on the local side and reads files through VS Code's file system). Documents open from a virtual file system; remote windows and Restricted Mode have not been checked yet. No telemetry, no network, no editing, no saving.
