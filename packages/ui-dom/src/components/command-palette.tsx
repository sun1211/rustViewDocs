// The command palette (Ctrl/Cmd+K) and the content search (Ctrl/Cmd+Shift+F): one field over commands, open documents, recent
// files and the text of every open document. It draws what `logic/palette` and core's hybrid search decided; choosing a row
// hands the action to the app shell. Highlights are spans of plain text, never HTML.
import { useEffect, useMemo, useState, type KeyboardEvent, type ReactElement } from "react";
import type { RecentFile, SearchSignal, SearchScope, TextRange } from "@viewdocs/core/domain";
import type { ViewerDocument } from "@viewdocs/core/services";
import { useWorkspaceSearch, type WorkspaceSearchState } from "@viewdocs/react";
import { useElement } from "../dom-hooks.js";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import { classNames } from "../logic/class-names.js";
import { buildSections, flattenSections, moveActive, statusLines, textParts, type CommandContext, type PaletteAction, type PaletteMode, type PaletteRow, type PaletteSection } from "../logic/palette.js";

/** Content is always searched across every open document. */
const ALL_DOCUMENTS: SearchScope = { kind: "all" };
const LIST_ID = "palette-list";

/** Props of the palette. */
export interface CommandPaletteProps {
  readonly mode: PaletteMode;
  readonly documents: readonly ViewerDocument[];
  readonly activeId: string | undefined;
  readonly recents: readonly RecentFile[];
  readonly commands: CommandContext;
  /** Called with the chosen row's action; the shell closes the palette and does it. */
  readonly onRun: (action: PaletteAction) => void;
  readonly onClose: () => void;
}

/** The palette: field, grouped list, notes and key hints. */
export function CommandPalette(props: CommandPaletteProps): ReactElement {
  // Layout: scrim, panel, field, list (sections of rows), notes
  // The query and the highlighted row are the palette's own state; everything else is derived
  const { mode, onRun, onClose } = props;
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const [input, inputRef] = useElement<HTMLInputElement>();
  // Text hits come from core's hybrid search over every open document; the other groups are ranked locally
  const search = useWorkspaceSearch(query, ALL_DOCUMENTS, true);
  const sections = useMemo(
    () => buildSections({ mode, query, documents: props.documents, activeId: props.activeId, recents: props.recents, commands: props.commands, hits: search.hits }),
    [mode, query, props.documents, props.activeId, props.recents, props.commands, search.hits],
  );
  const rows = useMemo(() => flattenSections(sections), [sections]);
  // The highlighted row stays inside the list when results shrink
  const index = Math.min(active, Math.max(0, rows.length - 1));

  // The field has the focus as soon as the palette opens
  useEffect(() => { input?.focus(); }, [input]);
  // The highlighted row scrolls into view when the arrows move it
  useEffect(() => { document.getElementById(rowDomId(index))?.scrollIntoView({ block: "nearest" }); }, [index, rows]);

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>): void => {
    // The highlighted row is `index`; wrapping is core-free arithmetic in `moveActive`
    // Arrows move through the rows (wrapping), Enter chooses, Escape and Ctrl/Cmd+K close
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      setActive(moveActive(index, event.key === "ArrowDown" ? 1 : -1, rows.length));
    } else if (event.key === "Enter") {
      event.preventDefault();
      const row = rows[index];
      if (row) onRun(row.action);
    } else if (event.key === "Escape" || ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k")) {
      // The field handled it: the window-level keys must not see it too (they would toggle the palette open again)
      event.preventDefault();
      event.stopPropagation();
      onClose();
    }
  };
  const handleChange = (value: string): void => {
    // A new query starts at the first row
    setQuery(value);
    setActive(0);
  };

  return (
    <div className="vd-scrim vd-scrim--top" data-testid="palette-scrim">
      <div className="vd-palette" role="dialog" aria-modal="true" aria-label={t("ui.palette.label")} data-testid="palette" data-mode={mode}>
        <div className="vd-palette__field">
          <Icon name="search" />
          <input
            ref={inputRef}
            className="vd-palette__input"
            role="combobox"
            aria-expanded="true"
            aria-controls={LIST_ID}
            aria-activedescendant={getActiveDescendant(rows, index)}
            aria-label={t("ui.palette.label")}
            placeholder={getPlaceholder(mode)}
            value={query}
            onChange={(e) => { handleChange(e.target.value); }}
            onKeyDown={handleKeyDown}
            data-testid="palette-input"
          />
        </div>
        <div className="vd-palette__list" role="listbox" id={LIST_ID} aria-label={t("ui.palette.label")} data-testid="palette-list">
          {renderSections(sections, index, onRun, setActive)}
          {renderEmpty(rows.length, query, mode, search)}
        </div>
        {renderMore(search)}
        <div className="vd-palette__foot">
          {renderStatus(search)}
          <span className="vd-palette__hint">{t("ui.palette.hint")}</span>
        </div>
      </div>
    </div>
  );
}

