# Doc Viewer

Open **Word, Excel, PowerPoint, PDF, VectorCraft and design files** (FigCraft, Figma `.fig`) in a VS Code tab, with the same viewer as the ViewDocs desktop app.

**View only.** Doc Viewer never edits, saves or exports a document, never writes next to it, and sends nothing anywhere: no telemetry, no network, no account.

Today VS Code says *"The file is not displayed in the text editor because it is either binary or uses an unsupported text encoding"* for a `.docx`, `.xlsx`, `.pptx` or `.fig`. With Doc Viewer those files simply open.

## What you can open

| | Formats |
|---|---|
| Word and text | `docx` `docm` `dotx` `dotm` `doc` `dot` `odt` `rtf` `html` `htm` `md` `txt` |
| Excel | `xlsx` `xlsm` `xltx` `xlsb` `xls` `ods` `csv` `tsv` |
| PowerPoint | `pptx` `ppsx` `potx` |
| PDF | `pdf` |
| Vector and design | `vectorcraft` `drawcraft` `figcraft` `fig` |

Binary formats open in Doc Viewer by default. Text-like formats (`txt`, `md`, `html`, `csv`, `tsv`, `rtf`, VectorCraft and FigCraft files) stay in VS Code's text editor; choose **Open With… → Doc Viewer**, or **Doc Viewer: Open Preview to the Side**, to see them as documents.

## What the viewer does

- Paged Word and PDF view with thumbnails, outline, zoom, fit width or page, go to page and find
- Spreadsheet grid with sheet tabs, frozen rows, cell details and charts
- Slides, speaker notes, a slide grid and a full-screen slide show
- Vector and design canvases with their artboards and screens
- **Search Open Documents** across every open tab (`Ctrl/⌘ Shift+F` inside a Doc Viewer editor)
- Password-protected Word, Excel and PDF files (the password is asked in the editor and never stored)
- A reload banner when the file changes on disk, and clear messages for damaged or too-large files, with **Reopen with Text Editor**
- Light, dark and high-contrast themes, following VS Code (or pinned with `docViewer.theme`)

Press `F1` and type *Doc Viewer* for every command. In a Doc Viewer editor, `Ctrl/⌘ K` opens the document palette and *Keyboard Shortcuts* lists the keys.

## Safe by design

A document is untrusted input. It is parsed in a separate worker thread, never on the thread that runs your other extensions: a damaged or hostile file costs that worker, which restarts by itself. Limits apply to size, pages and memory; links are checked (only `http`, `https` and `mailto`, after a confirmation); nothing a document references is fetched or run. The editor page has a strict content security policy and never sees a file path.

Reads files through VS Code's file system, so a file of a **virtual file system** opens like a local one. The extension declares support for **restricted (untrusted) workspaces** and **remote windows** (SSH, WSL, Dev Containers), where it runs on the local side; both are pre-release and have not been checked on real remote and restricted setups yet.

## Settings

| Setting | Default | What it does |
|---|---|---|
| `docViewer.theme` | `followVSCode` | `followVSCode`, `light` or `dark` |
| `docViewer.engine.memoryLimitMb` | `3072` | Heap limit of the document engine; a document that needs more ends the engine, not VS Code |
| `docViewer.engine.idleStopSeconds` | `300` | Stop the engine after this long without an open document (`0`: never) |
| `docViewer.engine.hangTimeoutSeconds` | `30` | Restart an engine that stays silent this long while busy |

View preferences (sidebar, status bar, review markup, paper) are remembered by the viewer itself.

## Commands

*Open File…*, *Open Preview to the Side*, *Reopen with Text Editor*, *Search Open Documents*, *Find*, *Go to Page…*, *Zoom In / Out*, *Actual Size*, *Fit Width / Page*, *Toggle Sidebar*, *Show Outline*, *Start Slide Show*, *Document Properties*, *Keyboard Shortcuts*, *Reload from Disk*, *Restart Engine*, *Show Logs*, *About*.

## Licence

The licence of the ViewDocs project is still to be decided; see `LICENSE`. The bundled fonts (Carlito, Caladea, Liberation) are under their own open licences, listed in the extension's `dist/fonts/licenses` folder.
