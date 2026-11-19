import type { ReactElement, ReactNode } from "react";
import { Text, type StyleProp, type TextStyle } from "react-native";
import type { TYPE } from "@viewdocs/tokens";
import { useTheme } from "../theme/theme-context.js";

/** Props of themed text. */
export interface AppTextProps {
  readonly variant?: keyof typeof TYPE | undefined;
  /** Muted text colour (secondary information). */
  readonly muted?: boolean | undefined;
  /** A theme colour name overriding the default text colour. */
  readonly tone?: "danger" | "accent" | "on-accent" | "on-action" | "success" | undefined;
  readonly numberOfLines?: number | undefined;
  /** Long press selects and copies the text (the formula bar). */
  readonly selectable?: boolean | undefined;
  readonly style?: StyleProp<TextStyle> | undefined;
  readonly testID?: string | undefined;
  readonly children?: ReactNode;
}

/** Text in a type style of the design system, in a theme colour; scales with the system text size (Dynamic Type). */
export function AppText({ variant = "ui-body", muted = false, tone, numberOfLines, selectable, style, testID, children }: AppTextProps): ReactElement {
  const theme = useTheme();
  const token = theme.text[variant];
  // The colour: an explicit tone wins, then muted, then the normal text colour
  const color = getTextColor(theme.colors, muted, tone);
  const base: TextStyle = { fontSize: token.size, lineHeight: token.line, fontWeight: token.weight, letterSpacing: token.tracking, color };
  return <Text numberOfLines={numberOfLines} selectable={selectable} style={[base, style]} testID={testID}>{children}</Text>;
}

/** Colour of a text: tone, muted or normal. */
function getTextColor(colors: ReturnType<typeof useTheme>["colors"], muted: boolean, tone: AppTextProps["tone"]): string {
  // An explicit tone wins over everything; muted text is the secondary colour; otherwise the primary text colour
  if (tone === "danger") return colors.danger;
  if (tone === "accent") return colors.accent;
  if (tone === "on-accent") return colors["on-accent"];
  // `on-action` is the label of the near-black primary button (accent is for selection, never a button fill)
  if (tone === "on-action") return colors["on-action"];
  if (tone === "success") return colors.success;
  if (muted) return colors["text-muted"];
  return colors.text;
}
