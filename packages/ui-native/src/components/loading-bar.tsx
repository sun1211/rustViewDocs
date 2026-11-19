import { useEffect, useRef, type ReactElement } from "react";
import { Animated, Easing, View } from "react-native";
import { Defs, LinearGradient, Rect, Stop, Svg } from "react-native-svg";
import { t } from "../i18n.js";
import { useScreenServices } from "../screens/screen-context.js";
import { useTheme } from "../theme/theme-context.js";

/** Height of the bar in layout px (design token `progress-h`). */
const BAR_HEIGHT = 4;

/** A 4 px bar in the brand gradient (rose, violet, sky) under the top bar while a file opens (design "LoadingBar"); an indeterminate sweep. */
export function LoadingBar(): ReactElement {
  // The native driver runs the sweep on the UI thread so it keeps moving while the JS thread opens the file
  const theme = useTheme();
  const { reduceMotion } = useScreenServices();
  const sweep = useRef(new Animated.Value(0)).current;
  // The sweep loops until the bar unmounts; the native driver keeps it smooth while the JS thread is busy opening the file
  useEffect(() => {
    // Reduced motion: no sweep at all, the bar is a still line (an endless animation is also what keeps Detox from seeing the app idle)
    if (reduceMotion) return undefined;
    const loop = Animated.loop(Animated.timing(sweep, { toValue: 1, duration: 1100, easing: Easing.inOut(Easing.quad), useNativeDriver: true }));
    loop.start();
    return () => { loop.stop(); };
  }, [sweep, reduceMotion]);
  const translateX = sweep.interpolate({ inputRange: [0, 1], outputRange: [-120, 420] });
  // A still bar fills the width at a lower opacity; the sweep is a 120 px stripe that crosses it
  const stripe = reduceMotion ? { width: "100%" as const, opacity: 0.5 } : { width: 120, opacity: 1 };
  return (
    <View style={{ height: BAR_HEIGHT, overflow: "hidden", backgroundColor: "transparent" }} accessibilityRole="progressbar" accessibilityLabel={t("ui.loading")} testID="loading-bar">
      <Animated.View style={{ ...stripe, height: BAR_HEIGHT, transform: [{ translateX: getShift(reduceMotion, translateX) }] }}>
        <GradientStripe colors={theme.gradient.colors} locations={theme.gradient.locations} />
      </Animated.View>
    </View>
  );
}

/** No movement when motion is reduced. */
function getShift(reduce: boolean, translateX: Animated.AnimatedInterpolation<number>): Animated.AnimatedInterpolation<number> | number {
  if (reduce) return 0;
  return translateX;
}

/** The gradient itself: left to right through the theme's brand stops, with round ends (the design's pill-shaped `i`). */
function GradientStripe({ colors, locations }: { readonly colors: readonly string[]; readonly locations: readonly number[] }): ReactElement {
  // The viewBox is stretched over whatever width the stripe has (`none`), so the same drawing fills the 120 px sweep and the full still bar
  // One gradient definition and one rounded rectangle filled with it: the stops are the theme's rose, violet and sky
  return (
    <Svg width="100%" height={BAR_HEIGHT} viewBox={`0 0 100 ${BAR_HEIGHT}`} preserveAspectRatio="none" accessible={false}>
      <Defs>
        <LinearGradient id="vd-brand" x1="0" y1="0" x2="1" y2="0">
          {renderStops(colors, locations)}
        </LinearGradient>
      </Defs>
      <Rect x={0} y={0} width={100} height={BAR_HEIGHT} rx={BAR_HEIGHT / 2} fill="url(#vd-brand)" />
    </Svg>
  );
}

/** One `Stop` per brand colour, at its position from 0 to 1. */
function renderStops(colors: readonly string[], locations: readonly number[]): ReactElement[] {
  // The positions come from the same token list as the colours, so the two arrays have the same length
  return colors.map((color, i) => <Stop key={color} offset={getStopOffset(locations, i)} stopColor={color} />);
}

/** The position of stop `i`; a missing one counts as the start. */
function getStopOffset(locations: readonly number[], i: number): number {
  return locations[i] ?? 0;
}
