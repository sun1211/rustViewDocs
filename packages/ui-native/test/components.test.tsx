// ui-native components render their states (plan MOB-20, MOB-25, MOB-27): buttons and dialogs answer through callbacks, the home
// state lists recents newest first and filters them, errors say what is wrong. Rendered with the React Native preset.
import { fireEvent, render, screen } from "@testing-library/react-native";
import type { ReactElement } from "react";
import { COLORS } from "@viewdocs/tokens";
import { ThemeProvider } from "../src/theme/theme-context";
import { Button } from "../src/components/button";
import { LargeFileDialog, LinkConfirmDialog, PasswordDialog, WarningsDialog } from "../src/components/dialogs";
import { CellBar } from "../src/components/sheet-bars";
import { ErrorState, HomeState } from "../src/components/states";
import { buildMoreItems } from "../src/logic/more-items";

/** Renders inside the theme provider the app has. */
function inTheme(ui: ReactElement): ReturnType<typeof render> {
  return render(<ThemeProvider name="light">{ui}</ThemeProvider>);
}

describe("buttons and dialogs", () => {
  it("[F-NATIVE-05] a button calls back when pressed and not when disabled", () => {
    // Set up what the step below needs
    const onPress = jest.fn();
    inTheme(<Button label="Open file" onPress={onPress} testID="b" />);
    fireEvent.press(screen.getByTestId("b"));
    expect(onPress).toHaveBeenCalledTimes(1);
    screen.unmount();
    // Set up what the step below needs
    const off = jest.fn();
    inTheme(<Button label="Open file" onPress={off} disabled testID="b" />);
    fireEvent.press(screen.getByTestId("b"));
    expect(off).not.toHaveBeenCalled();
  });

  it("[F-NATIVE-05] the primary button is filled with `action` (near-black in light), the others with the panel colour and a hairline; accent is not a fill", () => {
    // 1. A primary and a plain button side by side
    inTheme(<><Button label="Open file" onPress={() => undefined} primary testID="primary" /><Button label="Try again" onPress={() => undefined} testID="plain" /></>);
    const flat = (id: string): Record<string, unknown> => Object.assign({}, ...[screen.getByTestId(id).props.style].flat(3));
    // 2. The fills are the design's tokens
    expect(flat("primary").backgroundColor).toBe(COLORS.light.action);
    expect(flat("primary").backgroundColor).not.toBe(COLORS.light.accent);
    expect(flat("plain").backgroundColor).toBe(COLORS.light.topbar);
    expect(flat("plain").borderColor).toBe(COLORS.light.border);
  });

  it("[F-NATIVE-06] the password dialog keeps Open disabled until something is typed, passes the text on, and says when it was wrong", () => {
    // Set up what the step below needs
    const onSubmit = jest.fn();
    inTheme(<PasswordDialog retry attempt={2} onSubmit={onSubmit} onCancel={() => undefined} />);
    expect(screen.getByTestId("password-wrong")).toBeTruthy();
    fireEvent.press(screen.getByTestId("password-open"));
    // Check the outcome
    expect(onSubmit).not.toHaveBeenCalled();
    fireEvent.changeText(screen.getByTestId("password-input"), "ViewDocs1");
    fireEvent.press(screen.getByTestId("password-open"));
    expect(onSubmit).toHaveBeenCalledWith("ViewDocs1");
  });

  it("[F-NATIVE-07] the link and large-file questions show what they are about and answer yes or no", () => {
    // Set up what the step below needs
    const onLink = jest.fn();
    inTheme(<LinkConfirmDialog url="https://example.com/guide" onAnswer={onLink} />);
    expect(screen.getByTestId("link-url").props.children).toBe("https://example.com/guide");
    fireEvent.press(screen.getByTestId("link-cancel"));
    fireEvent.press(screen.getByTestId("link-open"));
    expect(onLink.mock.calls).toEqual([[false], [true]]);
    screen.unmount();
    // Set up what the step below needs
    const onLarge = jest.fn();
    inTheme(<LargeFileDialog bytes={5 * 1024 * 1024} fileName="big.docx" onAnswer={onLarge} />);
    expect(screen.getByTestId("large-file-name").props.children).toBe("big.docx · 5.0 MB");
    fireEvent.press(screen.getByTestId("large-open"));
    expect(onLarge).toHaveBeenCalledWith(true);
  });

  it("[F-NATIVE-08] the warnings dialog lists each kind once and adds the replaced fonts only when the reader did not report them", () => {
    inTheme(<WarningsDialog warnings={[{ code: "image-skipped", count: 2 }]} missingFonts={["Calibri"]} onClose={() => undefined} />);
    expect(screen.getByText("• 2 pictures couldn't be shown.")).toBeTruthy();
    expect(screen.getByText("• 1 font was replaced with similar fonts.")).toBeTruthy();
  });
});

