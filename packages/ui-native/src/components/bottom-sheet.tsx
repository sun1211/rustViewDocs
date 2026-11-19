import { useMemo, type ReactElement, type ReactNode } from "react";
import { Modal, Pressable, StyleSheet, View, type ViewStyle } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** Props of the bottom sheet. */
export interface BottomSheetProps {
  readonly title?: string | undefined;
  readonly onClose: () => void;
  readonly testID?: string | undefined;
  readonly children?: ReactNode;
}

/** The phone replacement for popover menus (design "BottomSheet"): slides up over a scrim; tapping the scrim dismisses. */
export function BottomSheet({ title, onClose, testID, children }: BottomSheetProps): ReactElement {
  // The sheet is a transparent modal: a full-screen scrim that dismisses on tap, and the panel anchored to the bottom edge
  // Bottom padding keeps the last row clear of the home indicator on phones with a gesture bar
  const theme = useTheme();
  const insets = useSafeAreaInsets();
  const styles = useMemo(() => createStyles(theme.colors.scrim, theme.colors.topbar, theme.colors["border-strong"], theme.radius.xl), [theme]);
  return (
    <Modal transparent animationType="slide" onRequestClose={onClose} supportedOrientations={["portrait", "landscape"]}>
      <View style={styles.fill} testID={testID}>
        <Pressable style={styles.scrim} onPress={onClose} accessibilityRole="button" accessibilityLabel="Close" testID="sheet-scrim" />
        <View style={[styles.sheet, { paddingBottom: insets.bottom + theme.space[2] }]} accessibilityViewIsModal>
          <View style={styles.grab} />
          {renderTitle(title)}
          {children}
        </View>
      </View>
    </Modal>
  );
}

/** The optional title row. */
function renderTitle(title: string | undefined): ReactElement | undefined {
  if (title === undefined) return undefined;
  return <AppText variant="ui-label" muted numberOfLines={1} style={{ paddingHorizontal: 16, paddingBottom: 8 }}>{title}</AppText>;
}

/** Static styles, built once per theme. */
function createStyles(scrim: string, surface: string, grab: string, radius: number): { readonly fill: ViewStyle; readonly scrim: ViewStyle; readonly sheet: ViewStyle; readonly grab: ViewStyle } {
  // One fill for the modal, a scrim behind the panel, and rounded top corners on the panel (design "BottomSheet": radius-xl, 10 px above the handle, 8 px under it)
  return StyleSheet.create({
    fill: { flex: 1, justifyContent: "flex-end" },
    scrim: { ...StyleSheet.absoluteFill as object, backgroundColor: scrim },
    sheet: { backgroundColor: surface, borderTopLeftRadius: radius, borderTopRightRadius: radius, paddingTop: 10 },
    grab: { alignSelf: "center", width: 36, height: 4, borderRadius: 2, backgroundColor: grab, marginBottom: 8 },
  });
}
