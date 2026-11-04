// Dialogs on a scrim (design "PasswordModal" and friends): password, external link, large file, warnings,
// document properties and keyboard shortcuts. Each answers a core request; none holds logic of its own.
import { useEffect, useState, type FormEvent, type ReactElement, type ReactNode } from "react";
import type { Warning } from "@viewdocs/core/domain";
import type { ViewerDocument } from "@viewdocs/core/services";
import { useElement } from "../dom-hooks.js";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import { formatBytes } from "../logic/format.js";
import { Button } from "./button.js";

/** Props of the dialog frame. */
interface ModalProps {
  readonly label: string;
  readonly title: string;
  readonly wide?: boolean | undefined;
  readonly children: ReactNode;
  readonly actions: ReactNode;
  /** Submitting the form (Enter) triggers the primary action. */
  readonly onSubmit?: (() => void) | undefined;
  readonly testId: string;
}

/** The scrim, the dialog box, its title, body and the action row. */
export function Modal({ label, title, wide, children, actions, onSubmit, testId }: ModalProps): ReactElement {
  const [form, formRef] = useElement<HTMLFormElement>();
  // Keyboard focus moves into the dialog when it opens (unless a control inside already took it) and goes back to the
  // control that had it when the dialog closes, so keys never act on the viewer behind the dialog
  useEffect(() => {
    if (!form) return undefined;
    // 1. Remember who had the focus, then move it inside unless a control of the dialog already has it
    const before = document.activeElement;
    if (!form.contains(document.activeElement)) form.querySelector<HTMLElement>("input, button")?.focus();
    // 2. On close, give the focus back if that control is still in the page
    return () => { if (before instanceof HTMLElement && before.isConnected) before.focus(); };
  }, [form]);
  // Pressing Enter in a field submits the form, which runs the primary action
  const handleSubmit = (event: FormEvent): void => {
    // The form exists so Enter in a field submits; the page itself never navigates
    event.preventDefault();
    onSubmit?.();
  };
  return (
    <div className="vd-scrim" data-testid={`${testId}-scrim`}>
      <form ref={formRef} className={getModalClass(wide)} role="dialog" aria-modal="true" aria-label={label} onSubmit={handleSubmit} data-testid={testId}>
        <h3>{title}</h3>
        {children}
        <div className="vd-modal__actions">{actions}</div>
      </form>
    </div>
  );
}

/** Wide dialogs hold tables and lists. */
function getModalClass(wide: boolean | undefined): string {
  return wide === true ? "vd-modal vd-modal--wide" : "vd-modal";
}

/** Props of the password dialog. */
export interface PasswordModalProps {
  readonly retry: boolean;
  readonly onSubmit: (password: string) => void;
  readonly onCancel: () => void;
}

/** "Password required": field, Cancel, primary Open. A wrong password shows words and an icon, never colour alone. */
export function PasswordModal({ retry, onSubmit, onCancel }: PasswordModalProps): ReactElement {
  // Typed text stays in this component and is never stored or logged (convention §13)
  // Both buttons call back; the dialog closes when the host removes it from the snapshot
  const [password, setPassword] = useState("");
  const [field, fieldRef] = useElement<HTMLInputElement>();
  // The field takes focus when the dialog opens, and again after a wrong attempt
  useEffect(() => { field?.focus(); }, [field, retry]);
  return (
    <Modal
      label={t("viewer.password-title")}
      title={t("viewer.password-title")}
      onSubmit={() => { onSubmit(password); }}
      testId="password-modal"
      actions={(
        <>
          <Button onClick={onCancel} testId="password-cancel">{t("ui.cancel")}</Button>
          <Button primary onClick={() => { onSubmit(password); }} disabled={password === ""} testId="password-open">{t("ui.open")}</Button>
        </>
      )}
    >
      <p>{t("ui.password.text")}</p>
      <input ref={fieldRef} type="password" value={password} aria-label={t("ui.password.label")} placeholder={t("ui.password.label")} autoComplete="off" onChange={(e) => { setPassword(e.target.value); }} data-testid="password-input" />
      {renderWrongPassword(retry)}
    </Modal>
  );
}

/** The message after a wrong password. */
function renderWrongPassword(retry: boolean): ReactElement | undefined {
  if (!retry) return undefined;
  return <div className="vd-modal__err" role="alert" data-testid="password-wrong"><Icon name="alert" />{t("ui.password.wrong")}</div>;
}

/** Props of the external-link confirmation. */
export interface LinkConfirmModalProps {
  readonly url: string;
  readonly onAnswer: (open: boolean) => void;
}

