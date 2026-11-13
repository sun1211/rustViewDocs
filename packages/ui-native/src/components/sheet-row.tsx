import type { ReactElement } from "react";
import { Pressable, View } from "react-native";
import { Icon, type IconName } from "../icons/icon.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** Props of one row of a bottom sheet or list. */
export interface SheetRowProps {
  readonly icon?: IconName | undefined;
  readonly label: string;
  /** A value or hint shown at the right edge. */
  readonly hint?: string | undefined;
  readonly checked?: boolean;
  readonly disabled?: boolean;
  readonly onPress: () => void;
  readonly testID?: string | undefined;
}

/** A 48 px menu row: icon, label, optional hint and a check mark (design "BottomSheet" rows). */
export function SheetRow({ icon, label, hint, checked = false, disabled = false, onPress, testID }: SheetRowProps): ReactElement {
  // The row grows with larger system text sizes because only a minimum height is set
  // One row is one touch target of at least 48 px; the check mark and the hint sit at the right edge
  // Disabled rows stay visible but fade, with the state exposed to screen readers
  const theme = useTheme();
  return (
    <Pressable
      accessibilityRole="menuitem"
      accessibilityLabel={getRowLabel(label, hint)}
      accessibilityState={{ disabled, checked }}
      disabled={disabled}
      onPress={onPress}
      testID={testID}
      style={({ pressed }) => getRowStyle(pressed, disabled, theme)}
    >
      {renderIcon(icon, theme.colors["text-muted"])}
      <View style={{ flex: 1 }}><AppText variant="ui-body">{label}</AppText></View>
      {renderHint(hint)}
      {renderCheck(checked, theme.colors.accent)}
    </Pressable>
  );
}

/** The accessible name of a row: the label, then the current value when there is one ("Paper, Dark"). */
function getRowLabel(label: string, hint: string | undefined): string {
  if (hint === undefined) return label;
  return `${label}, ${hint}`;
}

/** Layout, pressed fill and disabled fade of a row. */
function getRowStyle(pressed: boolean, disabled: boolean, theme: ReturnType<typeof useTheme>): { minHeight: number; flexDirection: "row"; alignItems: "center"; paddingHorizontal: number; gap: number; backgroundColor: string; opacity: number } {
  const background = pressed ? theme.colors.pressed : "transparent";
  const opacity = disabled ? 0.45 : 1;
  return { minHeight: 48, flexDirection: "row", alignItems: "center", paddingHorizontal: theme.space[4], gap: theme.space[3], backgroundColor: background, opacity };
}

/** The leading icon, when the row has one. */
function renderIcon(icon: IconName | undefined, color: string): ReactElement | undefined {
  if (icon === undefined) return undefined;
  return <Icon name={icon} color={color} />;
}

/** The hint text, when there is one. */
function renderHint(hint: string | undefined): ReactElement | undefined {
  if (hint === undefined) return undefined;
  return <AppText variant="ui-small" muted>{hint}</AppText>;
}

/** The check mark of a selected option. */
function renderCheck(checked: boolean, color: string): ReactElement | undefined {
  if (!checked) return undefined;
  return <Icon name="check" color={color} />;
}
