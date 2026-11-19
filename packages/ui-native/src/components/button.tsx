import { useMemo, type ReactElement } from "react";
import { Pressable, StyleSheet, type ViewStyle } from "react-native";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** Props of a text button. */
export interface ButtonProps {
  readonly label: string;
  readonly onPress: () => void;
  /** One primary per dialog, placed last. */
  readonly primary?: boolean | undefined;
  readonly disabled?: boolean | undefined;
  readonly testID?: string | undefined;
}

/** A text button for dialogs and empty or error states (design "Button": panel fill, `action` when primary; 44 px high on phones). */
export function Button({ label, onPress, primary = false, disabled = false, testID }: ButtonProps): ReactElement {
  // Styles depend on the theme only, so they are built once per theme
  // The visual state (primary, pressed, disabled) is decided by a named function, not inline (convention §8)
  const theme = useTheme();
  const styles = useMemo(() => createStyles(theme.size.touch, theme.radius.md), [theme]);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={onPress}
      testID={testID}
      style={({ pressed }) => getButtonStyle(styles.base, primary, pressed, disabled, theme.colors)}
    >
      <AppText variant="ui-label" tone={getTone(primary)}>{label}</AppText>
    </Pressable>
  );
}

/** The label colour: on-action text on the primary fill, normal text otherwise. */
function getTone(primary: boolean): "on-action" | undefined {
  if (primary) return "on-action";
  return undefined;
}

/** Fill and border for primary, pressed and disabled states. */
function getButtonStyle(base: ViewStyle, primary: boolean, pressed: boolean, disabled: boolean, colors: ReturnType<typeof useTheme>["colors"]): ViewStyle {
  // 1. The primary button fills with `action` (near-black in light, near-white in dark; accent is for selection only); the others are panel-coloured with a hairline
  const style: ViewStyle = primary
    ? { ...base, backgroundColor: colors.action, borderColor: colors.action }
    : { ...base, backgroundColor: colors.topbar, borderColor: colors.border };
  // 2. Pressed buttons dim a little; disabled ones fade
  if (disabled) return { ...style, opacity: 0.5 };
  if (pressed) return { ...style, opacity: 0.8 };
  return style;
}

/** Static styles, built once per theme. */
function createStyles(touch: number, radius: number): { readonly base: ViewStyle } {
  // 18 px of side padding is the design's button padding
  return StyleSheet.create({ base: { minHeight: touch, paddingHorizontal: 18, borderRadius: radius, borderWidth: 1, alignItems: "center", justifyContent: "center" } });
}
