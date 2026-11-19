# Design

`viewdocs-design-system.html` is the design source: tokens, components and screens for the viewer. The implementation
follows it in `@viewdocs/tokens` (checked value for value by `[F-UI-02]`), `@viewdocs/ui-dom` (one component per design
component, same names and class names) and `apps/desktop`.

**Revision 2** (floating panels on a cool canvas, near-black `action`, brand gradient) is implemented. `[F-UI-02]` compares the colour tokens
with the design's token export **and** every custom property of its `:root` and dark blocks (scales, sizes, fonts, `--brand-gradient`) with
`themeVariables()`; `[F-UI-17]` compares every `.vd-*` rule and declaration of the design stylesheet with `viewdocs.css`. After changing the
design file, update `packages/tokens/src/index.ts` and `viewdocs.css` until both pass.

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

## Mobile group (added to the design sheet)

The sheet has a "Mobile" group with 390 px phone frames: `MobileScreen` (Word), `MobileExcelScreen`, `MobileSlidesScreen`, `MobileSearchScreen`, `MobileDrawerScreen`, `MobileMenuScreen`, `MobileHomeScreen`, and the parts they use: `BottomSheet` (the More menu on phones), `MobileSearchBar` and `MobileNav` (slides: previous, position, next, all slides, Present). Phone rules: 44 px touch targets, no zoom buttons or page arrows (swipe and pinch), the sidebar is a drawer over the scrim, the sheet tabs scroll. The `.vd-sheet`, `.vd-search--mobile`, `.vd-mnav` and `.vd-mobile` rules are in the design sheet and mirrored into `viewdocs.css` (`[F-UI-17]`).

## Settings on the phone home screen (added to the design sheet)

`MobileHomeScreen` has a Settings icon button at the right of its top bar; it opens `SettingsSheet` (shown as `MobileSettingsScreen`). The sheet is built from `Segmented`, `Switch` and `SettingRow` (`.vd-seg`, `.vd-switch`, `.vd-setrow`, `.vd-setgroup`, `.vd-sheet--tall`), which must be mirrored into `viewdocs.css` (`[F-UI-17]`). Every row is an existing stored setting: Theme (`appTheme`, Light or Dark only; the first launch takes the system theme once and saves it), Word page paper (`paper`), Page layout (`layout`), Show markup (`showMarkup`), Show gridlines (`showGridlines`), Show status bar (`showStatusBar`). "Clear recent files" removes names only and asks first (`ConfirmModal`). The About rows use the existing `mobile.settings.*` strings (`about`, `fonts`, `version`); the other labels need new `mobile.json` keys.

## Mobile deviations (`@viewdocs/ui-native`)

The native screens follow the "Mobile" group of the design sheet (390 px frames). Where they differ or add:

- **Touch targets are 44 pt** everywhere (the design's 40 px desktop control grows); the top bar is `topbar-h` (52 pt) plus the status-bar inset, flat and full width.
- **More is a bottom sheet** with 48 pt rows; the row's accessible name carries its value (`Paper, Dark`). The keyboard-shortcut item is left out. Items that
  cycle on desktop still cycle (layout, paper, theme).
- **No zoom buttons or Fit menu on phones:** pinch zooms (the pages preview as a picture while the fingers move and are drawn again at the exact
  scale when the zoom settles). Fit width is the default for Word and PDF, fit page for slides and artboards.
- **The page box is a position chip** ("3 / 24") in the top bar that opens a go-to dialog; a floating "Page 3 of 24" pill shows the place while scrolling.
- **Slides** have the bottom bar (previous, position, next, all slides, Present) and swipe to change slide; the slide show is a full-screen
  layer with controls that hide after 2.5 s. The slide grid is a bottom sheet.
- **Sheets** keep the cell bar and put the sheet tabs along the bottom; quick statistics are not shown on phones.
- **Reduced motion** is respected: the loading bar is a still line.
- **Settings sheet** (`SettingsSheet`, opened by the gear in the home top bar): built from the design's `Segmented`, `Switch` and `SettingRow`. Differences: the **Two pages** chip is offered on a
  tablet only (a phone draws a spread as a column, so a saved spread shows as Continuous there); the paper chips keep the More menu's names (White, Dark, Sepia) instead of the sheet's Light;
  the Page layout chip reads "Single page" as in the More menu; the paper row uses the `file` glyph (the design names `text`, which its `Icon` draws as `file` too); Clear recent files is off
  while the list is empty; the knob slides for 120 ms unless the system asks for reduced motion; the "Bundled fonts" row opens a page listing each family with what it stands in for, its licence and
  its styles; the version is the app's own constant (`src/app-version.ts`, kept equal to the platform projects by `scripts/set-version.mjs`). While a document is open the same settings stay in the More sheet.
- New strings live in `packages/i18n/catalogs/en/mobile.json` (one catalog per feature); icons come from `@viewdocs/tokens` and are drawn with `react-native-svg`.
- **Revision 2 on the phone:** every token flows through `createTheme()` (new radii `xs` and `xl`, the `gradient` stops, display tracking). The primary button is `action` (near-black),
  the others are panel-coloured with a hairline; the bottom sheet is `radius-xl`; the slide bar (`MobileNav`) is a floating card (60 pt, 12 pt from the sides, `radius-xl`, hairline);
  dialogs are `radius-xl` with a 40 pt rounded-square badge; the home and error headlines are the light 24 pt display style over a 64 pt icon tile; the drawer is full height, flat, round on the
  right, with the segmented Thumbs / Outline control; the loading bar is a 4 pt gradient stripe drawn with `react-native-svg` (no new native dependency).
  Not mirrored exactly: `shadow-card` is one React Native shadow (the CSS one has two layers), and the 1 px `outline-offset` of the selected thumbnail has no native equivalent.
