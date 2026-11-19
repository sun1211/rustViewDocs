// Dialogs answering core's requests (design "PasswordModal", "ConfirmModal" and friends): password, external link, large file,
// reader warnings and document properties. Each shows data and calls back; none holds logic of its own (convention §8).
import { useState, type ReactElement } from "react";
import { StyleSheet, TextInput, View } from "react-native";
import type { Warning } from "@viewdocs/core/domain";
import { formatBytes } from "@viewdocs/core/features";
import type { ViewerDocument } from "@viewdocs/core/services";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";
import { Button } from "./button.js";
import { CardModal, type ModalTone } from "./card-modal.js";
import type { IconName } from "../icons/icon.js";

/** Props of the password dialog. */
export interface PasswordDialogProps {
  /** True after a wrong attempt. */
  readonly retry: boolean;
  readonly attempt: number;
  readonly onSubmit: (password: string) => void;
  readonly onCancel: () => void;
}

/** "Password required": field, Cancel, primary Open. A wrong password shows words and an icon, never colour alone. */
export function PasswordDialog({ retry, attempt, onSubmit, onCancel }: PasswordDialogProps): ReactElement {
  // The text is never trimmed or changed: the password is exactly what was typed
  // The password lives only in this component state and is cleared when the dialog goes away (convention §13)
  // Submitting with an empty field does nothing: the Open button is disabled until something is typed
  // autoFocus and the one-time-code content type stop the system from offering to save or autofill the password
  // Typed text stays in this component and is never stored or logged (convention §13)
  const theme = useTheme();
  const [password, setPassword] = useState("");
  const submit = (): void => { if (password !== "") onSubmit(password); };
  return (
    <CardModal
      title={t("viewer.password-title")}
      icon="lock"
      onRequestClose={onCancel}
      testID="password-modal"
      actions={(
        <>
          <Button label={t("ui.cancel")} onPress={onCancel} testID="password-cancel" />
          <Button label={t("ui.open")} primary disabled={password === ""} onPress={submit} testID="password-open" />
        </>
      )}
    >
      <AppText>{t("ui.password.text")}</AppText>
      <TextInput
        style={{ marginTop: 12, minHeight: 44, borderWidth: 1, borderColor: theme.colors["border-strong"], borderRadius: theme.radius.sm, paddingHorizontal: 12, color: theme.colors.text }}
        value={password}
        onChangeText={setPassword}
        onSubmitEditing={submit}
        secureTextEntry
        autoFocus
        autoCapitalize="none"
        autoCorrect={false}
        textContentType="oneTimeCode"
        placeholder={t("ui.password.label")}
        placeholderTextColor={theme.colors["text-muted"]}
        accessibilityLabel={t("ui.password.label")}
        testID="password-input"
      />
      {renderWrongPassword(retry, attempt)}
    </CardModal>
  );
}

/** The message after a wrong password, with the attempt number. */
function renderWrongPassword(retry: boolean, attempt: number): ReactElement | undefined {
  // role=alert makes a screen reader announce the failure as soon as it appears
  // The attempt number tells the reader this is a retry; words and an icon carry the message, never colour alone
  if (!retry) return undefined;
  return (
    <View accessibilityRole="alert" style={{ flexDirection: "row", alignItems: "center", gap: 8, marginTop: 8 }} testID="password-wrong">
      <WrongIcon />
      <AppText tone="danger" variant="ui-small">{`${t("ui.password.wrong")} ${t("ui.password.attempt", { attempt })}`}</AppText>
    </View>
  );
}

/** The alert glyph in the danger colour. */
function WrongIcon(): ReactElement {
  const theme = useTheme();
  return <Icon name="alert" color={theme.colors.danger} />;
}

/** Props of the generic confirmation. */
interface ConfirmDialogProps {
  readonly title: string;
  readonly icon: IconName;
  readonly tone: ModalTone;
  readonly message: string;
  /** What the question is about (a URL, a file name and size); the box is left out when there is none. */
  readonly detail?: ReactElement | undefined;
  /** A line of reassurance under the question; left out when there is none. */
  readonly hint?: string | undefined;
  readonly confirmLabel: string;
  readonly cancelLabel: string;
  readonly onAnswer: (confirmed: boolean) => void;
  readonly testID: string;
  readonly ids: { readonly cancel: string; readonly confirm: string };
}

