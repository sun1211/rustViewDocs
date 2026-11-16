// The two bars of the sheet screen (design "CellBar", "SheetTabs"): the address box with the read-only formula under the top bar, and
// the strip of sheet tabs along the bottom.
import { useState, type ReactElement } from "react";
import { Pressable, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { SheetSummary } from "@viewdocs/core/domain";
import { clipFormulaText } from "@viewdocs/core/features";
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

/** A 32 px row: the address box (it opens go-to) and the formula text, which is read-only; the chevron shows the whole text. */
export function CellBar({ address, formula, onGoTo }: CellBarProps): ReactElement {
  // Closed, both parts sit on one line and the formula is cut with an ellipsis; open, it wraps in a scroll area of limited height
  const theme = useTheme();
  const [expanded, setExpanded] = useState(false);
  const toggle = (): void => { setExpanded((open) => !open); };
  // The address box is a button (Go to); the formula is plain text because the viewer never edits, but a long press selects it
  return (
    <View style={{ minHeight: theme.size.cellbar + 8, flexDirection: "row", alignItems: getCellBarAlign(expanded), gap: theme.space[2], paddingHorizontal: theme.space[2], backgroundColor: theme.colors.topbar, borderBottomWidth: 1, borderBottomColor: theme.colors.border }} testID="cell-bar">
      <Pressable accessibilityRole="button" accessibilityLabel={t("ui.cell.address")} onPress={onGoTo} style={{ minWidth: 64, minHeight: 36, justifyContent: "center", paddingHorizontal: theme.space[2], borderWidth: 1, borderColor: theme.colors.border, borderRadius: theme.radius.sm }} testID="cell-address">
        <AppText variant="ui-mono" testID="cell-address-text">{address}</AppText>
      </Pressable>
      <View style={{ flex: 1, alignSelf: "center" }}>{renderFormula(expanded, clipFormulaText(formula))}</View>
      <Pressable accessibilityRole="button" accessibilityLabel={getToggleLabel(expanded)} accessibilityState={{ expanded }} onPress={toggle} style={{ width: 36, minHeight: 36, alignItems: "center", justifyContent: "center" }} testID="cell-formula-toggle">
        <Icon name={getToggleIcon(expanded)} size={16} color={theme.colors["text-muted"]} />
      </Pressable>
    </View>
  );
}

/** Closed, the parts are centred on the one line; open, they stay at the top next to the first line of text. */
function getCellBarAlign(expanded: boolean): "center" | "flex-start" {
  if (expanded) return "flex-start";
  return "center";
}

/** The formula: one muted line closed, or all of it in a scroll area (so a very long text cannot push the grid off the screen). */
function renderFormula(expanded: boolean, text: string): ReactElement {
  // Selectable in both states: a long press selects the visible text and offers Copy
  // Open: the height cap sits on the ScrollView, so the text scrolls inside it instead of growing the bar
  if (expanded) {
    return (
      <ScrollView style={{ maxHeight: FORMULA_OPEN_MAX_HEIGHT }} nestedScrollEnabled>
        <AppText variant="ui-mono" muted selectable testID="cell-formula">{text}</AppText>
      </ScrollView>
    );
  }
  return <AppText variant="ui-mono" muted selectable numberOfLines={1} testID="cell-formula">{text}</AppText>;
}

/** The toggle names the action it will take. */
function getToggleLabel(expanded: boolean): string {
  if (expanded) return t("ui.cell.collapse");
  return t("ui.cell.expand");
}

/** Chevron up while the text is open, down while it is one line. */
function getToggleIcon(expanded: boolean): "up" | "down" {
  if (expanded) return "up";
  return "down";
}

/** Tallest the open formula gets (dp, about eight lines); longer text scrolls inside it. */
const FORMULA_OPEN_MAX_HEIGHT = 160;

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
