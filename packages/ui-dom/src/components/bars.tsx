// Search bar, go-to popover, cell bar, sheet tabs, notes strip, status bar, loading bar, page indicator, toast and banner.
import { useEffect, useState, type KeyboardEvent, type ReactElement, type ReactNode } from "react";
import { clipFormulaText, type NotificationLevel } from "@viewdocs/core/features";
import type { SheetSummary } from "@viewdocs/core/domain";
import { useElement } from "../dom-hooks.js";
import { Icon, type IconName } from "../icons/icon.js";
import { t } from "../i18n.js";
import { classNames } from "../logic/class-names.js";
import { Button } from "./button.js";
import { IconButton } from "./icon-button.js";

/** Props of the search bar (design "SearchBar"). */
export interface SearchBarProps {
  readonly query: string;
  readonly matchCase: boolean;
  readonly total: number;
  /** 0-based position of the current hit, -1 when none. */
  readonly position: number;
  readonly searching: boolean;
  /** Excel names the sheet of the current hit. */
  readonly where: string | undefined;
  /** Spellings of words of this document that are close to the query, offered when nothing was found. */
  readonly suggestions?: readonly string[] | undefined;
  readonly onSuggestion?: ((query: string) => void) | undefined;
  readonly onQuery: (query: string) => void;
  readonly onMatchCase: (matchCase: boolean) => void;
  readonly onNext: () => void;
  readonly onPrevious: () => void;
  readonly onClose: () => void;
}

/** 44 px bar under the top bar: field, "n of m", previous/next, match case, close. */
export function SearchBar(props: SearchBarProps): ReactElement {
  // Layout: icon, field, count, previous/next, match case, spacer, close
  // Keys in the field drive the search without leaving it
  const { query, matchCase, onQuery, onMatchCase, onNext, onPrevious, onClose } = props;
  const [input, inputRef] = useElement<HTMLInputElement>();
  // Focus and select the field when the bar opens, like every find bar
  useEffect(() => { input?.focus(); input?.select(); }, [input]);
  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>): void => {
    // Enter steps through the hits, Shift+Enter backwards; Escape closes
    if (event.key === "Enter") { event.preventDefault(); if (event.shiftKey) onPrevious(); else onNext(); }
    if (event.key === "Escape") { event.preventDefault(); onClose(); }
  };
  return (
    <div className="vd-search" role="search" data-testid="search-bar">
      <Icon name="search" />
      <input
        ref={inputRef}
        className="vd-search__field"
        value={query}
        placeholder={t("ui.search.placeholder")}
        aria-label={t("ui.search.placeholder")}
        onChange={(e) => { onQuery(e.target.value); }}
        onKeyDown={handleKeyDown}
        data-testid="search-input"
      />
      <span className={getCountClass(props)} role="status" data-testid="search-count">{getCountText(props)}</span>
      {renderSuggestions(props)}
      <IconButton icon="up" label={t("ui.search.previous")} shortcut="Shift+Enter" onClick={onPrevious} disabled={props.total === 0} testId="search-previous" />
      <IconButton icon="down" label={t("ui.search.next")} shortcut="Enter" onClick={onNext} disabled={props.total === 0} testId="search-next" />
      <label className="vd-check">
        <input type="checkbox" checked={matchCase} onChange={(e) => { onMatchCase(e.target.checked); }} data-testid="search-match-case" />
        {t("ui.search.match-case")}
      </label>
      <span className="vd-topbar__spacer" />
      <IconButton icon="close" label={t("ui.search.close")} shortcut="Esc" onClick={onClose} testId="search-close" />
    </div>
  );
}

/** "Did you mean: renewal": the document's own close words, as buttons that run the corrected search (only after "No results"). */
function renderSuggestions(p: SearchBarProps): ReactElement | undefined {
  // Suggestions are optional: callers that do not offer them pass nothing
  const list = p.suggestions ?? [];
  // They belong to the "No results" note: while there are hits or a search runs they would only be noise
  if (list.length === 0 || !showsNone(p)) return undefined;
  return (
    <span className="vd-search__suggest" data-testid="search-suggestions">
      <span>{t("ui.search.suggest")}</span>
      {list.map((text) => <button key={text} type="button" className="vd-search__suggestion" onClick={() => { p.onSuggestion?.(text); }} data-testid="search-suggestion">{text}</button>)}
    </span>
  );
}

