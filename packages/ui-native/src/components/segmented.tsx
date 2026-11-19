// Segmented control (design "Segmented"): a pill track with one chip per option; the chosen chip is white with accent text.
import type { ReactElement } from "react";
import { Pressable, View, type ViewStyle } from "react-native";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** One choice of a segmented control. */
export interface SegmentedOption<T extends string> {
  readonly value: T;
  readonly label: string;
}

/** Props of the segmented control. */
export interface SegmentedProps<T extends string> {
  /** The accessible name of the group ("Theme"); the design passes it as the radio group's label. */
  readonly label: string;
  readonly options: readonly SegmentedOption<T>[];
  readonly value: T;
  readonly onChange: (value: T) => void;
  /** Each chip is `<testID>-<value>`. */
  readonly testID: string;
}

/** Chip height on a phone (design: 36 px chips, 40 px on phones), which makes the track 48 pt: above the 44 pt touch target. */
const CHIP_HEIGHT = 40;

/** A short exclusive choice (Theme, Page paper, Page layout): anything longer belongs in a sheet picker. */
export function Segmented<T extends string>({ label, options, value, onChange, testID }: SegmentedProps<T>): ReactElement {
  // The track is a radio group; each chip is a radio that says whether it is the chosen one
  // Pressing the chosen chip changes nothing, so it does not ask for a save
  const theme = useTheme();
  return (
    <View
      accessibilityRole="radiogroup"
      accessibilityLabel={label}
      style={{ flexDirection: "row", gap: 4, padding: 4, backgroundColor: theme.colors.hover, borderRadius: theme.radius.pill }}
      testID={testID}
    >
      {options.map((option) => (
        <Chip key={option.value} label={option.label} active={option.value === value} onPress={() => { if (option.value !== value) onChange(option.value); }} testID={`${testID}-${option.value}`} />
      ))}
    </View>
  );
}

/** Props of one chip. */
interface ChipProps {
  readonly label: string;
  readonly active: boolean;
  readonly onPress: () => void;
  readonly testID: string;
}

/** One option: a pill that fills the track equally, white with accent text when chosen, muted text otherwise. */
function Chip({ label, active, onPress, testID }: ChipProps): ReactElement {
  // The text colour comes from the state through a named function (no conditions inside JSX)
  const theme = useTheme();
  // A radio says by its state whether it is the chosen one, so a screen reader does not depend on the colour change
  // The label is one line: a long translation is cut with an ellipsis rather than growing the track
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityLabel={label}
      accessibilityState={{ checked: active }}
      onPress={onPress}
      style={({ pressed }) => getChipStyle(active, pressed, theme)}
      testID={testID}
    >
      <AppText variant="ui-label" numberOfLines={1} muted={!active} tone={getChipTone(active)}>{label}</AppText>
    </Pressable>
  );
}

/** Accent text on the chosen chip; undefined lets the muted colour of the others apply. */
function getChipTone(active: boolean): "accent" | undefined {
  if (active) return "accent";
  return undefined;
}

/** The chip's box: equal share of the track, pill radius; the chosen one is a white card with the card shadow. */
function getChipStyle(active: boolean, pressed: boolean, theme: ReturnType<typeof useTheme>): ViewStyle {
  // 1. Shared box: equal width (flex 1, minWidth 0 so a long label ellipsizes instead of widening the track), centred label
  const base: ViewStyle = { flex: 1, minWidth: 0, height: CHIP_HEIGHT, paddingHorizontal: theme.space[2], borderRadius: theme.radius.pill, alignItems: "center", justifyContent: "center" };
  // 2. The chosen chip: `topbar` fill and `shadow-card` (the iOS shadow props and the Android elevation)
  if (active) {
    return { ...base, backgroundColor: theme.colors.topbar, shadowColor: theme.colors.text, shadowOpacity: 0.06, shadowRadius: 10, shadowOffset: { width: 0, height: 3 }, elevation: 2 };
  }
  // 3. The others are transparent on the track, with a faint tint while pressed
  if (pressed) return { ...base, backgroundColor: theme.colors.pressed };
  return { ...base, backgroundColor: "transparent" };
}
