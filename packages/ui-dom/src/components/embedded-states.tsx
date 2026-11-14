// States of the embedded shell (a host that owns the window): a failed open with the host's way out, instead of the home screen.
import type { ReactElement } from "react";
import type { ErrorDescription } from "@viewdocs/core/errors";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import { describeErrorParams } from "../logic/format.js";
import { Button } from "./button.js";

/** Props of the embedded error state. */
export interface EmbeddedErrorStateProps {
  readonly error: ErrorDescription;
  /** `undefined` when the file is not known any more (no retry). */
  readonly onRetry: (() => void) | undefined;
  /** The host's "reopen with the text editor"; `undefined` when the host has none. */
  readonly onReopenAsText: (() => void) | undefined;
}

/** The same card as a failed open on the home screen, with "Reopen with Text Editor" in place of "Choose another file". */
export function EmbeddedErrorState({ error, onRetry, onReopenAsText }: EmbeddedErrorStateProps): ReactElement {
  // One headline for every failure; the detail line says what to do for this one
  // An embedded document has no picker: the actions are the retry and the host's text editor
  return (
    <div className="vd-state" role="alert" data-testid="error-state">
      <div className="vd-state__icon is-error"><Icon name="alert" /></div>
      <p className="vd-state__title">{t("ui.error.title")}</p>
      <p className="vd-state__detail" data-testid="error-detail">{t(error.key, describeErrorParams(error.params))}</p>
      <div className="vd-state__actions">
        {renderRetry(onRetry)}
        {renderReopen(onReopenAsText)}
      </div>
    </div>
  );
}

/** "Try again", when the file is known. */
function renderRetry(onRetry: (() => void) | undefined): ReactElement | undefined {
  if (!onRetry) return undefined;
  return <Button onClick={onRetry} testId="error-retry">{t("ui.error.retry")}</Button>;
}

/** "Reopen with Text Editor", when the host offers it. */
function renderReopen(onReopen: (() => void) | undefined): ReactElement | undefined {
  if (!onReopen) return undefined;
  return <Button primary onClick={onReopen} testId="error-reopen-as-text">{t("ui.error.reopen-as-text")}</Button>;
}

/** Props of the empty state. */
export interface EmbeddedEmptyStateProps {
  /** The host's "reopen with the text editor"; `undefined` when the host has none. */
  readonly onReopenAsText: (() => void) | undefined;
}

/** Shown when an open ended without a document and without an error (the reader cancelled the password dialog or a size question). */
export function EmbeddedEmptyState({ onReopenAsText }: EmbeddedEmptyStateProps): ReactElement {
  // A quiet card in the style of the error state, with no alarm: nothing went wrong, the reader chose not to open it
  // The reopen action is offered only when the host can reopen the file as text
  return (
    <div className="vd-state" data-testid="embedded-empty">
      <div className="vd-state__icon"><Icon name="file" /></div>
      <p className="vd-state__title">{t("ui.embedded.cancelled")}</p>
      <p className="vd-state__text">{t("ui.embedded.cancelled-hint")}</p>
      <div className="vd-state__actions">{renderReopen(onReopenAsText)}</div>
    </div>
  );
}
