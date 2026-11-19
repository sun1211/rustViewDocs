// Home, error and skeleton states (design "EmptyState", "ErrorState", "MobileHomeScreen"): quiet, no promos, no cloud.
import { useMemo, useState, type ReactElement } from "react";
import { Pressable, ScrollView, StyleSheet, TextInput, View } from "react-native";
import type { DocumentKind, RecentFile } from "@viewdocs/core/domain";
import type { ErrorDescription } from "@viewdocs/core/errors";
import { describeErrorParams, filterRecentFiles } from "@viewdocs/core/features";
import { Icon, getKindIcon, type IconName } from "../icons/icon.js";
import { t } from "../i18n.js";
import { describeRecents, formatKindLabel } from "../logic/format.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";
import { Button } from "./button.js";

/** Number of recent files listed on the home screen (design: "five recent files"). */
export const HOME_RECENT_LIMIT = 5;
/** Matches listed while the recent files are filtered (the filter exists to reach the ones the list of five hides). */
export const FILTERED_RECENT_LIMIT = 8;

/** Props of the home state. */
export interface HomeStateProps {
  readonly recents: readonly RecentFile[];
  readonly now: number;
  readonly onOpen: () => void;
  readonly onOpenRecent: (sourceId: string) => void;
  readonly onClearRecents: () => void;
}

/** The home screen: an Open file button with the supported formats and the recent list below. */
export function HomeState({ recents, now, onOpen, onOpenRecent, onClearRecents }: HomeStateProps): ReactElement {
  // A dashed card with the one call to action, then the recent files below it
  // The list scrolls so a long recent list never pushes the button off screen
  const theme = useTheme();
  return (
    <ScrollView contentContainerStyle={{ padding: theme.space[4], gap: theme.space[4], alignItems: "stretch" }} keyboardShouldPersistTaps="handled" testID="empty-state">
      <View style={{ alignItems: "center", gap: theme.space[3], paddingVertical: 48, paddingHorizontal: theme.space[5], borderRadius: theme.radius.xl, borderWidth: 1.5, borderStyle: "dashed", borderColor: theme.colors["border-strong"], backgroundColor: theme.colors.topbar }}>
        <StateIcon name="upload" color={theme.colors["text-muted"]} />
        <AppText variant="ui-display" style={{ textAlign: "center" }}>{t("mobile.home.title")}</AppText>
        <AppText muted style={{ textAlign: "center" }}>{t("mobile.home.text")}</AppText>
        <Button label={t("ui.open-file")} primary onPress={onOpen} testID="open-file-button" />
        <FormatList />
      </View>
      {renderRecents(recents, now, onOpenRecent, onClearRecents)}
    </ScrollView>
  );
}

/** The icon tile of an empty or error state (design `.vd-state__icon`): 64 px, radius-lg, panel fill, hairline and the card shadow. */
function StateIcon({ name, color }: { readonly name: IconName; readonly color: string }): ReactElement {
  // The tile is decorative: the headline below says what happened, so the icon is hidden from screen readers
  const theme = useTheme();
  // The shadow props are the iOS form of `shadow-card`; `elevation` is the Android one
  return (
    <View
      style={{ width: 64, height: 64, alignItems: "center", justifyContent: "center", borderRadius: theme.radius.lg, backgroundColor: theme.colors.topbar, borderWidth: 1, borderColor: theme.colors.border, shadowColor: theme.colors.text, shadowOpacity: 0.06, shadowRadius: 10, shadowOffset: { width: 0, height: 3 }, elevation: 2 }}
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    >
      <Icon name={name} size={28} color={color} />
    </View>
  );
}

/** The supported formats with their icons. */
function FormatList(): ReactElement {
  // Icons are decorative; the names are the text
  const theme = useTheme();
  // Format icons are decorative; the names are the text
  const kinds: readonly DocumentKind[] = ["word", "sheet", "slides", "pdf", "vector", "design"];
  return (
    <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "center", gap: theme.space[3] }}>
      {kinds.map((kind) => <FormatChip key={kind} kind={kind} />)}
    </View>
  );
}