/** The placeholder of the field for each palette. */
function getPlaceholder(mode: PaletteMode): string {
  return mode === "content" ? t("ui.palette.placeholder-content") : t("ui.palette.placeholder-all");
}

/** The DOM id of a row, so the field can name the highlighted one for assistive technology. */
function rowDomId(index: number): string {
  return `palette-opt-${index}`;
}

/** `aria-activedescendant`: the highlighted row's id, or nothing when the list is empty. */
function getActiveDescendant(rows: readonly PaletteRow[], index: number): string | undefined {
  if (rows.length === 0) return undefined;
  return rowDomId(index);
}

/** Every section with its label and rows; row numbers run through all sections so the arrows walk them as one list. */
function renderSections(sections: readonly PaletteSection[], active: number, onRun: (action: PaletteAction) => void, onHover: (index: number) => void): ReactElement[] {
  // The running offset turns a row's place in its section into its place in the whole list
  // Each group is a labelled region (role=group), so assistive technology reads "Commands", "Open documents"…
  let offset = 0;
  return sections.map((section) => {
    // This section's first row is `start` in the whole list
    const start = offset;
    offset += section.rows.length;
    // The group is drawn with its label; its rows know their place in the whole list
    return (
      <div key={section.group} className="vd-palette__group" role="group" aria-label={section.label} data-testid={`palette-group-${section.group}`}>
        <div className="vd-palette__label" aria-hidden="true">{section.label}</div>
        {section.rows.map((row, i) => <PaletteRowView key={row.id} row={row} index={start + i} active={start + i === active} onRun={onRun} onHover={onHover} />)}
      </div>
    );
  });
}

/** Props of a row. */
interface PaletteRowViewProps {
  readonly row: PaletteRow;
  readonly index: number;
  readonly active: boolean;
  readonly onRun: (action: PaletteAction) => void;
  readonly onHover: (index: number) => void;
}

/** One row: icon, title (or document name) with matches marked, detail, excerpt, signal badges, shortcut. */
function PaletteRowView({ row, index, active, onRun, onHover }: PaletteRowViewProps): ReactElement {
  // The row is a listbox option: the field keeps the keyboard focus and names the highlighted option
  // Moving the mouse highlights a row and a click chooses it, like Enter on the highlighted one
  // The row holds an icon, a text column (name, place, excerpt), then the badges and the shortcut
  return (
    <div
      id={rowDomId(index)}
      className={getRowClass(active)}
      role="option"
      aria-selected={active}
      onMouseMove={() => { onHover(index); }}
      onClick={() => { onRun(row.action); }}
      data-testid="palette-row"
      data-group={row.group}
      data-row={row.id}
    >
      <Icon name={row.icon} />
      <div className="vd-palette__body">
        <div className="vd-palette__title">
          <span className="vd-palette__name">{renderMarked(row.title, row.titleMarks)}</span>
          {renderDetail(row.detail)}
        </div>
        {renderSnippet(row)}
      </div>
      {renderSignals(row.signals)}
      {renderShortcut(row.shortcut)}
    </div>
  );
}

/** The row's class: highlighted rows get the accent tint (and `aria-selected`, so it is not colour alone). */
function getRowClass(active: boolean): string {
  return classNames("vd-palette__row", active && "is-active");
}

