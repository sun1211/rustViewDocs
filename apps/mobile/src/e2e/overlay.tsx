// Test-only command box (E2E build only). A small dot sits in the bottom-left corner; tapping it opens a one-line input and a Run
// button. The result label is always mounted (and ignores touches) so a test can read an answer without opening anything.
// Detox ids: `e2e-toggle`, `e2e-input`, `e2e-run`, `e2e-result`.
import { useCallback, useEffect, useState, type ReactElement } from "react";
import { Keyboard, Platform, Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { CachesDirectoryPath, writeFile } from "@dr.pogodin/react-native-fs";

/** Props of the overlay. */
export interface E2EOverlayProps {
  /** Runs the text typed into the box; resolves to the text for the result label. */
  readonly onRun: (raw: string) => Promise<string>;
}

/**
 * What the result label says before any command has answered. It must not be empty: on Android (new architecture) an empty text has
 * no native view, so Detox finds no `e2e-result` right after Run and its first read throws instead of polling. iOS keeps the view.
 * The driver only looks for a command id followed by `|`, so this text is never mistaken for an answer.
 */
const IDLE_RESULT = "·";

/**
 * Android only: where each answer is also written (the app's cache folder; the Detox driver reads it with `adb run-as`, see
 * e2e/support/driver.ts). A dialog is its own window on Android and Detox searches only the top window, so while a dialog is up
 * (a document that opens with warnings) the result label cannot be read; this file can.
 */
const ANSWER_FILE = `${CachesDirectoryPath}/e2e-result.txt`;

/** Writes an answer to the fallback file on Android; a failed write only loses the fallback, the label still carries the answer. */
async function writeAnswerFile(answer: string): Promise<void> {
  // iOS reads the label through any window, so it needs no file
  if (Platform.OS !== "android") return;
  try {
    await writeFile(ANSWER_FILE, answer, "utf8");
  } catch {
    // The label is the primary channel: a test that never meets a dialog does not need the file
  }
}

/** The command box. */
export function E2EOverlay({ onRun }: E2EOverlayProps): ReactElement {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const [result, setResult] = useState(IDLE_RESULT);
  // A screen's own text box leaves the keyboard up and it would cover the corner dot (a tap there lands on the keyboard): ride above it
  // instead of dismissing it, which would change the app state the test is observing
  const [keyboardHeight, setKeyboardHeight] = useState(0);
  useEffect(() => {
    const show = Keyboard.addListener(Platform.OS === "ios" ? "keyboardWillShow" : "keyboardDidShow", (e) => { setKeyboardHeight(e.endCoordinates.height); });
    const hide = Keyboard.addListener(Platform.OS === "ios" ? "keyboardWillHide" : "keyboardDidHide", () => { setKeyboardHeight(0); });
    return () => { show.remove(); hide.remove(); };
  }, []);

  const run = useCallback(async () => {
    // 1. Close the box before running, so the app is as the test left it while the command works
    const raw = text;
    Keyboard.dismiss();
    setOpen(false);
    setText("");
    // 2. The answer goes to the always-mounted label, and (Android) to the file, written first so it is there when the label shows it
    const answer = await onRun(raw);
    await writeAnswerFile(answer);
    setResult(answer);
  }, [text, onRun]);

  return (
    <View style={styles.root} pointerEvents="box-none">
      {renderPanel(open, text, setText, run)}
      <Text testID="e2e-result" style={[styles.result, { bottom: 2 + keyboardHeight }]} pointerEvents="none" accessible={false}>{result}</Text>
      <Pressable
        testID="e2e-toggle"
        accessibilityLabel="E2E controls"
        style={[styles.toggle, { bottom: keyboardHeight }]}
        onPress={() => {
          // Tapping the dot also dismisses whatever keyboard a screen's own field left up, so a test can clear the way to the controls
          Keyboard.dismiss();
          setOpen((o) => !o);
        }}
      />
    </View>
  );
}

/** The input and Run button, while open. */
function renderPanel(open: boolean, text: string, setText: (t: string) => void, run: () => Promise<void>): ReactElement | undefined {
  // Closed: nothing is mounted, so the screen's own controls stay reachable
  // Open: a dark strip at the top with the field and Run
  if (!open) return undefined;
  return (
    <View style={styles.panel}>
      <TextInput testID="e2e-input" autoFocus style={styles.input} value={text} onChangeText={setText} autoCapitalize="none" autoCorrect={false} placeholder="E2E command (JSON)" />
      <Pressable testID="e2e-run" style={styles.run} onPress={() => { void run(); }}>
        <Text style={styles.runText}>Run</Text>
      </Pressable>
    </View>
  );
}

const styles = StyleSheet.create({
  root: { ...(StyleSheet.absoluteFill as object) },
  panel: { position: "absolute", top: 60, left: 8, right: 8, flexDirection: "row", gap: 8, padding: 8, backgroundColor: "#111", borderRadius: 8 },
  input: { flex: 1, backgroundColor: "#fff", paddingHorizontal: 8, height: 40, color: "#000" },
  run: { justifyContent: "center", paddingHorizontal: 16, backgroundColor: "#7c3aed", borderRadius: 6 },
  runText: { color: "#fff", fontWeight: "600" },
  // A dot, not a button-sized target: it must never sit over a screen's own controls
  toggle: { position: "absolute", left: 0, bottom: 0, width: 24, height: 24, backgroundColor: "#7c3aed", opacity: 0.35 },
  result: { position: "absolute", left: 26, bottom: 2, fontSize: 9, color: "#7c3aed", opacity: 0.6 },
});