/** "No results" is shown in the danger colour, never by colour alone. */
function getCountClass(p: SearchBarProps): string {
  return classNames("vd-search__count", "vd-tabnum", showsNone(p) && "is-none");
}

/** True when a finished search found nothing. */
function showsNone(p: SearchBarProps): boolean {
  return p.query.trim() !== "" && !p.searching && p.total === 0;
}

/** "3 of 17", "No results", or nothing while the query is empty. */
function getCountText(p: SearchBarProps): string {
  // Nothing to say before the user typed a query
  if (p.query.trim() === "") return "";
  if (showsNone(p)) return t("ui.search.none");
  if (p.total === 0) return "";
  const count = t("ui.search.count", { current: p.position + 1, total: p.total });
  return p.where === undefined ? count : `${count} ${t("ui.search.in-sheet", { sheet: p.where })}`;
}

/** Props of the go-to popover (design "GoToPopover"). */
export interface GoToPopoverProps {
  readonly noun: "page" | "slide" | "cell";
  readonly initial: string;
  /** Returns false when the text does not name a valid target. */
  readonly onSubmit: (text: string) => boolean;
  readonly onClose: () => void;
}

/** Ctrl+G: one field and a primary Go. Invalid input shakes the field and resets it. */
export function GoToPopover({ noun, initial, onSubmit, onClose }: GoToPopoverProps): ReactElement {
  // The field is focused by the effect below; the layout is title, field and primary button
  // Invalid input does not close the popover
  const [text, setText] = useState(initial);
  const [invalid, setInvalid] = useState(false);
  const [input, inputRef] = useElement<HTMLInputElement>();
  // Focus the field when the popover opens
  useEffect(() => { input?.focus(); input?.select(); }, [input]);
  const submit = (): void => {
    // A valid target closes the popover; an invalid one shakes for 150 ms and clears the field
    if (onSubmit(text)) { onClose(); return; }
    setInvalid(true);
    setText("");
    setTimeout(() => { setInvalid(false); }, 150);
  };
  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>): void => {
    if (event.key === "Enter") submit();
    if (event.key === "Escape") onClose();
  };
  return (
    <div className="vd-popover" role="dialog" aria-label={t(`ui.goto.${noun}`)} style={{ position: "absolute", top: 8, left: "50%", transform: "translateX(-50%)", zIndex: 40 }} data-testid="goto-popover">
      <div className="vd-popover__title">{t(`ui.goto.${noun}`)}</div>
      <div className="vd-popover__row">
        <input
          ref={inputRef}
          className={getGoToFieldClass(invalid)}
          value={text}
          aria-label={noun}
          placeholder={t(`ui.goto.${noun}-placeholder`)}
          onChange={(e) => { setText(e.target.value); }}
          onKeyDown={handleKeyDown}
          data-testid="goto-input"
        />
        <Button primary onClick={submit} testId="goto-submit">{t("ui.goto.go")}</Button>
      </div>
    </div>
  );
}

/** The field shakes on invalid input. */
function getGoToFieldClass(invalid: boolean): string {
  return classNames(invalid && "vd-pageinput", invalid && "is-invalid");
}

/** Props of the cell bar (design "CellBar"). */
export interface CellBarProps {
  readonly address: string;
  /** The formula, or the raw value when the cell has none. */
  readonly formula: string;
  readonly onGoTo: () => void;
}

