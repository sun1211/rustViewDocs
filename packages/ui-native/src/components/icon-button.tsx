import { useMemo, type ReactElement } from "react";
import { Pressable, StyleSheet, type ViewStyle } from "react-native";
import { Icon, type IconName } from "../icons/icon.js";
import { useTheme } from "../theme/theme-context.js";

/** Props of an icon button. */
export interface IconButtonProps {
  readonly icon: IconName;
  /** The accessible name and the test label; always required (the design never shows text beside an icon button). */
  readonly label: string;
  readonly onPress: () => void;
  readonly active?: boolean | undefined;
  readonly disabled?: boolean | undefined;
  readonly testID?: string | undefined;
  readonly size?: number | undefined;
}

/** A 44 px touch target holding a 20 px icon (design "IconButton", grown to the phone touch size). */
export function IconButton({ icon, label, onPress, active = false, disabled = false, testID, size }: IconButtonProps): ReactElement {
  // The touch target is 44 px; the icon inside stays 20 px (design "IconButton")
  // hitSlop widens the target a little more without changing the layout
  const theme = useTheme();
  const styles = useMemo(() => createStyles(theme.size.touch, theme.radius.md), [theme]);
  // Active buttons use the accent tint and accent colour; others are muted
  const color = getColor(theme.colors, active, disabled);
  const iconSize = size ?? theme.size.icon;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled, selected: active }}
      disabled={disabled}
      onPress={onPress}
      testID={testID}
      style={({ pressed }) => getButtonStyle(styles.base, pressed, active, theme.colors)}
      hitSlop={4}
    >
      <Icon name={icon} size={iconSize} color={color} />
    </Pressable>
  );
}

/** Icon colour for a state. */
function getColor(colors: ReturnType<typeof useTheme>["colors"], active: boolean, disabled: boolean): string {
  if (disabled) return colors["border-strong"];
  if (active) return colors.accent;
  return colors["text-muted"];
}

/** Background for the pressed and active states. */
function getButtonStyle(base: ViewStyle, pressed: boolean, active: boolean, colors: ReturnType<typeof useTheme>["colors"]): ViewStyle {
  if (active) return { ...base, backgroundColor: colors["accent-tint"] };
  if (pressed) return { ...base, backgroundColor: colors.pressed };
  return base;
}

/** Static styles, built once per theme. */
function createStyles(touch: number, radius: number): { readonly base: ViewStyle } {
  return StyleSheet.create({ base: { width: touch, height: touch, borderRadius: radius, alignItems: "center", justifyContent: "center" } });
}
