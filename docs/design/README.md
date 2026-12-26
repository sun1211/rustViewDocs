# Design

`viewdocs-design-system.html` is the design source: tokens, components and screens for the viewer. `crates/ui-kit`
follows it: `theme/tokens.rs` (checked value for value by `[F-UI-02]`) and `style/` (one table per rule, same names).

**Revision 2** (floating panels on a cool canvas, near-black `action`, brand gradient) is implemented. `[F-UI-02]` compares the colour tokens
with the design's token export **and** every custom property of its `:root` and dark blocks (scales, sizes, fonts, `--brand-gradient`) with
the tokens of the app; `[F-UI-17]` compares every `.vd-*` rule and declaration of the design stylesheet with the style tables. After changing the
design file, update `theme/tokens.rs` and `style/rules.rs` until both pass (`cargo xtask design`).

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
| Drawer is a `.vd-drawer` wrapper around the sidebar | the sidebar itself is the drawer (`.vd-sidebar.is-drawer`), styled to the same result: full height, flat, panel colour, round on the right (`.vd-drawer` and `.vd-drawer .vd-sidebar` are still in the stylesheet for `[F-UI-17]`) | one element, so the thumbnail list's scroll and the outline state survive crossing the 1200 px breakpoint; the E2E ids (`sidebar`, `is-drawer`) stay valid |
| Phone bars are flat through the `.vd-mobile` class | below 768 px a media query gives the top bar, search bar and banner the same flat, full-width look (margin 0, bottom hairline, no radius or shadow) | the desktop app has no phone frame to put the class on; the class would also switch on 44 px controls and hide the pager arrows, which the desktop app does not do |
| Format hues "name the file type" | the five `hue-*` tokens exist (and feed the gradient); icons are not tinted | the design's own components do not tint icons; the hues appear only on its cover |
| The file-changed banner is not in the design | a floating panel under the top bar (8 px margin, `radius-lg`, hairline) | the strip that was flat under a flat bar would look pasted on under a floating one |
| The command palette is not in the design | `radius-xl` and `shadow-modal`, like a modal | it is a dialog layer |

## Components added to the design sheet after its first export

They are in `viewdocs-design-system.html` now (cards `DocumentTabs`, `ConfirmModal`, `Toast`), and `[F-UI-17]` keeps the app stylesheet equal to the design's rule by rule.
One rule is the app's own addition, mirrored into the design file so the two stay identical: `.vd-tabstrip .vd-tip` anchors the tooltip of the "+" to the right so it can never widen the page at phone width (`[F-DESK-175]`).

| Component | What it is |
|---|---|
| `DocumentTabs` | One tab per open file (format icon, name, close ×, dot when the file changed on disk, spinner tab while opening), "+" after the last tab. Each tab is a pill on the canvas; the active one wears the brand gradient (the design's one exception to the accent-tint rule), the "+" is a round pill, and the strip is 48 px (8 px gap, 40 px pills). The active pill is scrolled fully into view, also after the window is resized. Keys: Ctrl/⌘ W close, Ctrl/⌘ Tab / Shift+Tab switch, Ctrl/⌘ T open; middle click closes. Closing selects the tab that slides into its place (core `features/tabs`) |
| `Toast` / `NotificationStack` | ShareX-style feedback in the bottom-right corner: level badge (success, info, warning, error), optional title, message, one action ("Try again"), close, countdown edge that pauses on hover or focus. Repeats fold into "×n"; at most four cards (core `features/notifications`). Errors stay 9 s, success 3 s |
| `ConfirmModal` | Badge (info, caution, danger) + title, one-sentence message, a detail box for the subject (URL, file name and size), a hint line, Cancel and a named primary action. The safe button has the focus. Used by the link and large-file questions; the password, warnings, properties and shortcut dialogs share the badge |

## Responsive behaviour

| Width | Behaviour (implemented) |
|---|---|
| ≥ 1200 px | full layout, sidebar beside the canvas |
| 768–1199 px | sidebar is a drawer over a scrim; Fit options merge into the zoom dropdown |
| < 768 px | top bar keeps toggle, name, page box, search, more, flat and full width; floating page indicator; no zoom controls (pinch) |
