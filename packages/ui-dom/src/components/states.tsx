// Home, error and skeleton states (design "EmptyState", "ErrorState"): quiet, no promos, no cloud.
import { useMemo, useState, type DragEvent, type ReactElement } from "react";
import type { DocumentKind, RecentFile } from "@viewdocs/core/domain";
import type { ErrorDescription } from "@viewdocs/core/errors";
import { Icon, getKindIcon, type IconName } from "../icons/icon.js";
import { t } from "../i18n.js";
import { classNames } from "../logic/class-names.js";
import { describeErrorParams, describeRecents, formatKindLabel } from "../logic/format.js";
import { filterRecents } from "../logic/palette.js";
import { Button } from "./button.js";

/** Props of the home state. */
export interface EmptyStateProps {
  readonly recents: readonly RecentFile[];
  /** A file is being dragged over the window. */
  readonly over: boolean;
  readonly now: number;
  readonly onOpen: () => void;
  readonly onOpenRecent: (sourceId: string) => void;
  readonly onClearRecents: () => void;
}

/** Number of recent files listed on the home screen (design: "five recent files"). */
export const HOME_RECENT_LIMIT = 5;
/** Matches listed while the recent files are filtered (the filter exists to reach the ones the list of five hides). */
export const FILTERED_RECENT_LIMIT = 8;

/** Big dashed drop zone with "Open file", the supported formats and the recent list. */
export function EmptyState({ recents, over, now, onOpen, onOpenRecent, onClearRecents }: EmptyStateProps): ReactElement {
  // One dashed zone with the three calls to action
  // The recent list follows only when there are recent files
  return (
    <div className="vd-state" data-testid="empty-state">
      <div className={getDropClass(over)}>
        <div className="vd-state__icon"><Icon name="upload" /></div>
        <p className="vd-state__title">{t("ui.empty.title")}</p>
        <p className="vd-state__text">{getDropText(over)}</p>
        <Button primary onClick={onOpen} testId="open-file-button"><Icon name="folder" size={16} />{t("ui.open-file")}</Button>
        <FormatList />
      </div>
      {renderRecents(recents, now, onOpenRecent, onClearRecents)}
    </div>
  );
}

/** Dragging over the zone highlights it. */
function getDropClass(over: boolean): string {
  return classNames("vd-drop", over && "is-over");
}

/** The hint under the title changes while a drag is over the window. */
function getDropText(over: boolean): string {
  return over ? t("ui.empty.drop-hint") : t("ui.empty.text");
}

/** The supported formats with their icons. */
function FormatList(): ReactElement {
  // Format icons are decorative; the names are the text
  const kinds: readonly DocumentKind[] = ["word", "sheet", "slides", "pdf", "vector", "design"];
  return (
    <div className="vd-formats">
      {kinds.map((kind) => <span key={kind}><Icon name={getKindIcon(kind)} size={16} />{formatKindLabel(kind)}</span>)}
    </div>
  );
}

/** The recent list, only when there is something to show. */
function renderRecents(recents: readonly RecentFile[], now: number, onOpenRecent: (id: string) => void, onClear: () => void): ReactElement | undefined {
  // Newest first, at most five
  // Clearing the list is the only management offered
  if (recents.length === 0) return undefined;
  return <RecentList recents={recents} now={now} onOpenRecent={onOpenRecent} onClear={onClear} />;
}

/** The recent files with a filter field once there are more of them than the list shows. */
function RecentList({ recents, now, onOpenRecent, onClear }: { readonly recents: readonly RecentFile[]; readonly now: number; readonly onOpenRecent: (id: string) => void; readonly onClear: () => void }): ReactElement {
  // The filter is the list's own state; a blank one shows the newest five as before
  const [filter, setFilter] = useState("");
  const matches = useMemo(() => filterRecents(recents, filter), [recents, filter]);
  // Filtering reaches the files the list of five hides, so it lists a few more
  const limit = filter.trim() === "" ? HOME_RECENT_LIMIT : FILTERED_RECENT_LIMIT;
  return (
    <div className="vd-recent" data-testid="recent-list">
      <h5>{t("ui.empty.recent")}</h5>
      {renderRecentFilter(recents.length > HOME_RECENT_LIMIT, filter, setFilter)}
      {describeRecents(matches, now, limit).map(({ recent, when }) => <RecentRow key={recent.sourceId} recent={recent} when={when} onOpen={onOpenRecent} />)}
      {renderNoRecentMatch(matches.length === 0)}
      <button type="button" onClick={onClear} data-testid="clear-recents">{t("ui.empty.clear-recent")}</button>
    </div>
  );
}