/** "Open this link?": shows the URL so the user sees where it goes (core already allowed only http, https, mailto). */
export function LinkConfirmModal({ url, onAnswer }: LinkConfirmModalProps): ReactElement {
  // The dialog answers once; the host removes it from the snapshot
  // Enter confirms like the primary button
  // The URL is shown in full so the user can judge it
  // Only http, https and mailto links ever get here (core's link policy)
  return (
    <Modal
      label={t("ui.link.title")}
      title={t("viewer.link-confirm")}
      onSubmit={() => { onAnswer(true); }}
      testId="link-modal"
      actions={(
        <>
          <Button onClick={() => { onAnswer(false); }} autoFocus testId="link-cancel">{t("ui.cancel")}</Button>
          <Button primary onClick={() => { onAnswer(true); }} testId="link-open">{t("ui.link.open")}</Button>
        </>
      )}
    >
      <p>{t("ui.link.text")}</p>
      <p className="vd-modal__url" data-testid="link-url">{url}</p>
    </Modal>
  );
}

/** Props of the large-file confirmation. */
export interface LargeFileModalProps {
  readonly bytes: number;
  readonly onAnswer: (open: boolean) => void;
}

/** Asks before opening a file above the soft size limit. */
export function LargeFileModal({ bytes, onAnswer }: LargeFileModalProps): ReactElement {
  // Opening large files can take a while and use memory
  // Enter confirms like the primary button
  // The size is shown in a readable unit
  // Cancelling stops the open before any bytes are read
  return (
    <Modal
      label={t("ui.large.title")}
      title={t("ui.large.title")}
      onSubmit={() => { onAnswer(true); }}
      testId="large-file-modal"
      actions={(
        <>
          <Button onClick={() => { onAnswer(false); }} testId="large-cancel">{t("ui.cancel")}</Button>
          <Button primary onClick={() => { onAnswer(true); }} autoFocus testId="large-open">{t("ui.large.open")}</Button>
        </>
      )}
    >
      <p>{t("ui.large.text", { size: formatBytes(bytes) })}</p>
    </Modal>
  );
}

/** Props of the warnings notice. */
export interface WarningsModalProps {
  readonly warnings: readonly Warning[];
  readonly missingFonts: readonly string[];
  readonly onClose: () => void;
}

/** What the reader skipped or approximated, shown once per document (convention §11.4); never blocks viewing. */
export function WarningsModal({ warnings, missingFonts, onClose }: WarningsModalProps): ReactElement {
  // One line per warning code, with counts as ICU plurals
  // It is informational: opening never waited for it
  return (
    <Modal label={t("ui.warnings.title")} title={t("ui.warnings.title")} wide onSubmit={onClose} testId="warnings-modal" actions={<Button primary onClick={onClose} autoFocus testId="warnings-ok">{t("ui.warnings.ok")}</Button>}>
      <p>{t("ui.warnings.text")}</p>
      <ul>
        {warnings.map((w) => <li key={w.code}>{t(`warning.${w.code}`, { count: w.count })}</li>)}
        {renderFontLine(missingFonts, warnings)}
      </ul>
    </Modal>
  );
}

/** Substituted fonts get their own line unless the reader already reported them. */
function renderFontLine(missing: readonly string[], warnings: readonly Warning[]): ReactElement | undefined {
  if (missing.length === 0 || warnings.some((w) => w.code === "fonts-substituted")) return undefined;
  return <li>{t("warning.fonts-substituted", { count: missing.length })}</li>;
}

/** Props of the properties dialog. */
export interface InfoModalProps {
  readonly doc: ViewerDocument;
  readonly others: readonly ViewerDocument[];
  readonly onClose: () => void;
  readonly onCloseDocument: () => void;
  readonly onActivate: (id: string) => void;
}

/** Document properties (file chip) and the list of other open files. */
export function InfoModal({ doc, others, onClose, onCloseDocument, onActivate }: InfoModalProps): ReactElement {
  // Closing the dialog leaves the document open
  // The first button closes the document, the second only the dialog
  // Rows for the properties the document has (title and author are document content)
  // The list of other open files lets the user switch without a tab strip
  // Closing the file here frees its engine memory
  return (
    <Modal
      label={t("ui.info.title")}
      title={t("ui.info.title")}
      wide
      onSubmit={onClose}
      testId="info-modal"
      actions={(
        <>
          <Button onClick={onCloseDocument} testId="info-close-file">{t("ui.info.close-file")}</Button>
          <Button primary onClick={onClose} autoFocus testId="info-done">{t("ui.close")}</Button>
        </>
      )}
    >
      <dl>
        <dt>{t("ui.info.name")}</dt><dd>{doc.name}</dd>
        <dt>{t("ui.info.format")}</dt><dd>{doc.info.sourceFormat.toUpperCase()}</dd>
        <dt>{t("ui.info.size")}</dt><dd>{formatBytes(doc.sizeBytes)}</dd>
        <dt>{t(getCountLabel(doc))}</dt><dd>{doc.count}</dd>
        {renderField("ui.info.title-field", doc.info.title)}
        {renderField("ui.info.author", doc.info.author)}
        {renderProtected(doc.info.encrypted)}
      </dl>
      {renderOthers(others, onActivate)}
    </Modal>
  );
}