/** A question before a risky or slow action: what happens, what it concerns, two named buttons. */
function ConfirmDialog(p: ConfirmDialogProps): ReactElement {
  // The card is the same for every question: what happens, what it concerns, a hint about cancelling, two named buttons
  // The detail box is supplied by the caller (a URL or a file name and size), so this dialog holds no file or link logic
  // Cancel is on the left and the primary action last, as the design places them
  const theme = useTheme();
  return (
    <CardModal
      title={p.title}
      icon={p.icon}
      tone={p.tone}
      onRequestClose={() => { p.onAnswer(false); }}
      testID={p.testID}
      actions={(
        <>
          <Button label={p.cancelLabel} onPress={() => { p.onAnswer(false); }} testID={p.ids.cancel} />
          <Button label={p.confirmLabel} primary onPress={() => { p.onAnswer(true); }} testID={p.ids.confirm} />
        </>
      )}
    >
      <AppText>{p.message}</AppText>
      {renderDetail(p.detail, theme)}
      {renderConfirmHint(p.hint)}
    </CardModal>
  );
}

/** The box that says what the question is about, when the caller has something to put in it. */
function renderDetail(detail: ReactElement | undefined, theme: ReturnType<typeof useTheme>): ReactElement | undefined {
  // Questions with nothing to name (clearing the recent list) get no empty box
  if (detail === undefined) return undefined;
  return <View style={{ marginTop: 12, padding: 12, borderRadius: theme.radius.sm, backgroundColor: theme.colors.hover, borderWidth: StyleSheet.hairlineWidth, borderColor: theme.colors.border }}>{detail}</View>;
}

/** The small reassurance line under a question, when there is one. */
function renderConfirmHint(hint: string | undefined): ReactElement | undefined {
  if (hint === undefined) return undefined;
  return <AppText variant="ui-small" muted style={{ marginTop: 8 }}>{hint}</AppText>;
}

/** Props of the clear-recent-files question. */
export interface ClearRecentsDialogProps {
  readonly onAnswer: (clear: boolean) => void;
}

/** "Clear recent files?": asks first because the list cannot be brought back; only names are removed, never the files (design "ConfirmModal"). */
export function ClearRecentsDialog({ onAnswer }: ClearRecentsDialogProps): ReactElement {
  // A caution, not an alarm: nothing on the device is deleted, so the badge is the warning tone and the confirm button says "Clear"
  // Cancel is the first answer and "Clear" the primary one placed last, like the other questions; the ids are the E2E handles
  return (
    <ConfirmDialog
      title={t("mobile.settings.clear-title")}
      icon="trash"
      tone="warning"
      message={t("mobile.settings.clear-text")}
      hint={t("mobile.settings.clear-hint")}
      confirmLabel={t("mobile.settings.clear-confirm")}
      cancelLabel={t("ui.cancel")}
      onAnswer={onAnswer}
      testID="clear-recents-modal"
      ids={{ cancel: "clear-recents-cancel", confirm: "clear-recents-confirm" }}
    />
  );
}

/** Props of the external-link confirmation. */
export interface LinkConfirmDialogProps {
  readonly url: string;
  readonly onAnswer: (open: boolean) => void;
}

/** "Open this link?": shows the URL so the user sees where it goes (core already allowed only http, https and mailto). */
export function LinkConfirmDialog({ url, onAnswer }: LinkConfirmDialogProps): ReactElement {
  // The URL is shown in full so the reader can judge it; core already allowed only http, https and mailto
  // The URL is shown in full so the user can judge it; the hint repeats that the document itself never loads the link
  return (
    <ConfirmDialog
      title={t("viewer.link-confirm")}
      icon="info"
      tone="info"
      message={t("ui.link.text")}
      detail={<AppText variant="ui-mono" testID="link-url">{url}</AppText>}
      hint={t("ui.link.where")}
      confirmLabel={t("ui.link.open")}
      cancelLabel={t("ui.cancel")}
      onAnswer={onAnswer}
      testID="link-modal"
      ids={{ cancel: "link-cancel", confirm: "link-open" }}
    />
  );
}

/** Props of the large-file confirmation. */
export interface LargeFileDialogProps {
  readonly bytes: number;
  readonly fileName: string;
  readonly onAnswer: (open: boolean) => void;
}

/** Asks before opening a file above the soft size limit; cancelling stops the open before any bytes are read. */
export function LargeFileDialog({ bytes, fileName, onAnswer }: LargeFileDialogProps): ReactElement {
  // Opening a large file is only slow, so confirming is harmless; cancelling stops the open before any byte is read
  // The size shows in a readable unit next to the name so the user knows which file is meant
  return (
    <ConfirmDialog
      title={t("ui.large.title")}
      icon="alert"
      tone="warning"
      message={t("ui.large.text", { size: formatBytes(bytes) })}
      detail={<AppText variant="ui-label" testID="large-file-name">{`${fileName} · ${formatBytes(bytes)}`}</AppText>}
      hint={t("ui.large.hint")}
      confirmLabel={t("ui.large.open")}
      cancelLabel={t("ui.cancel")}
      onAnswer={onAnswer}
      testID="large-file-modal"
      ids={{ cancel: "large-cancel", confirm: "large-open" }}
    />
  );
}

