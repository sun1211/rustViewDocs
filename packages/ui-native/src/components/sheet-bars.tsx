// The two bars of the sheet screen (design "CellBar", "SheetTabs"): the address box with the read-only formula under the top bar, and
// the strip of sheet tabs along the bottom.
import type { ReactElement } from "react";
import { Pressable, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { SheetSummary } from "@viewdocs/core/domain";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** Props of the cell bar. */
export interface CellBarProps {
  readonly address: string;
  /** The formula, or the raw value when the cell has none. */
  readonly formula: string;
  readonly onGoTo: () => void;
}

/** A 32 px row: the address box (it opens go-to) and the formula text, which is read-only. */
export function CellBar({ address, formula, onGoTo }: CellBarProps): ReactElement {
  // Both parts sit on one line; the formula takes the room the address box leaves and is cut with an ellipsis
  const theme = useTheme();
  // The address box is a button (Go to); the formula is plain text because the viewer never edits
  return (
    <View style={{ minHeight: theme.size.cellbar + 8, flexDirection: "row", alignItems: "center", gap: theme.space[2], paddingHorizontal: theme.space[2], backgroundColor: theme.colors.topbar, borderBottomWidth: 1, borderBottomColor: theme.colors.border }} testID="cell-bar">
      <Pressable accessibilityRole="button" accessibilityLabel={t("ui.cell.address")} onPress={onGoTo} style={{ minWidth: 64, minHeight: 36, justifyContent: "center", paddingHorizontal: theme.space[2], borderWidth: 1, borderColor: theme.colors.border, borderRadius: theme.radius.sm }} testID="cell-address">
        <AppText variant="ui-mono" testID="cell-address-text">{address}</AppText>
      </Pressable>
      <View style={{ flex: 1 }}><AppText variant="ui-mono" muted numberOfLines={1} testID="cell-formula">{formula}</AppText></View>
    </View>
  );
}

/** Props of the sheet tabs. */
export interface SheetTabsProps {
  readonly sheets: readonly SheetSummary[];
  readonly active: number;
  readonly onSelect: (index: number) => void;
}

/** The sheet tabs along the bottom: they scroll sideways, the active one is tinted, hidden sheets are italic and tagged. */
export function SheetTabs({ sheets, active, onSelect }: SheetTabsProps): ReactElement {
  // The strip scrolls sideways when a workbook has more sheets than fit
  const theme = useTheme();
  const insets = useSafeAreaInsets();
  // The home indicator sits under the strip, so its inset is added below the tabs
  return (
    <View style={{ paddingBottom: insets.bottom, backgroundColor: theme.colors.sidebar, borderTopWidth: 1, borderTopColor: theme.colors.border }} testID="sheet-tabs">
      <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ paddingHorizontal: theme.space[2] }} accessibilityRole="tablist" accessibilityLabel={t("mobile.sheet.tabs")}>
        {sheets.map((sheet, i) => <SheetTab key={i} sheet={sheet} active={i === active} onPress={() => { onSelect(i); }} />)}
      </ScrollView>
    </View>
  );
}

/** One tab. */
function SheetTab({ sheet, active, onPress }: { readonly sheet: SheetSummary; readonly active: boolean; readonly onPress: () => void }): ReactElement {
  // A tab is a button with the selected state exposed to screen readers
  // Hidden sheets stay reachable but are muted
  const theme = useTheme();
  const hidden = sheet.visibility !== "visible";
  // The active tab has the tint and an accent underline; a hidden sheet shows the eye-off mark
  return (
    <Pressable
      accessibilityRole="tab"
      accessibilityLabel={sheet.name}
      accessibilityState={{ selected: active }}
      onPress={onPress}
      style={{ minHeight: 44, flexDirection: "row", alignItems: "center", gap: 4, paddingHorizontal: theme.space[3], backgroundColor: getTint(active, theme.colors["accent-tint"]), borderBottomWidth: 2, borderBottomColor: getTint(active, theme.colors.accent) }}
      testID="sheet-tab"
    >
      {renderHidden(hidden, theme.colors["text-muted"])}
      <AppText variant="ui-label" tone={getTone(active)} muted={hidden}>{sheet.name}</AppText>
    </Pressable>
  );
}

/** The tint (or underline) colour of the active tab, nothing for the others. */
function getTint(active: boolean, color: string): string {
  if (active) return color;
  return "transparent";
}

/** The label colour of the active tab. */
function getTone(active: boolean): "accent" | undefined {
  if (active) return "accent";
  return undefined;
}

/** The eye-off mark of a hidden sheet. */
function renderHidden(hidden: boolean, color: string): ReactElement | undefined {
  if (!hidden) return undefined;
  return <Icon name="eyeoff" size={14} color={color} />;
}