/** "Pages", "Slides" or "Sheets" by kind. */
function getCountLabel(doc: ViewerDocument): string {
  if (doc.kind === "slides") return "ui.info.slides";
  if (doc.kind === "sheet") return "ui.info.sheets";
  return "ui.info.pages";
}

/** A property row, when the document has the value (title and author are document content, shown here only). */
function renderField(labelKey: string, value: string | undefined): ReactElement | undefined {
  if (value === undefined || value === "") return undefined;
  return <><dt>{t(labelKey)}</dt><dd>{value}</dd></>;
}

/** The password-protected row. */
function renderProtected(encrypted: boolean): ReactElement | undefined {
  if (!encrypted) return undefined;
  return <><dt>{t("ui.info.protected")}</dt><dd>{t("ui.info.yes")}</dd></>;
}

/** Other open documents, to switch between them. */
function renderOthers(others: readonly ViewerDocument[], onActivate: (id: string) => void): ReactElement | undefined {
  // Each row switches the active document
  // Only shown when more than one file is open
  if (others.length === 0) return undefined;
  return (
    <div className="vd-recent" style={{ width: "100%", margin: 0 }} data-testid="open-files">
      <h5>{t("ui.info.open-files")}</h5>
      {others.map((d) => <button key={d.id} type="button" onClick={() => { onActivate(d.id); }} data-testid="open-file-item"><Icon name="file" />{d.name}</button>)}
    </div>
  );
}

/** One row of the shortcut table. */
interface ShortcutRow {
  readonly keys: string;
  readonly label: string;
}

/** The documented shortcuts (design "Keyboard shortcuts"). */
function shortcutRows(): readonly ShortcutRow[] {
  // The shortcut table of the design system
  // Ctrl or ⌘ depending on the platform
  // Single keys only work when no field has focus
  return [
    { keys: "Ctrl/⌘ O", label: t("ui.shortcuts.open") },
    { keys: "Ctrl/⌘ F", label: t("ui.shortcuts.search") },
    { keys: "Enter / Shift+Enter", label: t("ui.shortcuts.next-hit") },
    { keys: "Ctrl/⌘ G", label: t("ui.shortcuts.goto") },
    { keys: "PgDn / PgUp", label: t("ui.shortcuts.page") },
    { keys: "Home / End", label: t("ui.shortcuts.first-last") },
    { keys: "Ctrl/⌘ + / –", label: t("ui.shortcuts.zoom") },
    { keys: "0", label: t("ui.shortcuts.actual") },
    { keys: "1", label: t("ui.shortcuts.fit-width") },
    { keys: "2", label: t("ui.shortcuts.fit-page") },
    { keys: "F4", label: t("ui.shortcuts.sidebar") },
    { keys: "F11", label: t("ui.shortcuts.fullscreen") },
    { keys: "F5", label: t("ui.shortcuts.present") },
    { keys: "N", label: t("ui.shortcuts.notes") },
    { keys: "G", label: t("ui.shortcuts.grid") },
    { keys: "Ctrl/⌘ C", label: t("ui.shortcuts.copy") },
    { keys: "Esc", label: t("ui.shortcuts.escape") },
  ];
}

/** The keyboard shortcut reference. */
export function ShortcutsModal({ onClose }: { readonly onClose: () => void }): ReactElement {
  // Static reference: no state, no logic
  // Rows come from shortcutRows()
  return (
    <Modal label={t("ui.shortcuts.title")} title={t("ui.shortcuts.title")} wide onSubmit={onClose} testId="shortcuts-modal" actions={<Button primary onClick={onClose} autoFocus testId="shortcuts-done">{t("ui.close")}</Button>}>
      <table>
        <tbody>
          {shortcutRows().map((row) => <tr key={row.keys}><td>{row.label}</td><td><kbd>{row.keys}</kbd></td></tr>)}
        </tbody>
      </table>
    </Modal>
  );
}
