import type { ReactElement, ReactNode } from "react";
import { Pressable, View, type ViewStyle } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { SidebarTab } from "@viewdocs/react";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** Width of the drawer in layout px (design: a 240 px panel; grown a little for 44 px rows). It is full height, flat and round on the right. */
const DRAWER_WIDTH = 280;

/** Props of the drawer. */
export interface DrawerProps {
  /** The tabs (Thumbs, Outline); undefined for a drawer without tabs (slides show thumbnails only). */
  readonly tabs: { readonly active: SidebarTab; readonly onChange: (tab: SidebarTab) => void } | undefined;
  readonly onClose: () => void;
  readonly children?: ReactNode;
}

/** The sidebar as a drawer over a scrim (design "MobileDrawerScreen"): picking a page or heading closes it. */
export function Drawer({ tabs, onClose, children }: DrawerProps): ReactElement {
  // Two siblings side by side: the panel and the scrim that closes it when tapped
  // Bottom padding keeps the thumbnails clear of the home indicator
  const theme = useTheme();
  const insets = useSafeAreaInsets();
  return (
    <View style={{ position: "absolute", top: 0, bottom: 0, left: 0, right: 0, flexDirection: "row" }} testID="drawer-layer">
      <View
        style={{ width: DRAWER_WIDTH, paddingBottom: insets.bottom, backgroundColor: theme.colors.topbar, borderTopRightRadius: theme.radius.lg, borderBottomRightRadius: theme.radius.lg, overflow: "hidden" }}
        accessibilityLabel={t("mobile.drawer.label")}
        testID="drawer"
      >
        {renderTabs(tabs, theme)}
        <View style={{ flex: 1 }}>{children}</View>
      </View>
      <Pressable style={{ flex: 1, backgroundColor: theme.colors.scrim }} onPress={onClose} accessibilityRole="button" accessibilityLabel={t("ui.close")} testID="drawer-scrim" />
    </View>
  );
}

/** The two tabs of the Word drawer, as the design's segmented control: a pill well with a white chip under the active tab. */
function renderTabs(tabs: DrawerProps["tabs"], theme: ReturnType<typeof useTheme>): ReactElement | undefined {
  // The tab list role lets a screen reader announce "tab 1 of 2"
  // Tabs exist only for Word-like documents; slides show thumbnails only
  if (!tabs) return undefined;
  return (
    <View style={{ flexDirection: "row", gap: 4, margin: 10, marginBottom: 0, padding: 4, backgroundColor: theme.colors.hover, borderRadius: theme.radius.pill }} accessibilityRole="tablist">
      <DrawerTab label={t("ui.tab.thumbs")} active={tabs.active === "thumbs"} onPress={() => { tabs.onChange("thumbs"); }} testID="tab-thumbs" />
      <DrawerTab label={t("ui.tab.outline")} active={tabs.active === "outline"} onPress={() => { tabs.onChange("outline"); }} testID="tab-outline" />
    </View>
  );
}

/** One tab of the drawer. */
function DrawerTab({ label, active, onPress, testID }: { readonly label: string; readonly active: boolean; readonly onPress: () => void; readonly testID: string }): ReactElement {
  // Muted text for the inactive tab keeps the active one the only coloured label
  // The active tab is a panel-coloured chip with the accent label and the card shadow; the state is also exposed as the selected state
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="tab"
      accessibilityLabel={label}
      accessibilityState={{ selected: active }}
      onPress={onPress}
      style={[{ flex: 1, minHeight: 44, alignItems: "center", justifyContent: "center", borderRadius: theme.radius.pill }, getChipStyle(active, theme)]}
      testID={testID}
    >
      <AppText variant="ui-label" tone={getTabTone(active)} muted={!active}>{label}</AppText>
    </Pressable>
  );
}

/** The white chip under the active tab (`.vd-tab.is-active`: panel fill and the card shadow); the other tabs have no fill. */
function getChipStyle(active: boolean, theme: ReturnType<typeof useTheme>): ViewStyle {
  if (!active) return {};
  return { backgroundColor: theme.colors.topbar, shadowColor: theme.colors.text, shadowOpacity: 0.06, shadowRadius: 10, shadowOffset: { width: 0, height: 3 }, elevation: 2 };
}

/** The label colour of the active tab. */
function getTabTone(active: boolean): "accent" | undefined {
  if (active) return "accent";
  return undefined;
}
