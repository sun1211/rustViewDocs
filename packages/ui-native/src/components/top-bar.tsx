import type { ReactElement } from "react";
import { Pressable, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { DocumentKind } from "@viewdocs/core/domain";
import { Icon, getKindIcon, type IconName } from "../icons/icon.js";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";
import { IconButton } from "./icon-button.js";

/** Props of the top bar (design "TopBar", `mobile` form: toggle, name, page box, search, more). */
export interface TopBarProps {
  readonly name: string;
  readonly kind: DocumentKind;
  /** The sidebar toggle; left out for documents without a sidebar. */
  readonly onToggleSidebar: (() => void) | undefined;
  readonly sidebarOpen: boolean;
  /** "3 / 24" style position chip that opens go-to; undefined for sheets. */
  readonly position: string | undefined;
  readonly onPosition: (() => void) | undefined;
  readonly onSearch: (() => void) | undefined;
  readonly searchOpen: boolean;
  readonly onMore: () => void;
  /** Present button for slides (the phone puts it in the bottom bar instead). */
  readonly onName: () => void;
}

/** One 48 px row under the status bar: no ribbons, no second row. */
export function TopBar(p: TopBarProps): ReactElement {
  // Left and right insets matter in landscape, where the notch sits beside the bar
  // The top padding is the status bar height, so the bar sits under the clock and notch
  // One 48 px row: toggle, file chip that fills the middle, position chip, search, more
  const theme = useTheme();
  const insets = useSafeAreaInsets();
  return (
    <View
      style={{ paddingTop: insets.top, paddingLeft: insets.left, paddingRight: insets.right, backgroundColor: theme.colors.topbar, borderBottomWidth: 1, borderBottomColor: theme.colors.border }}
      testID="top-bar"
    >
      <View style={{ height: theme.size.topbar, flexDirection: "row", alignItems: "center", paddingHorizontal: theme.space[1] }}>
        {renderToggle(p)}
        <FileChip name={p.name} kind={p.kind} onPress={p.onName} />
        {renderPosition(p)}
        {renderSearch(p)}
        <IconButton icon="more" label={t("ui.more")} onPress={p.onMore} testID="more-button" />
      </View>
    </View>
  );
}

/** The sidebar toggle, when the document has a sidebar. */
function renderToggle(p: TopBarProps): ReactElement | undefined {
  if (!p.onToggleSidebar) return undefined;
  return <IconButton icon="menu" label={t("ui.sidebar-toggle")} active={p.sidebarOpen} onPress={p.onToggleSidebar} testID="sidebar-toggle" />;
}

/** The position chip (page n / total), when the document has pages. */
function renderPosition(p: TopBarProps): ReactElement | undefined {
  if (p.position === undefined || !p.onPosition) return undefined;
  return <PositionChip text={p.position} onPress={p.onPosition} />;
}

/** The search button, when the document is searchable. */
function renderSearch(p: TopBarProps): ReactElement | undefined {
  if (!p.onSearch) return undefined;
  return <IconButton icon="search" label={t("ui.search.label")} active={p.searchOpen} onPress={p.onSearch} testID="search-button" />;
}

/** Format icon and file name; pressing it opens the document properties. */
function FileChip({ name, kind, onPress }: { readonly name: string; readonly kind: DocumentKind; readonly onPress: () => void }): ReactElement {
  // The chip takes all the room the buttons leave, and shrinks the name instead of pushing them off
  // The name is cut with an ellipsis; pressing the chip opens the document properties
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={name}
      onPress={onPress}
      style={{ flex: 1, minWidth: 0, minHeight: theme.size.touch, flexDirection: "row", alignItems: "center", gap: theme.space[2], paddingHorizontal: theme.space[2] }}
      testID="file-chip"
    >
      <Icon name={getKindIcon(kind)} color={theme.colors["text-muted"]} />
      <View style={{ flexShrink: 1 }}><AppText variant="ui-label" numberOfLines={1} testID="file-name">{name}</AppText></View>
    </Pressable>
  );
}

/** "3 / 24": opens the go-to box. */
function PositionChip({ text, onPress }: { readonly text: string; readonly onPress: () => void }): ReactElement {
  // The chip is at least a touch target wide even for a one-digit page number
  // The chip is a button that opens the go-to box; its text is the position the user is at
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={text}
      onPress={onPress}
      style={{ minHeight: theme.size.touch, minWidth: theme.size.touch, paddingHorizontal: theme.space[2], justifyContent: "center", alignItems: "center", borderRadius: theme.radius.md }}
      testID="position-chip"
    >
      <AppText variant="ui-label" muted testID="position-text">{text}</AppText>
    </Pressable>
  );
}

/** Icon name for "more" menus (re-exported so screens need not import the icon module). */
export const MORE_ICON: IconName = "more";
