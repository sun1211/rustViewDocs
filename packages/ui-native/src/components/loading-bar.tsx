import { useEffect, useRef, type ReactElement } from "react";
import { Animated, Easing, View } from "react-native";
import { t } from "../i18n.js";
import { useScreenServices } from "../screens/screen-context.js";
import { useTheme } from "../theme/theme-context.js";

/** A 2 px accent bar under the top bar while a file opens (design "LoadingBar"); an indeterminate sweep. */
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
    <View style={{ height: 2, overflow: "hidden", backgroundColor: "transparent" }} accessibilityRole="progressbar" accessibilityLabel={t("ui.loading")} testID="loading-bar">
      <Animated.View style={{ ...stripe, height: 2, backgroundColor: theme.colors.accent, transform: [{ translateX: getShift(reduceMotion, translateX) }] }} />
    </View>
  );
}

/** No movement when motion is reduced. */
function getShift(reduce: boolean, translateX: Animated.AnimatedInterpolation<number>): Animated.AnimatedInterpolation<number> | number {
  if (reduce) return 0;
  return translateX;
}