/** 32 px row for Excel: address box (Go to) and the read-only formula; the toggle grows it to show the whole text. */
export function CellBar({ address, formula, onGoTo }: CellBarProps): ReactElement {
  // The address box doubles as the Go to entry
  // The formula sits in a text area so it has a caret: arrow keys, Home/End and Shift+arrows move and select, the mouse selects, and Ctrl/Cmd+A and Ctrl/Cmd+C work
  // Collapsed it is one line that scrolls sideways; expanded it wraps and shows several lines (the state stays across cells, like Excel)
  const [expanded, setExpanded] = useState(false);
  const [field, fieldRef] = useElement<HTMLTextAreaElement>();
  const toggle = (): void => { setExpanded((open) => !open); };
  // Why not `readOnly`: Chromium does not move the caret by keyboard in a read-only field, so the field is editable to the browser and every edit is refused
  useEffect(() => blockEdits(field), [field]);
  return (
    <div className={getCellBarClass(expanded)} data-testid="cell-bar">
      <button type="button" className="vd-cellbar__addr" aria-label={t("ui.cell.address")} onClick={onGoTo} data-testid="cell-address">
        {address}
        <Icon name="down" size={14} />
      </button>
      <span className="vd-cellbar__fx">fx</span>
      <textarea
        ref={fieldRef}
        className="vd-cellbar__formula"
        rows={1}
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        inputMode="none"
        aria-readonly="true"
        value={clipFormulaText(formula)}
        onChange={ignoreEdit}
        aria-label={t("ui.cell.formula")}
        data-testid="cell-formula"
      />
      <button type="button" className="vd-cellbar__toggle" aria-label={getToggleLabel(expanded)} aria-expanded={expanded} title={getToggleLabel(expanded)} onClick={toggle} data-testid="cell-formula-toggle">
        <Icon name={getToggleIcon(expanded)} size={14} />
      </button>
      <span className="vd-cellbar__ro">{t("ui.cell.read-only")}</span>
    </div>
  );
}

/** Refuses every change to the formula text (typing, paste, cut, delete, drop, undo); returns the cleanup. */
function blockEdits(field: HTMLTextAreaElement | undefined): (() => void) | undefined {
  // Nothing to guard until the element exists
  if (!field) return undefined;
  // `beforeinput` fires before any edit and is cancelable for all of them except IME composition (the controlled value undoes that one)
  const refuse = (event: Event): void => { event.preventDefault(); };
  field.addEventListener("beforeinput", refuse);
  return () => { field.removeEventListener("beforeinput", refuse); };
}

/** The text area is controlled by the cell, never by the user: a change that slips past `beforeinput` is dropped, and React restores the value. */
function ignoreEdit(): void {
  // Intentionally empty: this viewer never edits (convention §0.3)
}

/** The bar grows to fit the open text area; closed it keeps the fixed 32 px row. */
function getCellBarClass(expanded: boolean): string {
  return classNames("vd-cellbar", expanded && "is-open");
}

/** The toggle offers the action it will take. */
function getToggleLabel(expanded: boolean): string {
  if (expanded) return t("ui.cell.collapse");
  return t("ui.cell.expand");
}

/** Chevron up while the text is open (click closes it), down while it is one line. */
function getToggleIcon(expanded: boolean): IconName {
  if (expanded) return "up";
  return "down";
}

/** Quick statistics shown at the right of the sheet tabs. */
export interface SheetStats {
  readonly sum: string;
  readonly average: string;
  readonly count: string;
}

/** Props of the sheet tabs (design "SheetTabs"). */
export interface SheetTabsProps {
  readonly sheets: readonly SheetSummary[];
  readonly active: number;
  readonly stats: SheetStats | undefined;
  readonly onSelect: (index: number) => void;
}

/** Bottom strip for Excel: scroll buttons, tabs and quick stats. */
export function SheetTabs({ sheets, active, stats, onSelect }: SheetTabsProps): ReactElement {
  // Tabs scroll horizontally when there are many sheets
  const [list, listRef] = useElement<HTMLDivElement>();
  // Scrolling the tab list by a fixed step keeps the buttons simple
  const scrollBy = (dx: number): void => { list?.scrollBy({ left: dx, behavior: "smooth" }); };
  return (
    <div className="vd-sheettabs" data-testid="sheet-tabs">
      <IconButton icon="left" label={t("ui.sheet.scroll-left")} onClick={() => { scrollBy(-160); }} />
      <IconButton icon="right" label={t("ui.sheet.scroll-right")} onClick={() => { scrollBy(160); }} />
      <div className="vd-sheettabs__list" role="tablist" ref={listRef}>
        {sheets.map((sheet, i) => <SheetTab key={`${i}:${sheet.name}`} sheet={sheet} index={i} active={i === active} onSelect={onSelect} />)}
      </div>
      {renderStats(stats)}
    </div>
  );
}

/** One sheet tab. */
function SheetTab({ sheet, index, active, onSelect }: { readonly sheet: SheetSummary; readonly index: number; readonly active: boolean; readonly onSelect: (i: number) => void }): ReactElement {
  // Selected state: accent tint (design "Selected-state rule")
  return (
    <button type="button" role="tab" aria-selected={active} className={getSheetTabClass(sheet, active)} onClick={() => { onSelect(index); }} data-testid="sheet-tab">
      {sheet.name}
    </button>
  );
}

