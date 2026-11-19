import { useMemo, type ReactElement, type ReactNode } from "react";
import { KeyboardAvoidingView, Modal, Platform, ScrollView, StyleSheet, View, type ViewStyle } from "react-native";
import { Icon, type IconName } from "../icons/icon.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** What a dialog is about, which sets the badge colour: information, caution or danger. */
export type ModalTone = "info" | "warning" | "danger";

/** Props of the dialog frame. */
export interface CardModalProps {
  readonly title: string;
  /** Glyph in the rounded-square badge before the title; the badge is left out when absent. */
  readonly icon?: IconName | undefined;
  readonly tone?: ModalTone | undefined;
  /** The buttons, rightmost last. */
  readonly actions: ReactNode;
  /** Called by the system back gesture / hardware back button. */
  readonly onRequestClose: () => void;
  readonly testID: string;
  readonly children?: ReactNode;
}

/** The scrim, the dialog card, its title, body and the action row (design "ConfirmModal" and "PasswordModal"). */
export function CardModal({ title, icon, tone = "info", actions, onRequestClose, testID, children }: CardModalProps): ReactElement {
  // Taps outside the card do nothing: a dialog asks a question and must be answered with one of its buttons
  // A transparent fade modal: the scrim centres the card and moves up when the keyboard opens
  // The body scrolls so a long list (warnings, properties) never pushes the buttons off screen
  const theme = useTheme();
  const styles = useMemo(() => createStyles(theme.colors.scrim, theme.colors.topbar, theme.radius.xl, theme.space[4], theme.colors.border), [theme]);
  return (
    <Modal transparent animationType="fade" onRequestClose={onRequestClose} supportedOrientations={["portrait", "landscape"]}>
      <KeyboardAvoidingView style={styles.scrim} behavior={getKeyboardBehavior()}>
        <View style={styles.card} accessibilityViewIsModal accessibilityLabel={title} testID={testID}>
          <View style={styles.head}>
            {renderBadge(icon, tone, theme.colors, theme.radius.md)}
            <View style={{ flex: 1 }}><AppText variant="ui-title" testID={`${testID}-title`}>{title}</AppText></View>
          </View>
          <ScrollView style={styles.body} keyboardShouldPersistTaps="handled">{children}</ScrollView>
          <View style={styles.actions}>{actions}</View>
        </View>
      </KeyboardAvoidingView>
    </Modal>
  );
}

/** iOS lifts the card with padding; Android resizes the window itself. */
function getKeyboardBehavior(): "padding" | undefined {
  if (Platform.OS === "ios") return "padding";
  return undefined;
}

/** The rounded-square icon badge before the title, when the dialog has an icon. */
function renderBadge(icon: IconName | undefined, tone: ModalTone, colors: ReturnType<typeof useTheme>["colors"], radius: number): ReactElement | undefined {
  // Warning and danger dialogs use their own accent so the reason for the question is clear at a glance
  if (icon === undefined) return undefined;
  // The badge colour follows the tone: accent for information, orange for caution, red for danger
  const color = getToneColor(tone, colors);
  // The design's badge is a 40 px rounded square (radius-md), not a circle
  return (
    <View style={{ width: 40, height: 40, borderRadius: radius, alignItems: "center", justifyContent: "center", backgroundColor: colors["accent-tint"], marginRight: 12 }} testID="modal-badge">
      <Icon name={icon} color={color} />
    </View>
  );
}

/** Foreground colour of the badge for a tone. */
function getToneColor(tone: ModalTone, colors: ReturnType<typeof useTheme>["colors"]): string {
  if (tone === "danger") return colors.danger;
  if (tone === "warning") return colors["hit-current"];
  return colors.accent;
}

/** Static styles, built once per theme. */
function createStyles(scrim: string, surface: string, radius: number, pad: number, border: string): Record<"scrim" | "card" | "head" | "body" | "actions", ViewStyle> {
  // The card has a hairline border so it stays visible against the scrim in dark mode
  // Card width is capped so it stays a dialog on a tablet instead of stretching across the screen
  return StyleSheet.create({
    scrim: { flex: 1, backgroundColor: scrim, alignItems: "center", justifyContent: "center", padding: pad },
    card: { width: "100%", maxWidth: 440, maxHeight: "86%", backgroundColor: surface, borderRadius: radius, borderWidth: StyleSheet.hairlineWidth, borderColor: border, padding: 28 },
    head: { flexDirection: "row", alignItems: "center", marginBottom: pad / 2 },
    body: { flexGrow: 0 },
    actions: { flexDirection: "row", justifyContent: "flex-end", gap: pad / 2, marginTop: pad },
  });
}
