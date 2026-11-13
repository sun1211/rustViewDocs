import type { ReactElement } from "react";
import { View } from "react-native";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** Props of the floating chip. */
export interface PageIndicatorProps {
  /** 1-based number of the page being read. */
  readonly page: number;
  readonly total: number;
  readonly noun?: "page" | "slide";
}

/** A pill floating at the bottom centre: the page box is a button in the top bar, this shows where you are while you scroll. */
export function PageIndicator({ page, total, noun = "page" }: PageIndicatorProps): ReactElement {
  // The chip ignores touches (pointerEvents none) so it never blocks scrolling underneath
  // It is announced as one label, "Page 3 of 24"
  const theme = useTheme();
  const text = t(noun === "slide" ? "viewer.slide-of" : "viewer.page-of", { page, slide: page, count: total });
  return (
    <View pointerEvents="none" style={{ position: "absolute", bottom: 16, left: 0, right: 0, alignItems: "center" }}>
      <View style={{ paddingHorizontal: 14, paddingVertical: 6, borderRadius: theme.radius.pill, backgroundColor: theme.colors.tooltip }} accessibilityLabel={text} testID="page-indicator">
        <AppText variant="ui-label" tone="on-accent" style={{ color: theme.colors["on-tooltip"] }}>{text}</AppText>
      </View>
    </View>
  );
}