/** One format: icon and name. */
function FormatChip({ kind }: { readonly kind: DocumentKind }): ReactElement {
  // The icon is 16 px so the name line stays one line high
  // An icon and a name per format, in the muted colour so the list stays quiet
  const theme = useTheme();
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 4 }}>
      <Icon name={getKindIcon(kind)} size={16} color={theme.colors["text-muted"]} />
      <AppText variant="ui-small" muted>{formatKindLabel(kind)}</AppText>
    </View>
  );
}

/** The recent list, only when there is something to show. */
function renderRecents(recents: readonly RecentFile[], now: number, onOpenRecent: (id: string) => void, onClear: () => void): ReactElement | undefined {
  if (recents.length === 0) return undefined;
  return <RecentList recents={recents} now={now} onOpenRecent={onOpenRecent} onClear={onClear} />;
}

/** The recent files with a filter field once there are more of them than the list shows. */
function RecentList({ recents, now, onOpenRecent, onClear }: { readonly recents: readonly RecentFile[]; readonly now: number; readonly onOpenRecent: (id: string) => void; readonly onClear: () => void }): ReactElement {
  const theme = useTheme();
  // The filter is the list's own state; a blank one shows the newest five
  const [filter, setFilter] = useState("");
  const matches = useMemo(() => filterRecentFiles(recents, filter), [recents, filter]);
  // Filtering reaches the files the list of five hides, so it lists a few more
  const limit = filter.trim() === "" ? HOME_RECENT_LIMIT : FILTERED_RECENT_LIMIT;
  return (
    <View style={{ gap: theme.space[1] }} testID="recent-list">
      <AppText variant="ui-label" muted>{t("ui.empty.recent")}</AppText>
      {renderRecentFilter(recents.length > HOME_RECENT_LIMIT, filter, setFilter, theme)}
      {describeRecents(matches, now, limit).map(({ recent, when }) => <RecentRow key={recent.sourceId} recent={recent} when={when} onOpen={onOpenRecent} />)}
      {renderNoRecentMatch(matches.length === 0)}
      <Pressable accessibilityRole="button" accessibilityLabel={t("ui.empty.clear-recent")} onPress={onClear} style={{ minHeight: 44, justifyContent: "center" }} testID="clear-recents">
        <AppText variant="ui-label" tone="accent">{t("ui.empty.clear-recent")}</AppText>
      </Pressable>
    </View>
  );
}

/** The filter field, shown only when the list hides some recent files. */
function renderRecentFilter(show: boolean, value: string, onChange: (value: string) => void, theme: ReturnType<typeof useTheme>): ReactElement | undefined {
  // The field appears only when some remembered files are hidden by the list of five
  // Only worth a field when some remembered files are not in the list
  if (!show) return undefined;
  return (
    <TextInput
      style={{ minHeight: 44, borderWidth: 1, borderColor: theme.colors.border, borderRadius: theme.radius.md, paddingHorizontal: 12, color: theme.colors.text }}
      value={value}
      onChangeText={onChange}
      placeholder={t("ui.empty.filter")}
      placeholderTextColor={theme.colors["text-muted"]}
      accessibilityLabel={t("ui.empty.filter")}
      autoCapitalize="none"
      autoCorrect={false}
      returnKeyType="search"
      testID="recent-filter"
    />
  );
}

/** "No recent file matches." when the filter removed everything. */
function renderNoRecentMatch(none: boolean): ReactElement | undefined {
  if (!none) return undefined;
  return <AppText muted testID="recent-filter-none">{t("ui.empty.filter-none")}</AppText>;
}

/** One recent file: kind icon, name, date. */
function RecentRow({ recent, when, onOpen }: { readonly recent: RecentFile; readonly when: string; readonly onOpen: (id: string) => void }): ReactElement {
  // The row shows the kind icon, the name and the age; pressing it opens the file through the host again
  // The accessible name carries the date so a screen reader reads the whole row
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`${recent.name}, ${when}`}
      onPress={() => { onOpen(recent.sourceId); }}
      style={({ pressed }) => getRowStyle(pressed, theme)}
      testID="recent-item"
    >
      <Icon name={getRecentIcon(recent)} color={theme.colors["text-muted"]} />
      <View style={{ flex: 1 }}><AppText variant="ui-label" numberOfLines={1}>{recent.name}</AppText></View>
      <AppText variant="ui-small" muted>{when}</AppText>
    </Pressable>
  );
}

