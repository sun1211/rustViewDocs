import type { ReactElement } from "react";
import { Pressable, View } from "react-native";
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
  // The home indicator inset keeps the buttons reachable; the spacer pushes grid and Present to the right
  return (
    <View style={{ flexDirection: "row", alignItems: "center", paddingBottom: insets.bottom, paddingHorizontal: theme.space[2], backgroundColor: theme.colors.topbar, borderTopWidth: 1, borderTopColor: theme.colors.border }} accessibilityRole="toolbar" testID="slide-nav">
      <IconButton icon="left" label={t("ui.slide.previous")} onPress={onPrevious} disabled={page <= 1} testID="slide-prev" />
      <Pressable accessibilityRole="button" accessibilityLabel={t("ui.goto.slide")} onPress={onPosition} style={{ minHeight: 44, justifyContent: "center", paddingHorizontal: 8 }} testID="slide-position">
        <AppText variant="ui-label" testID="slide-position-text">{`${page} / ${total}`}</AppText>
      </Pressable>
      <IconButton icon="right" label={t("ui.slide.next")} onPress={onNext} disabled={page >= total} testID="slide-next" />
      <View style={{ flex: 1 }} />
      <IconButton icon="grid" label={t("mobile.slides.all")} onPress={onGrid} testID="slide-grid-button" />
      <Pressable accessibilityRole="button" accessibilityLabel={t("mobile.slides.present")} onPress={onPresent} style={{ minHeight: 40, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 14, borderRadius: theme.radius.sm, backgroundColor: theme.colors.accent }} testID="present-button">
        <Icon name="play" size={16} color={theme.colors["on-accent"]} />
        <AppText variant="ui-label" tone="on-accent">{t("mobile.slides.present")}</AppText>
      </Pressable>
    </View>
  );
}
