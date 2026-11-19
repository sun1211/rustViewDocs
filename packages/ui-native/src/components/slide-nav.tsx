import type { ReactElement } from "react";
import { Pressable, View, type ViewStyle } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";
import { IconButton } from "./icon-button.js";

/** Props of the bottom navigation for slides. */
export interface SlideNavProps {
  /** 1-based slide number. */
  readonly page: number;
  readonly total: number;
  readonly onPrevious: () => void;
  readonly onNext: () => void;
  readonly onGrid: () => void;
  readonly onPresent: () => void;
  /** The position text is a button that opens go-to. */
  readonly onPosition: () => void;
}

/** The bar under a slide on a phone (design "MobileNav"): previous, position, next, all slides, and the primary Present button. */
export function SlideNav({ page, total, onPrevious, onNext, onGrid, onPresent, onPosition }: SlideNavProps): ReactElement {
  // Previous and next are disabled at the ends instead of wrapping, so a swipe or tap never loops
  // The position text is a button: pressing it opens the go-to box
  const theme = useTheme();
  const insets = useSafeAreaInsets();
  // The card floats 12 px from the sides and 10 px above the bottom edge (plus the home indicator inset); the spacer pushes grid and Present to the right
  return (
    <View style={getNavStyle(theme, insets.bottom)} accessibilityRole="toolbar" testID="slide-nav">
      <IconButton icon="left" label={t("ui.slide.previous")} onPress={onPrevious} disabled={page <= 1} testID="slide-prev" />
      <Pressable accessibilityRole="button" accessibilityLabel={t("ui.goto.slide")} onPress={onPosition} style={{ minHeight: 44, justifyContent: "center", paddingHorizontal: 8 }} testID="slide-position">
        <AppText variant="ui-label" testID="slide-position-text">{`${page} / ${total}`}</AppText>
      </Pressable>
      <IconButton icon="right" label={t("ui.slide.next")} onPress={onNext} disabled={page >= total} testID="slide-next" />
      <View style={{ flex: 1 }} />
      <IconButton icon="grid" label={t("mobile.slides.all")} onPress={onGrid} testID="slide-grid-button" />
      <Pressable accessibilityRole="button" accessibilityLabel={t("mobile.slides.present")} onPress={onPresent} style={{ minHeight: 40, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 14, borderRadius: theme.radius.md, backgroundColor: theme.colors.action }} testID="present-button">
        <Icon name="play" size={16} color={theme.colors["on-action"]} />
        <AppText variant="ui-label" tone="on-action">{t("mobile.slides.present")}</AppText>
      </Pressable>
    </View>
  );
}

/** The floating card of the design's `.vd-mnav`: hairline, radius-xl and the card shadow (`shadow-card`: a soft 1 + 6 px drop). */
function getNavStyle(theme: ReturnType<typeof useTheme>, bottomInset: number): ViewStyle {
  // The 60 px bar sits above the home indicator; shadow props are iOS, `elevation` is the Android equivalent
  return {
    flexDirection: "row", alignItems: "center", minHeight: 60, marginHorizontal: 12, marginBottom: 10 + bottomInset, paddingHorizontal: theme.space[2],
    backgroundColor: theme.colors.topbar, borderWidth: 1, borderColor: theme.colors.border, borderRadius: theme.radius.xl,
    shadowColor: theme.colors.text, shadowOpacity: 0.06, shadowRadius: 10, shadowOffset: { width: 0, height: 3 }, elevation: 2,
  };
}