/** Background of a pressed row. */
function getRowStyle(pressed: boolean, theme: ReturnType<typeof useTheme>): { minHeight: number; flexDirection: "row"; alignItems: "center"; gap: number; paddingHorizontal: number; borderRadius: number; backgroundColor: string } {
  const background = pressed ? theme.colors.pressed : "transparent";
  return { minHeight: 48, flexDirection: "row", alignItems: "center", gap: theme.space[3], paddingHorizontal: theme.space[2], borderRadius: theme.radius.md, backgroundColor: background };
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
  // The same headline for every failure; the line below says what to do for this one
  // The retry button exists only when the failed file is still known
  const theme = useTheme();
  return (
    <View style={styles.center} accessibilityRole="alert" testID="error-state">
      <StateIcon name="alert" color={theme.colors.danger} />
      <AppText variant="ui-display" style={{ textAlign: "center" }}>{t("ui.error.title")}</AppText>
      <AppText muted style={{ textAlign: "center" }} testID="error-detail">{t(error.key, describeErrorParams(error.params))}</AppText>
      <View style={{ flexDirection: "row", gap: theme.space[2], flexWrap: "wrap", justifyContent: "center" }}>
        {renderRetry(onRetry)}
        <Button label={t("ui.error.choose")} primary onPress={onChoose} testID="error-choose" />
      </View>
    </View>
  );
}

/** "Try again", when the file is known. */
function renderRetry(onRetry: (() => void) | undefined): ReactElement | undefined {
  if (!onRetry) return undefined;
  return <Button label={t("ui.error.retry")} onPress={onRetry} testID="error-retry" />;
}

/** Props of the stopped screen. */
export interface EngineStoppedProps {
  /** Starts the engine again. */
  readonly onRestart: () => void;
}

/** Shown when the engine kept dying and was given up on: the app cannot show documents until it is restarted. */
export function EngineStoppedState({ onRestart }: EngineStoppedProps): ReactElement {
  // The alert role makes a screen reader announce the stopped state as soon as it appears
  // The same quiet card as a failed open, with the one thing the reader can do
  const theme = useTheme();
  return (
    <View style={styles.center} accessibilityRole="alert" testID="engine-stopped">
      <StateIcon name="alert" color={theme.colors.danger} />
      <AppText variant="ui-display" style={{ textAlign: "center" }}>{t("ui.engine.stopped")}</AppText>
      <Button label={t("ui.engine.restart")} primary onPress={onRestart} testID="engine-restart" />
    </View>
  );
}

/** A blank page with grey lines while a file opens (design "LoadingBar": skeleton page in the canvas). */
export function Skeleton(): ReactElement {
  // The skeleton has the shape of a letter page; its label is announced instead of the empty bars
  // Grey bars stand for a heading and body lines: a page-shaped placeholder instead of a spinner
  const theme = useTheme();
  return (
    <View style={styles.center} testID="opening-skeleton" accessibilityLabel={t("ui.opening")}>
      <View style={{ width: "80%", maxWidth: 560, aspectRatio: 8.5 / 11, backgroundColor: theme.colors.page, padding: theme.space[5], gap: theme.space[2], borderRadius: 2 }}>
        <View style={{ width: "50%", height: 14, backgroundColor: theme.colors.gridline, borderRadius: 2 }} />
        <View style={{ height: 8, backgroundColor: theme.colors.gridline, borderRadius: 2 }} />
        <View style={{ height: 8, backgroundColor: theme.colors.gridline, borderRadius: 2 }} />
        <View style={{ width: "70%", height: 8, backgroundColor: theme.colors.gridline, borderRadius: 2 }} />
        <View style={{ height: 8, backgroundColor: theme.colors.gridline, borderRadius: 2 }} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  center: { flex: 1, alignItems: "center", justifyContent: "center", gap: 12, padding: 24 },
});