/** Props of the warnings notice. */
export interface WarningsDialogProps {
  readonly warnings: readonly Warning[];
  readonly missingFonts: readonly string[];
  readonly onClose: () => void;
}

/** What the reader skipped or approximated, shown once per document (convention §11.4); never blocks viewing. */
export function WarningsDialog({ warnings, missingFonts, onClose }: WarningsDialogProps): ReactElement {
  // Missing fonts are listed once, and only when the reader did not already report them as replaced
  // One line per kind of warning, with counts as plural messages from the catalog
  // The dialog is informational: opening the document never waited for it
  return (
    <CardModal
      title={t("ui.warnings.title")}
      icon="alert"
      tone="warning"
      onRequestClose={onClose}
      testID="warnings-modal"
      actions={<Button label={t("ui.warnings.ok")} primary onPress={onClose} testID="warnings-ok" />}
    >
      <AppText>{t("ui.warnings.text")}</AppText>
      <View style={{ marginTop: 8, gap: 4 }}>
        {warnings.map((w) => <AppText key={w.code} variant="ui-small">{`• ${t(`warning.${w.code}`, { count: w.count })}`}</AppText>)}
        {renderFontLine(missingFonts, warnings)}
      </View>
    </CardModal>
  );
}

/** Substituted fonts get their own line unless the reader already reported them. */
function renderFontLine(missing: readonly string[], warnings: readonly Warning[]): ReactElement | undefined {
  if (missing.length === 0 || warnings.some((w) => w.code === "fonts-substituted")) return undefined;
  return <AppText variant="ui-small">{`• ${t("warning.fonts-substituted", { count: missing.length })}`}</AppText>;
}

/** Props of the properties dialog. */
export interface InfoDialogProps {
  readonly doc: ViewerDocument;
  readonly onClose: () => void;
  readonly onCloseDocument: () => void;
}

/** Document properties (the file chip) with a way to close the file. */
export function InfoDialog({ doc, onClose, onCloseDocument }: InfoDialogProps): ReactElement {
  // Rows show only what the document has; title and author are document content and appear here and nowhere else
  // Closing the file frees its engine memory; the dialog button only closes the dialog
  // The count row says Pages, Slides or Sheets by kind
  return (
    <CardModal
      title={t("ui.info.title")}
      icon="info"
      onRequestClose={onClose}
      testID="info-modal"
      actions={(
        <>
          <Button label={t("ui.info.close-file")} onPress={onCloseDocument} testID="info-close-file" />
          <Button label={t("ui.close")} primary onPress={onClose} testID="info-done" />
        </>
      )}
    >
      <InfoRow label={t("ui.info.name")} value={doc.name} />
      <InfoRow label={t("ui.info.format")} value={doc.info.sourceFormat.toUpperCase()} />
      <InfoRow label={t("ui.info.size")} value={formatBytes(doc.sizeBytes)} />
      <InfoRow label={t(getCountLabel(doc))} value={String(doc.count)} />
      {renderField("ui.info.title-field", doc.info.title)}
      {renderField("ui.info.author", doc.info.author)}
      {renderProtected(doc.info.encrypted)}
    </CardModal>
  );
}

/** "Pages", "Slides" or "Sheets" by kind. */
function getCountLabel(doc: ViewerDocument): string {
  if (doc.kind === "slides") return "ui.info.slides";
  if (doc.kind === "sheet") return "ui.info.sheets";
  return "ui.info.pages";
}

/** One label and value line. */
function InfoRow({ label, value }: { readonly label: string; readonly value: string }): ReactElement {
  // The row is one accessibility element so a screen reader reads label and value together
  return (
    <View style={{ flexDirection: "row", paddingVertical: 4, gap: 12 }} accessible accessibilityLabel={`${label}: ${value}`}>
      <View style={{ width: 96 }}><AppText variant="ui-small" muted>{label}</AppText></View>
      <View style={{ flex: 1 }}><AppText variant="ui-label">{value}</AppText></View>
    </View>
  );
}

/** A property row, when the document has the value (title and author are document content, shown here only). */
function renderField(labelKey: string, value: string | undefined): ReactElement | undefined {
  if (value === undefined || value === "") return undefined;
  return <InfoRow label={t(labelKey)} value={value} />;
}

/** The password-protected row. */
function renderProtected(encrypted: boolean): ReactElement | undefined {
  if (!encrypted) return undefined;
  return <InfoRow label={t("ui.info.protected")} value={t("ui.info.yes")} />;
}
