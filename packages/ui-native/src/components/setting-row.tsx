// Rows of the settings sheet (design "SettingRow", `.vd-setrow`, `.vd-setgroup`, `.vd-setlabel`).
import { Children, Fragment, isValidElement, type ReactElement, type ReactNode } from "react";
import { Pressable, View, type ViewStyle } from "react-native";
import { Icon, type IconName } from "../icons/icon.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** Props of one setting row. */
export interface SettingRowProps {
  readonly icon?: IconName | undefined;
  readonly label: string;
  /** A second line under the label (what the setting applies to). */
  readonly note?: string | undefined;
  /** A value shown at the right edge ("3 files"). */
  readonly hint?: string | undefined;
  /** A chevron at the right edge: the row opens a page. */
  readonly chevron?: boolean | undefined;
  /** A control at the right edge (a switch). */
  readonly trailing?: ReactElement | undefined;
  /** Makes the whole row a button (clear, open a page); rows with their own control leave it out. */
  readonly onPress?: (() => void) | undefined;
  readonly disabled?: boolean | undefined;
  readonly testID: string;
  /** Below the main line, full width (a segmented control): the design's "stack" rows. */
  readonly children?: ReactNode;
}

/** A row at least 56 pt high: icon, label with an optional note, then a hint, chevron or control at the right; children stack below. */
export function SettingRow({ icon, label, note, hint, chevron = false, trailing, onPress, disabled = false, testID, children }: SettingRowProps): ReactElement {
  // The main line and the stacked children share one box; only a row with an action is a button
  const theme = useTheme();
  const content = (
    <>
      <View style={{ flexDirection: "row", alignItems: "center", gap: theme.space[3] }}>
        {renderIcon(icon, theme.colors["text-muted"])}
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText variant="ui-body">{label}</AppText>
          {renderNote(note)}
        </View>
        {renderHint(hint)}
        {renderChevron(chevron, theme.colors["text-muted"])}
        {trailing}
      </View>
      {children}
    </>
  );
  // The box is the design's row: at least 56 pt, 10 / 16 padding, 10 between the main line and what is stacked below
  const box: ViewStyle = { minHeight: 56, paddingVertical: 10, paddingHorizontal: theme.space[4], justifyContent: "center", gap: 10, opacity: getOpacity(disabled) };
  // 1. A row without an action is plain content (its own control, such as the switch, handles the touch)
  if (onPress === undefined) return <View style={box} testID={testID}>{content}</View>;
  // 2. A pressable row names its value too ("Clear recent files, 3 files") and says when it is disabled
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={getRowLabel(label, hint)}
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => ({ ...box, backgroundColor: getPressedFill(pressed, theme.colors.pressed) })}
      testID={testID}
    >
      {content}
    </Pressable>
  );
}

/** Disabled rows stay visible but fade, as in the menu rows. */
function getOpacity(disabled: boolean): number {
  if (disabled) return 0.45;
  return 1;
}

/** A pressed row gets the pressed tint; at rest it is transparent so the group's fill shows. */
function getPressedFill(pressed: boolean, tint: string): string {
  if (pressed) return tint;
  return "transparent";
}

/** The accessible name of a pressable row: the label, then its value when it has one. */
function getRowLabel(label: string, hint: string | undefined): string {
  if (hint === undefined) return label;
  return `${label}, ${hint}`;
}

/** The leading icon, muted. */
function renderIcon(icon: IconName | undefined, color: string): ReactElement | undefined {
  if (icon === undefined) return undefined;
  return <Icon name={icon} color={color} />;
}

/** The note line (12 pt, muted), when the row has one. */
function renderNote(note: string | undefined): ReactElement | undefined {
  if (note === undefined) return undefined;
  return <AppText variant="ui-small" muted>{note}</AppText>;
}

/** The value at the right edge (13 pt, regular weight, muted), when the row has one. */
function renderHint(hint: string | undefined): ReactElement | undefined {
  if (hint === undefined) return undefined;
  return <AppText variant="ui-label" muted style={{ fontWeight: "400" }}>{hint}</AppText>;
}

/** The 16 pt chevron of a row that opens a page. */
function renderChevron(chevron: boolean, color: string): ReactElement | undefined {
  if (!chevron) return undefined;
  return <Icon name="right" size={16} color={color} />;
}

/** The uppercase label above a group (12 pt, medium, tracked 0.04 em, muted). */
export function SettingLabel({ children }: { readonly children: string }): ReactElement {
  // 0.04 em of a 12 pt face is 0.48 pt of letter spacing; the padding is the design's 12 / 4 / 6
  const theme = useTheme();
  return (
    <View style={{ paddingTop: theme.space[3], paddingHorizontal: theme.space[1], paddingBottom: 6 }}>
      <AppText variant="ui-small" muted style={{ fontWeight: "500", letterSpacing: 0.48, textTransform: "uppercase" }}>{children}</AppText>
    </View>
  );
}

/** A group of rows on the sidebar well with a hairline, round corners and a hairline between the rows. */
export function SettingGroup({ children }: { readonly children: ReactNode }): ReactElement {
  // `overflow: hidden` keeps the first and last rows inside the rounded corners
  const theme = useTheme();
  // Each child row is preceded by a divider except the first (the design's `.vd-setrow + .vd-setrow` rule)
  const rows = Children.toArray(children);
  return (
    <View style={{ backgroundColor: theme.colors.sidebar, borderWidth: 1, borderColor: theme.colors.border, borderRadius: theme.radius.lg, overflow: "hidden" }}>
      {rows.map((row, index) => (
        <Fragment key={getRowKey(row, index)}>
          {renderDivider(index > 0, theme.colors.border)}
          {row}
        </Fragment>
      ))}
    </View>
  );
}

/** A stable key for a child: its own key when React gave it one, otherwise its position. */
function getRowKey(row: ReactNode, index: number): string {
  // `Children.toArray` gives every element a key; anything else (text) falls back to its position
  if (isValidElement(row)) return String(row.key ?? index);
  return String(index);
}

/** The 1 pt line between two rows (the design's `.vd-setrow + .vd-setrow` border). */
function renderDivider(show: boolean, color: string): ReactElement | undefined {
  if (!show) return undefined;
  return <View style={{ height: 1, backgroundColor: color }} />;
}
