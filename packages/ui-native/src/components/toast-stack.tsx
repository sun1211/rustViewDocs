import { useEffect, useMemo, type ReactElement } from "react";
import { Pressable, StyleSheet, View, type ViewStyle } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { getNotificationPoliteness, type NotificationItem } from "@viewdocs/core/features";
import { Icon, type IconName } from "../icons/icon.js";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** Props of the stack. */
export interface ToastStackProps {
  readonly items: readonly NotificationItem[];
  readonly onDismiss: (id: string) => void;
  readonly onAction: (item: NotificationItem) => void;
  /** Distance above the bottom edge taken by other chrome (the page chip, the bottom nav). */
  readonly bottomOffset: number;
}

/** The cards at the bottom of the screen, newest last, over the document (design "Toast"). */
export function ToastStack({ items, onDismiss, onAction, bottomOffset }: ToastStackProps): ReactElement {
  // The zone ignores touches except on the cards themselves, so the document stays usable underneath
  const insets = useSafeAreaInsets();
  return (
    <View pointerEvents="box-none" style={[styles.zone, { bottom: insets.bottom + bottomOffset }]} testID="toast-zone">
      {items.map((item) => <Toast key={item.id} item={item} onDismiss={onDismiss} onAction={onAction} />)}
    </View>
  );
}

/** One card: a level icon, the text, an optional action and a close button. It dismisses itself after its duration. */
function Toast({ item, onDismiss, onAction }: { readonly item: NotificationItem; readonly onDismiss: (id: string) => void; readonly onAction: (item: NotificationItem) => void }): ReactElement {
  // The card dismisses itself after the duration core chose for its level; a folded repeat restarts the countdown
  // Icon, text, optional action, close button: one row
  // The live region makes a screen reader announce errors at once and the rest politely
  const theme = useTheme();
  const cardStyle = useMemo<ViewStyle>(() => createCardStyle(theme.colors.tooltip, theme.radius.md, theme.space[3]), [theme]);
  // The countdown restarts whenever a repeat folds into the card (the stamp changes)
  useEffect(() => {
    const timer = setTimeout(() => { onDismiss(item.id); }, item.durationMs);
    return () => { clearTimeout(timer); };
  }, [item.id, item.stamp, item.durationMs, onDismiss]);
  const ink = theme.colors["on-tooltip"];
  return (
    <View
      style={cardStyle}
      accessibilityRole="alert"
      accessibilityLiveRegion={getLiveRegion(item.level)}
      testID="toast"
    >
      <Icon name={getLevelIcon(item.level)} color={ink} />
      <View style={{ flex: 1 }}>
        {renderTitle(item.title, ink)}
        <AppText variant="ui-small" style={{ color: ink }} testID="toast-text">{getToastText(item)}</AppText>
      </View>
      {renderAction(item, onAction, ink)}
      <Pressable accessibilityRole="button" accessibilityLabel={t("ui.notify.dismiss")} onPress={() => { onDismiss(item.id); }} hitSlop={8} testID="toast-dismiss">
        <Icon name="close" size={16} color={ink} />
      </Pressable>
    </View>
  );
}

/** Warnings and errors interrupt a screen reader; the rest wait their turn. */
function getLiveRegion(level: NotificationItem["level"]): "assertive" | "polite" {
  if (getNotificationPoliteness(level) === "assertive") return "assertive";
  return "polite";
}

/** Folded repeats say how many times. */
function getToastText(item: NotificationItem): string {
  if (item.count > 1) return `${item.message} (${t("ui.notify.repeated", { count: item.count })})`;
  return item.message;
}

/** The bold first line, when the card has a title. */
function renderTitle(title: string | undefined, ink: string): ReactElement | undefined {
  if (title === undefined) return undefined;
  return <AppText variant="ui-label" style={{ color: ink }}>{title}</AppText>;
}

/** The single action button, when the card has one. */
function renderAction(item: NotificationItem, onAction: (item: NotificationItem) => void, ink: string): ReactElement | undefined {
  // A card has at most one action, shown as an underlined word the reader can press
  if (item.actionLabel === undefined) return undefined;
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={item.actionLabel} onPress={() => { onAction(item); }} hitSlop={8} testID="toast-action">
      <AppText variant="ui-label" style={{ color: ink, textDecorationLine: "underline" }}>{item.actionLabel}</AppText>
    </Pressable>
  );
}

/** Icon of a level. */
function getLevelIcon(level: NotificationItem["level"]): IconName {
  if (level === "success") return "check";
  if (level === "error" || level === "warning") return "alert";
  return "info";
}

/** Style of the card. */
function createCardStyle(background: string, radius: number, pad: number): ViewStyle {
  return { flexDirection: "row", alignItems: "center", gap: pad, padding: pad, borderRadius: radius, backgroundColor: background };
}

const styles = StyleSheet.create({
  zone: { position: "absolute", left: 12, right: 12, gap: 8 },
});
