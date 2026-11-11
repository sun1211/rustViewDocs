# Design

`viewdocs-design-system.html` is the design source: tokens, components and screens for the viewer. The implementation
follows it in `@viewdocs/tokens` (checked value for value by `[F-UI-02]`), `@viewdocs/ui-dom` (one component per design
component, same names and class names) and `apps/desktop`.

## Deliberate deviations (each is a decision, not an omission)

| Design says | Implementation | Why |
|---|---|---|
| More menu lists "Download original" | not offered | the viewer has no export or save path (convention §0.3, design principle 6) |
| More menu lists "Print" | not offered | printing is a later phase (`Printer` interface, Phase 7); capability `print` is "none" |
| Word More menu has "Rotate view" | replaced by "Show markup", "Show field codes" and "Paper" | those are the Word view options the engine supports (WordCraft `RenderOptions`) |
| "Open state of the sidebar is remembered" | `showSidebar` in `settings.json` for Word and PowerPoint; Excel starts closed each time | the design gives Excel a hidden-by-default sidebar |
| FileChip click opens "file info popover" | a modal "Document properties" with the list of other open files | the design's `DocumentTabs` strip is the way to switch; the modal keeps the list and the close action |
| Components are placeholders drawn from HTML | pages, slides and cells are drawn from the engine (bitmaps on canvas, a canvas grid painter) | design: "this component is a placeholder; the engine paints real content" |
| Icons are hand-drawn placeholders | the same paths, drawn in code | no icon source exists in the repository (convention §11.7) |
| Font not bundled | Inter when installed, otherwise the system font | design "Type" |

## Components added to the design sheet after its first export

They are in `viewdocs-design-system.html` now (cards `DocumentTabs`, `ConfirmModal`, `Toast`), and `[F-UI-17]` keeps the app stylesheet equal to the design's rule by rule.
One rule is the app's own addition, mirrored into the design file so the two stay identical: `.vd-tabstrip .vd-tip` anchors the tooltip of the "+" to the right so it can never widen the page at phone width (`[F-DESK-175]`).

| Component | What it is |
|---|---|
| `DocumentTabs` | One tab per open file (format icon, name, close ×, dot when the file changed on disk, spinner tab while opening), "+" after the last tab. Active tab = accent tint. Keys: Ctrl/⌘ W close, Ctrl/⌘ Tab / Shift+Tab switch, Ctrl/⌘ T open; middle click closes. Closing selects the tab that slides into its place (core `features/tabs`) |
| `Toast` / `NotificationStack` | ShareX-style feedback in the bottom-right corner: level badge (success, info, warning, error), optional title, message, one action ("Try again"), close, countdown edge that pauses on hover or focus. Repeats fold into "×n"; at most four cards (core `features/notifications`). Errors stay 9 s, success 3 s |
| `ConfirmModal` | Badge (info, caution, danger) + title, one-sentence message, a detail box for the subject (URL, file name and size), a hint line, Cancel and a named primary action. The safe button has the focus. Used by the link and large-file questions; the password, warnings, properties and shortcut dialogs share the badge |

## Responsive behaviour

| Width | Behaviour (implemented) |
|---|---|
| ≥ 1200 px | full layout, sidebar beside the canvas |
| 768–1199 px | sidebar is a drawer over a scrim; Fit options merge into the zoom dropdown |
| < 768 px | top bar keeps toggle, name, page box, search, more; floating page indicator; no zoom controls (pinch) |

## Mobile group (added to the design sheet)

The sheet has a "Mobile" group with 390 px phone frames: `MobileScreen` (Word), `MobileExcelScreen`, `MobileSlidesScreen`, `MobileSearchScreen`, `MobileDrawerScreen`, `MobileMenuScreen`, `MobileHomeScreen`, and the parts they use: `BottomSheet` (the More menu on phones), `MobileSearchBar` and `MobileNav` (slides: previous, position, next, all slides, Present). Phone rules: 44 px touch targets, no zoom buttons or page arrows (swipe and pinch), the sidebar is a drawer over the scrim, the sheet tabs scroll. The `.vd-sheet`, `.vd-search--mobile`, `.vd-mnav` and `.vd-mobile` rules are in the design sheet and mirrored into `viewdocs.css` (`[F-UI-17]`).