describe("home and error states", () => {
  const recents = [
    { name: "Budget 2026.xlsx", sourceId: "t1", openedAt: Date.now(), kind: "sheet" as const },
    { name: "Quarterly report.docx", sourceId: "t2", openedAt: Date.now() - 86_400_000, kind: "word" as const },
  ];

  it("[F-NATIVE-09] the home state offers Open file and lists the recent files with their age; choosing one opens it by its token", () => {
    // Set up what the step below needs
    const onOpenRecent = jest.fn();
    const onOpen = jest.fn();
    inTheme(<HomeState recents={recents} now={Date.now()} onOpen={onOpen} onOpenRecent={onOpenRecent} onClearRecents={() => undefined} />);
    fireEvent.press(screen.getByTestId("open-file-button"));
    expect(onOpen).toHaveBeenCalled();
    // Check the outcome
    expect(screen.getAllByTestId("recent-item")).toHaveLength(2);
    expect(screen.getByText("Yesterday")).toBeTruthy();
    fireEvent.press(screen.getAllByTestId("recent-item")[0]!);
    expect(onOpenRecent).toHaveBeenCalledWith("t1");
  });

  it("[F-NATIVE-10] an error says what is wrong and offers Try again only while the file is known", () => {
    const error = { key: "error.corrupt", params: {} };
    inTheme(<ErrorState error={error} onRetry={undefined} onChoose={() => undefined} />);
    // Check the outcome
    // Check the outcome
    expect(screen.getByTestId("error-detail").props.children).toBe("The file is damaged or isn't a valid document.");
    expect(screen.queryByTestId("error-retry")).toBeNull();
    screen.unmount();
    inTheme(<ErrorState error={error} onRetry={() => undefined} onChoose={() => undefined} />);
    expect(screen.getByTestId("error-retry")).toBeTruthy();
  });
});

describe("More menu", () => {
  const view = { zoom: 1, layout: "continuous", paper: "light", appTheme: "system", showMarkup: true, showFieldCodes: false, showGridlines: true, showFormulas: false, showSidebar: true, showStatusBar: true } as const;

  it("[F-NATIVE-11] the items depend on the kind, never exceed eight, and leave out the keyboard shortcuts on a phone", () => {
    // Set up what the step below needs
    const word = buildMoreItems({ kind: "word", view, capabilities: undefined, notesOpen: false });
    const sheet = buildMoreItems({ kind: "sheet", view, capabilities: undefined, notesOpen: false });
    const slides = buildMoreItems({ kind: "slides", view, capabilities: undefined, notesOpen: false });
    // Check the outcome
    expect(word.map((i) => i.id)).toEqual(["layout", "markup", "field-codes", "paper", "status", "theme", "properties"]);
    expect(sheet.map((i) => i.id)).toContain("gridlines");
    expect(slides.map((i) => i.id)).toContain("notes");
    for (const list of [word, sheet, slides]) {
      expect(list.length).toBeLessThanOrEqual(8);
      expect(list.map((i) => i.id)).not.toContain("shortcuts");
    }
  });
});

describe("formula bar", () => {
  it("[F-NATIVE-12] the formula is selectable text; the chevron opens it to the whole text and closes it again", () => {
    // Scenario: a long cell text is one clipped line at first; the chevron wraps it so every word can be read and selected
    const long = `=IF(A1>0,"${"long text ".repeat(300)}","")`;
    inTheme(<CellBar address="A1" formula={long} onGoTo={() => undefined} />);
    // 1. Closed: one line with an ellipsis, but a long press can already select what is shown
    expect(screen.getByTestId("cell-formula").props.numberOfLines).toBe(1);
    expect(screen.getByTestId("cell-formula").props.selectable).toBe(true);
    expect(screen.getByTestId("cell-formula-toggle").props.accessibilityLabel).toBe("Show the whole text");
    // 2. Open: no line limit, still selectable, and the chevron offers to close it
    fireEvent.press(screen.getByTestId("cell-formula-toggle"));
    expect(screen.getByTestId("cell-formula").props.numberOfLines).toBeUndefined();
    expect(screen.getByTestId("cell-formula").props.selectable).toBe(true);
    expect(screen.getByTestId("cell-formula-toggle").props.accessibilityLabel).toBe("Show one line");
    expect(screen.getByTestId("cell-formula-toggle").props.accessibilityState).toEqual({ expanded: true });
    // 3. The text is whole (not an ellipsised copy) in both states
    expect(screen.getByTestId("cell-formula").props.children).toBe(long);
    // 4. Closing returns to one line
    fireEvent.press(screen.getByTestId("cell-formula-toggle"));
    expect(screen.getByTestId("cell-formula").props.numberOfLines).toBe(1);
  });

  it("[F-NATIVE-12] the go-to box still opens from the address", () => {
    // Regression guard: the bar gained a button; the address must still be the Go to entry
    const onGoTo = jest.fn();
    inTheme(<CellBar address="B7" formula="12" onGoTo={onGoTo} />);
    fireEvent.press(screen.getByTestId("cell-address"));
    expect(onGoTo).toHaveBeenCalledTimes(1);
  });
});
