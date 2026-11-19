// Switch (design "Switch"): on or off, applies at once with no Save button.
import { useEffect, useRef, type ReactElement } from "react";
import { Animated, Pressable, View } from "react-native";
import { useTheme } from "../theme/theme-context.js";

/** Props of the switch. */
export interface SwitchProps {
  readonly on: boolean;
  /** The accessible name: the row label says what the switch controls. */
  readonly label: string;
  readonly onChange: (on: boolean) => void;
  /** True when the system asked for reduced motion: the knob jumps instead of sliding. */
  readonly instant?: boolean | undefined;
  readonly testID: string;
}

/** Track and knob sizes of the design (48 x 28 track, 22 knob, 3 inset); the knob travels 20. */
const TRACK_WIDTH = 48;
const TRACK_HEIGHT = 28;
const KNOB = 22;
const INSET = 3;
const TRAVEL = 20;
/** The knob's slide, from the design's `transition: transform 120ms`. */
const SLIDE_MS = 120;

/** A 48 x 28 switch: `border-strong` track when off, `accent` when on, with a `topbar` knob. */
export function Switch({ on, label, onChange, instant = false, testID }: SwitchProps): ReactElement {
  // The knob's position is an animated value that follows `on`
  // The track is 28 pt high, so the touch area is widened to 44 pt around it (hitSlop) without changing the layout
  const theme = useTheme();
  const x = useRef(new Animated.Value(getKnobX(on))).current;
  useEffect(() => {
    // 1. Reduced motion (and the first frame) place the knob at once
    const to = getKnobX(on);
    if (instant) {
      x.setValue(to);
      return;
    }
    // 2. Otherwise it slides for 120 ms; the animation ends by itself, so it never keeps the app from going idle
    Animated.timing(x, { toValue: to, duration: SLIDE_MS, useNativeDriver: true }).start();
  }, [on, instant, x]);
  return (
    <Pressable
      accessibilityRole="switch"
      accessibilityLabel={label}
      accessibilityState={{ checked: on }}
      hitSlop={8}
      onPress={() => { onChange(!on); }}
      testID={testID}
    >
      <View style={{ width: TRACK_WIDTH, height: TRACK_HEIGHT, borderRadius: theme.radius.pill, backgroundColor: getTrackColor(on, theme.colors) }}>
        <Animated.View
          style={{
            position: "absolute", top: INSET, left: INSET, width: KNOB, height: KNOB, borderRadius: theme.radius.pill, backgroundColor: theme.colors.topbar,
            // `shadow-card` as one React Native shadow
            shadowColor: theme.colors.text, shadowOpacity: 0.06, shadowRadius: 10, shadowOffset: { width: 0, height: 3 }, elevation: 2,
            transform: [{ translateX: x }],
          }}
        />
      </View>
    </Pressable>
  );
}

/** Where the knob sits: at the inset when off, 20 further when on. */
function getKnobX(on: boolean): number {
  if (on) return TRAVEL;
  return 0;
}

/** The track colour: accent when on, the strong border colour when off (the state is never shown by colour alone: the knob moves too). */
function getTrackColor(on: boolean, colors: ReturnType<typeof useTheme>["colors"]): string {
  if (on) return colors.accent;
  return colors["border-strong"];
}
