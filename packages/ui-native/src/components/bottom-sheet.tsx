import { useMemo, type ReactElement, type ReactNode } from "react";
import { Modal, Pressable, StyleSheet, View, useWindowDimensions, type ViewStyle } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** Props of the bottom sheet. */
export interface BottomSheetProps {
  readonly title?: string | undefined;
  readonly onClose: () => void;
  readonly testID?: string | undefined;
  /** The tall variant (design `.vd-sheet--tall`): as high as the content, up to 56 pt below the top, so a long body scrolls under a fixed head. */
  readonly tall?: boolean | undefined;
  readonly children?: ReactNode;
}

/** The phone replacement for popover menus (design "BottomSheet"): slides up over a scrim; tapping the scrim dismisses. */
export function BottomSheet({ title, onClose, testID, tall = false, children }: BottomSheetProps): ReactElement {
  // The sheet is a transparent modal: a full-screen scrim that dismisses on tap, and the panel anchored to the bottom edge
  // Bottom padding keeps the last row clear of the home indicator on phones with a gesture bar
  const theme = useTheme();
  const insets = useSafeAreaInsets();
  // The window height only matters to the tall variant, which caps itself below the top of the screen
  const { height } = useWindowDimensions();
  const styles = useMemo(() => createStyles(theme.colors.scrim, theme.colors.topbar, theme.colors["border-strong"], theme.radius.xl), [theme]);
  return (
    <Modal transparent animationType="slide" onRequestClose={onClose} supportedOrientations={["portrait", "landscape"]}>
      <View style={styles.fill} testID={testID}>
        <Pressable style={styles.scrim} onPress={onClose} accessibilityRole="button" accessibilityLabel="Close" testID="sheet-scrim" />
        <View style={[styles.sheet, { paddingBottom: insets.bottom + theme.space[2] }, getTallStyle(tall, height, insets.top)]} accessibilityViewIsModal>
          <View style={styles.grab} />
          {renderTitle(title)}
          {children}
        </View>
      </View>
    </Modal>
  );
}

/** The tall variant's cap: the window height less the status bar inset and the design's 56 pt left uncovered at the top. */
function getTallStyle(tall: boolean, windowHeight: number, topInset: number): ViewStyle {
  // A normal sheet is as high as its rows; only the tall one is capped (its body scrolls inside the cap)
  if (!tall) return {};
  return { maxHeight: windowHeight - topInset - 56 };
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