/** Active = accent tint; hidden = italic. */
function getSheetTabClass(sheet: SheetSummary, active: boolean): string {
  return classNames("vd-sheettab", active && "is-active", sheet.visibility !== "visible" && "is-hidden");
}

/** Sum, Average and Count; hidden when nothing is selected. */
function renderStats(stats: SheetStats | undefined): ReactElement | undefined {
  // Stats are formatted by the caller
  // Sum and Average only count numeric cells
  if (!stats) return undefined;
  return (
    <div className="vd-stats" data-testid="sheet-stats">
      <span>{t("ui.stats.sum")}: <b>{stats.sum}</b></span>
      <span>{t("ui.stats.average")}: <b>{stats.average}</b></span>
      <span>{t("ui.stats.count")}: <b>{stats.count}</b></span>
    </div>
  );
}

/** Props of the notes strip (design "NotesPanel"). */
export interface NotesPanelProps {
  readonly open: boolean;
  readonly text: string;
  readonly onToggle: () => void;
}

/** Collapsible read-only speaker notes under the slide. */
export function NotesPanel({ open, text, onToggle }: NotesPanelProps): ReactElement {
  // Collapsed by default; the toggle button owns the state
  // The body is read-only
  return (
    <div className="vd-notes" data-testid="notes-panel">
      <button type="button" className="vd-notes__head" aria-expanded={open} onClick={onToggle} data-testid="notes-toggle">
        <Icon name={getNotesIcon(open)} />
        {t("ui.notes.label")}
      </button>
      {renderNotesBody(open, text)}
    </div>
  );
}

/** The notes, or a hint when the slide has none. */
function getNotesText(text: string): string {
  return text === "" ? t("ui.notes.empty") : text;
}

/** Chevron direction follows the state. */
function getNotesIcon(open: boolean): "down" | "right" {
  return open ? "down" : "right";
}

/** The notes text, or a hint when the slide has none. */
function renderNotesBody(open: boolean, text: string): ReactElement | undefined {
  if (!open) return undefined;
  return <div className="vd-notes__body" data-testid="notes-body">{getNotesText(text)}</div>;
}

/** Props of the status bar (design "StatusBar"). */
export interface StatusBarProps {
  readonly left: string;
  readonly mode: string | undefined;
  readonly zoom: number | undefined;
}

/** 28 px strip: page info at the left, view mode and zoom at the right. */
export function StatusBar({ left, mode, zoom }: StatusBarProps): ReactElement {
  // Left: where you are; right: how it is shown
  // Entries that do not apply to the format are left out
  return (
    <footer className="vd-statusbar" data-testid="status-bar">
      <span data-testid="status-left">{left}</span>
      <span className="vd-statusbar__spacer" />
      {renderStatusText(mode)}
      {renderStatusText(getZoomText(zoom))}
    </footer>
  );
}

/** "125%" for the status bar, if a zoom applies. */
function getZoomText(zoom: number | undefined): string | undefined {
  return zoom === undefined ? undefined : t("ui.status.zoom", { zoom: Math.round(zoom * 100) });
}

/** A right-side status entry, if there is one. */
function renderStatusText(text: string | undefined): ReactElement | undefined {
  if (text === undefined) return undefined;
  return <span>{text}</span>;
}

/** 4 px progress bar under the top bar while a file opens, drawn with the brand gradient (design "LoadingBar"). */
export function LoadingBar({ value }: { readonly value: number | undefined }): ReactElement {
  // The bar is decorative for assistive tech except its role and label
  return (
    <div role="progressbar" aria-label={t("ui.loading")} className="vd-progress" data-testid="loading-bar">
      <i style={getProgressStyle(value)} />
    </div>
  );
}

/** Indeterminate progress sweeps a fixed share; a known value fills that share. */
function getProgressStyle(value: number | undefined): { width: string } {
  return { width: `${value === undefined ? 40 : Math.round(value)}%` };
}

/** Floating "3 / 24" chip on the phone layout (design "PageIndicator"). */
export function PageIndicator({ page, total }: { readonly page: number; readonly total: number }): ReactElement {
  return <span className="vd-pageind vd-tabnum" data-testid="page-indicator">{page} / {total}</span>;
}

