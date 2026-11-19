// What the app shows while it has no engine to ask: the first start, a restart in progress, or the stopped state after the supervisor gave
// up (design "ErrorState"). It needs no viewer, so it works exactly when the viewer does not exist.
import type { ReactElement } from "react";
import { useColorScheme } from "react-native";
import { SafeAreaView } from "react-native-safe-area-context";
import { AppText } from "../components/app-text.js";
import { EngineStoppedState } from "../components/states.js";
import { t } from "../i18n.js";
import { ThemeProvider, useTheme } from "../theme/theme-context.js";
import { resolveTheme } from "../theme/theme.js";

/** Props of the screen. */
export interface EngineStatusScreenProps {
  /** `starting` while the engine boots; `stopped` once it was given up on. */
  readonly status: "starting" | "stopped";
  /** Starts the engine again (the stopped card's Restart button). */
  readonly onRestart: () => void;
}

/** The screen for an app without a running engine. No theme is saved yet here (the saved one lives in the engine's settings), so it follows the system. */
export function EngineStatusScreen({ status, onRestart }: EngineStatusScreenProps): ReactElement {
  const system = useColorScheme();
  // The provider is local: the app's own provider is below the viewer, which does not exist yet
  return (
    <ThemeProvider name={resolveTheme(undefined, system === "dark")}>
      <StatusBody status={status} onRestart={onRestart} />
    </ThemeProvider>
  );
}

/** The body: a quiet line while starting, the stopped card with Restart otherwise. */
function StatusBody({ status, onRestart }: EngineStatusScreenProps): ReactElement {
  const theme = useTheme();
  // Only the top and side safe areas apply; the card centres itself
  return (
    <SafeAreaView style={{ flex: 1, alignItems: "stretch", backgroundColor: theme.colors.canvas }} testID={`engine-${status}`}>
      {renderContent(status, onRestart)}
    </SafeAreaView>
  );
}

/** The content for a status. */
function renderContent(status: EngineStatusScreenProps["status"], onRestart: () => void): ReactElement {
  if (status === "stopped") return <EngineStoppedState onRestart={onRestart} />;
  return <AppText muted style={{ margin: 24, textAlign: "center" }} testID="booting">{t("mobile.engine.starting")}</AppText>;
}