/** The filter field, shown only when the list hides some recent files. */
function renderRecentFilter(show: boolean, value: string, onChange: (value: string) => void): ReactElement | undefined {
  // Only worth a field when some remembered files are not in the list
  if (!show) return undefined;
  // The text is the list's own state; typing re-ranks the recent files
  return (
    <input
      type="search"
      className="vd-recent__filter"
      value={value}
      placeholder={t("ui.empty.filter")}
      aria-label={t("ui.empty.filter")}
      onChange={(e) => { onChange(e.target.value); }}
      data-testid="recent-filter"
    />
  );
}

/** "No recent file matches." when the filter removed everything. */
function renderNoRecentMatch(none: boolean): ReactElement | undefined {
  if (!none) return undefined;
  return <p className="vd-state__text" data-testid="recent-filter-none">{t("ui.empty.filter-none")}</p>;
}

/** One recent file. */
function RecentRow({ recent, when, onOpen }: { readonly recent: RecentFile; readonly when: string; readonly onOpen: (id: string) => void }): ReactElement {
  // Unknown kinds fall back to the Word icon
  // Opening a recent file goes through the host again (the file may have moved)
  return (
    <button type="button" onClick={() => { onOpen(recent.sourceId); }} data-testid="recent-item">
      <Icon name={getRecentIcon(recent)} />
      {recent.name}
      <small>{when}</small>
    </button>
  );
}

/** Icon of a recent file's kind (Word when unknown). */
function getRecentIcon(recent: RecentFile): IconName {
  return getKindIcon(recent.kind ?? "word");
}

/** Props of the error state. */
export interface ErrorStateProps {
  readonly error: ErrorDescription;
  /** `undefined` when the file is not known any more (no retry). */
  readonly onRetry: (() => void) | undefined;
  readonly onChoose: () => void;
}

/** Same headline for unsupported and corrupt files; the line below says what to do (design "ErrorState"). */
export function ErrorState({ error, onRetry, onChoose }: ErrorStateProps): ReactElement {
  // One headline for every failure (design)
  // The detail line says what to do for this failure
  // Retry exists only when the failed file is still known
  return (
    <div className="vd-state" role="alert" data-testid="error-state">
      <div className="vd-state__icon is-error"><Icon name="alert" /></div>
      <p className="vd-state__title">{t("ui.error.title")}</p>
      <p className="vd-state__detail" data-testid="error-detail">{t(error.key, describeErrorParams(error.params))}</p>
      <div className="vd-state__actions">
        {renderRetry(onRetry)}
        <Button primary onClick={onChoose} testId="error-choose">{t("ui.error.choose")}</Button>
      </div>
    </div>
  );
}

/** Props of the stopped screen. */
export interface EngineStoppedProps {
  /** Starts the whole app again. */
  readonly onRestart: () => void;
}

/** Shown when the engine process kept dying and was given up on: the app cannot show documents until it is restarted. */
export function EngineStoppedState({ onRestart }: EngineStoppedProps): ReactElement {
  // The same quiet card as a failed open, with the one thing the reader can do
  // It is an alert: a screen reader announces it as soon as it appears
  return (
    <div className="vd-state" role="alert" data-testid="engine-stopped">
      <div className="vd-state__icon is-error"><Icon name="alert" /></div>
      <p className="vd-state__title">{t("ui.engine.stopped")}</p>
      <div className="vd-state__actions">
        <Button primary onClick={onRestart} testId="engine-restart">{t("ui.engine.restart")}</Button>
      </div>
    </div>
  );
}

/** "Try again", when the file is known. */
function renderRetry(onRetry: (() => void) | undefined): ReactElement | undefined {
  if (!onRetry) return undefined;
  return <Button onClick={onRetry} testId="error-retry">{t("ui.error.retry")}</Button>;
}

/** A blank page with grey lines while a file opens (design "LoadingBar": skeleton page in the canvas). */
export function Skeleton(): ReactElement {
  // Grey bars stand for a heading and body lines
  // A page-shaped placeholder instead of a spinner (design "LoadingBar")
  return (
    <div className="vd-state vd-state--fill" data-testid="opening-skeleton">
      <div className="vd-skeleton vd-skel" aria-label={t("ui.opening")}>
        <i className="h" />
        <i />
        <i />
        <i className="s" />
        <i />
        <i className="s" />
      </div>
    </div>
  );
}

/** Whether a drag carries files (other drags, such as selected text, are ignored). */
export function hasFiles(event: DragEvent): boolean {
  return Array.from(event.dataTransfer.types).includes("Files");
}