/** Props of a toast. Only the message is required; the rest are what a notification adds (ShareX-style feedback). */
export interface ToastProps {
  /** The message. */
  readonly children: ReactNode;
  /** Level: icon, colour and politeness. Absent = "info". */
  readonly tone?: NotificationLevel | undefined;
  /** Bold first line above the message. */
  readonly title?: string | undefined;
  /** How many identical notifications this card stands for; shown as "×n" from 2. */
  readonly count?: number | undefined;
  /** Label and handler of the single action button (for example "Try again"). */
  readonly actionLabel?: string | undefined;
  readonly onAction?: (() => void) | undefined;
  /** Shows the close button when given. */
  readonly onDismiss?: (() => void) | undefined;
}

/** Icon per level: a check for success, "i" for news, a triangle for problems. */
const TOAST_ICONS: Readonly<Record<NotificationLevel, IconName>> = { success: "check", info: "info", warning: "alert", error: "alert" };

/** A notification card (design "Toast"): level icon, optional title, message, action and close. */
export function Toast({ children, tone, title, count, actionLabel, onAction, onDismiss }: ToastProps): ReactElement {
  // The level decides the icon and colour; a card without a level reads as plain information
  const level: NotificationLevel = tone ?? "info";
  // Layout: icon badge, body (title + message), count, action, close
  return (
    <div className={getToastClass(level)} data-testid="toast-card">
      <span className="vd-toast__icon"><Icon name={TOAST_ICONS[level]} /></span>
      <div className="vd-toast__body">
        {renderToastTitle(title)}
        <span className="vd-toast__message">{children}</span>
      </div>
      {renderToastCount(count)}
      {renderToastAction(actionLabel, onAction)}
      {renderToastDismiss(onDismiss)}
    </div>
  );
}

/** Level class: `is-success`, `is-info`, `is-warning` or `is-error` colour the icon badge and the edge. */
function getToastClass(level: NotificationLevel): string {
  return classNames("vd-toast", `is-${level}`);
}

/** The bold title line, when the notification has one. */
function renderToastTitle(title: string | undefined): ReactElement | undefined {
  if (title === undefined) return undefined;
  return <strong className="vd-toast__title" data-testid="toast-title">{title}</strong>;
}

/** "×3" when identical notifications were folded into this card. */
function renderToastCount(count: number | undefined): ReactElement | undefined {
  if (count === undefined || count < 2) return undefined;
  return <span className="vd-toast__count vd-tabnum" title={t("ui.notify.repeated", { count })} data-testid="toast-count">×{count}</span>;
}

/** The single action button of the notification. */
function renderToastAction(label: string | undefined, onAction: (() => void) | undefined): ReactElement | undefined {
  // Both are needed: a label without a handler would be a dead button
  if (label === undefined || onAction === undefined) return undefined;
  return <button type="button" className="vd-toast__action" onClick={onAction} data-testid="toast-action">{label}</button>;
}

/** The close button, when the card can be dismissed. */
function renderToastDismiss(onDismiss: (() => void) | undefined): ReactElement | undefined {
  // Static cards (design sheet) have no handler and so no close button
  if (onDismiss === undefined) return undefined;
  return (
    <button type="button" className="vd-toast__close" aria-label={t("ui.notify.dismiss")} onClick={onDismiss} data-testid="toast-close">
      <Icon name="close" size={14} />
    </button>
  );
}

/** Props of the banner (the "file changed on disk" strip). */
export interface BannerProps {
  readonly text: string;
  readonly action: string;
  readonly onAction: () => void;
  readonly onDismiss: () => void;
}

/** A thin strip under the top bar with one action. */
export function Banner({ text, action, onAction, onDismiss }: BannerProps): ReactElement {
  // One action only: the banner never traps the user
  // It can always be dismissed
  return (
    <div className="vd-banner" role="status" data-testid="banner">
      <Icon name="info" size={16} />
      <span>{text}</span>
      <Button onClick={onAction} testId="banner-action">{action}</Button>
      <span className="vd-spacer" style={{ flex: 1 }} />
      <IconButton icon="close" label={t("ui.dismiss")} onClick={onDismiss} />
    </div>
  );
}