/** Text with the matched ranges in `<mark>`; every piece is a React text child, so nothing is ever parsed as markup. */
function renderMarked(text: string, marks: readonly TextRange[]): ReactElement[] {
  return textParts(text, marks).map((part, i) => renderPart(part.text, part.marked, i));
}

/** One piece of text, marked or plain. */
function renderPart(text: string, marked: boolean, key: number): ReactElement {
  if (marked) return <mark key={key} className="vd-palette__mark">{text}</mark>;
  return <span key={key}>{text}</span>;
}

/** The location of a hit or the kind of a document. */
function renderDetail(detail: string | undefined): ReactElement | undefined {
  if (detail === undefined) return undefined;
  return <span className="vd-palette__detail" data-testid="palette-detail">{detail}</span>;
}

/** The excerpt of a content hit, with ellipses where it was cut. */
function renderSnippet(row: PaletteRow): ReactElement | undefined {
  // Only content hits have an excerpt
  const snippet = row.snippet;
  if (snippet === undefined) return undefined;
  // The excerpt may start or end mid-sentence: the ellipses say so
  return (
    <div className="vd-palette__snippet" data-testid="palette-snippet">
      {renderEllipsis(snippet.cutBefore)}
      {renderMarked(snippet.text, snippet.marks)}
      {renderEllipsis(snippet.cutAfter)}
    </div>
  );
}

/** "…" at a cut edge of an excerpt. */
function renderEllipsis(cut: boolean): ReactElement | undefined {
  if (!cut) return undefined;
  return <span aria-hidden="true">…</span>;
}

/** Small badges for the signals that found a hit (title: all of them, so the badge is explained). */
function renderSignals(signals: readonly SearchSignal[]): ReactElement | undefined {
  if (signals.length === 0) return undefined;
  // Badges are text ("Exact", "Words", "Similar"), not colours alone; the title explains all of them
  const names = signals.map((s) => t(`ui.palette.signal-${s}`));
  // The title spells out what each badge means for anyone who cannot see the small text
  return (
    <span className="vd-palette__signals" title={t("ui.palette.signal-title", { signals: names.join(", ") })} data-testid="palette-signals">
      {names.map((name) => <span key={name} className="vd-palette__badge">{name}</span>)}
    </span>
  );
}

/** The command's shortcut. */
function renderShortcut(shortcut: string | undefined): ReactElement | undefined {
  if (shortcut === undefined) return undefined;
  return <kbd className="vd-palette__kbd">{shortcut}</kbd>;
}

/** What the list says when there is nothing in it: a hint before typing, "No results" after a finished search. */
function renderEmpty(rowCount: number, query: string, mode: PaletteMode, search: WorkspaceSearchState): ReactElement | undefined {
  if (rowCount > 0) return undefined;
  // Nothing typed: say what the field searches
  if (query.trim() === "") return <p className="vd-palette__empty" data-testid="palette-empty">{getEmptyText(mode)}</p>;
  // A search still running may yet find something: do not claim there is nothing
  if (search.searching) return undefined;
  return <p className="vd-palette__empty" data-testid="palette-none">{getNoneText(mode)}</p>;
}

/** What the empty list says before anything is typed. */
function getEmptyText(mode: PaletteMode): string {
  return mode === "content" ? t("ui.palette.empty-content") : t("ui.palette.empty");
}

/** What the list says after a search that found nothing. */
function getNoneText(mode: PaletteMode): string {
  return mode === "content" ? t("ui.palette.none-content") : t("ui.palette.none");
}

/** "Show more results", when the pool holds more than is shown. */
function renderMore(search: WorkspaceSearchState): ReactElement | undefined {
  if (!search.canShowMore) return undefined;
  return <button type="button" className="vd-palette__more" onClick={search.showMore} data-testid="palette-more">{t("ui.palette.more")}</button>;
}

/** The notes line(s): progress, failure, limits. */
function renderStatus(search: WorkspaceSearchState): ReactElement | undefined {
  const lines = statusLines(search);
  if (lines.length === 0) return undefined;
  return <span className="vd-palette__status" role="status" data-testid="palette-status">{lines.join(" · ")}</span>;
}
