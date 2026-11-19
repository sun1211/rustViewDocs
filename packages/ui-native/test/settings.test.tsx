// The phone settings sheet (design "SettingsSheet", plan MOB-27): its controls, rows, values, the changes it saves, the question before
// clearing the recent list, and the About pages. Rendered with the React Native preset; the sheet is presentational, so callbacks stand in
// for the viewer.
import { fireEvent, render, screen } from "@testing-library/react-native";
import type { ReactElement } from "react";
import type { ViewSettings } from "@viewdocs/core/domain";
import { Segmented } from "../src/components/segmented";
import { Switch } from "../src/components/switch";
import { t } from "../src/i18n";
import { describeFont, layoutChoices, shownLayout } from "../src/logic/settings";
import { SettingsSheet, type SettingsSheetProps } from "../src/screens/settings-sheet";
import type { AboutInfo } from "../src/screens/host";
import { ThemeProvider } from "../src/theme/theme-context";

/** Renders inside the theme provider the app has. */
function inTheme(ui: ReactElement): ReturnType<typeof render> {
  return render(<ThemeProvider name="light">{ui}</ThemeProvider>);
}

/** Stored preferences as a fresh install after its first launch has them. */
const VIEW: ViewSettings = { zoom: 1, layout: "continuous", paper: "light", appTheme: "light", showMarkup: true, showFieldCodes: false, showGridlines: true, showFormulas: false, showSidebar: true, showStatusBar: true };

/** What the app gives the About group: a version and two families (one that stands in for a font, one symbol fallback). */
const ABOUT: AboutInfo = {
  version: "3.0",
  fonts: [
    { family: "Carlito", styles: 4, licence: "OFL-1.1", substitutes: ["Calibri"] },
    { family: "Noto Sans Math", styles: 1, licence: "OFL-1.1", substitutes: [] },
  ],
};

/** The checked state of a radio chip or switch, by its test id. */
function checked(id: string): boolean | undefined {
  return screen.getByTestId(id).props.accessibilityState.checked;
}

/** Renders the sheet with callbacks that record what it asks for; `over` changes any prop. */
function renderSheet(over: Partial<SettingsSheetProps> = {}): { readonly onChange: jest.Mock; readonly onClearRecents: jest.Mock; readonly onClose: jest.Mock } {
  const calls = { onChange: jest.fn(), onClearRecents: jest.fn(), onClose: jest.fn() };
  inTheme(<SettingsSheet view={VIEW} recentCount={3} tablet={false} reduceMotion about={ABOUT} {...calls} {...over} />);
  return calls;
}

describe("segmented control and switch", () => {
  it("[F-NATIVE-13] a segmented control marks the chosen chip as checked and reports a different choice, never the chosen one again", () => {
    // 1. Two chips, the first chosen
    const onChange = jest.fn();
    inTheme(<Segmented label="Theme" options={[{ value: "light", label: "Light" }, { value: "dark", label: "Dark" }]} value="light" onChange={onChange} testID="seg" />);
    // 2. The track is a radio group with the given name; the chosen chip is checked and the other is not
    expect(screen.getByTestId("seg").props.accessibilityRole).toBe("radiogroup");
    expect(screen.getByTestId("seg").props.accessibilityLabel).toBe("Theme");
    expect(checked("seg-light")).toBe(true);
    expect(checked("seg-dark")).toBe(false);
    // 3. Pressing the chosen chip changes nothing; pressing the other reports it
    fireEvent.press(screen.getByTestId("seg-light"));
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.press(screen.getByTestId("seg-dark"));
    expect(onChange).toHaveBeenCalledWith("dark");
  });

  it("[F-NATIVE-14] a switch says whether it is on and reports the opposite when pressed", () => {
    // 1. Off first: the state is exposed to screen readers, and a press asks for "on"
    const onChange = jest.fn();
    const { rerender } = inTheme(<Switch on={false} label="Show markup" onChange={onChange} instant testID="sw" />);
    expect(screen.getByTestId("sw").props.accessibilityRole).toBe("switch");
    expect(screen.getByTestId("sw").props.accessibilityLabel).toBe("Show markup");
    expect(checked("sw")).toBe(false);
    fireEvent.press(screen.getByTestId("sw"));
    expect(onChange).toHaveBeenLastCalledWith(true);
    // 2. On: checked, and a press asks for "off"
    rerender(<ThemeProvider name="light"><Switch on label="Show markup" onChange={onChange} instant testID="sw" /></ThemeProvider>);
    expect(checked("sw")).toBe(true);
    fireEvent.press(screen.getByTestId("sw"));
    expect(onChange).toHaveBeenLastCalledWith(false);
  });
});

describe("settings sheet", () => {
  it("[F-NATIVE-15] the sheet has the design's groups and rows, each showing the stored value", () => {
    // 1. A dark theme, sepia paper, a single-page layout and the status bar off
    renderSheet({ view: { ...VIEW, appTheme: "dark", paper: "sepia", layout: "single", showStatusBar: false } });
    // 2. The four groups and the nine rows of the design exist
    for (const heading of ["Appearance", "Viewing", "Files", "About"]) expect(screen.getByText(heading)).toBeTruthy();
    for (const row of ["theme", "paper", "layout", "markup", "gridlines", "status", "clear-recents", "fonts", "version"]) expect(screen.getByTestId(`setting-${row}`)).toBeTruthy();
    // 3. Each control shows what is stored
    expect(checked("choice-theme-dark")).toBe(true);
    expect(checked("choice-theme-light")).toBe(false);
    expect(checked("choice-paper-sepia")).toBe(true);
    expect(checked("choice-layout-single")).toBe(true);
    expect(checked("switch-markup")).toBe(true);
    expect(checked("switch-gridlines")).toBe(true);
    expect(checked("switch-status")).toBe(false);
    // 4. The theme is light or dark only (there is no Auto), and the paper keeps the More menu's names
    expect(screen.queryByText("Auto")).toBeNull();
    expect(screen.getByText("White")).toBeTruthy();
  });

  it("[F-NATIVE-15] a choice or a switch is saved at once as the one stored setting it stands for", () => {
    // Each press reports a patch with exactly one setting; nothing waits for a Save button
    const { onChange } = renderSheet();
    // 1. The two segmented rows that start from light, and the paper and layout rows
    fireEvent.press(screen.getByTestId("choice-theme-dark"));
    expect(onChange).toHaveBeenLastCalledWith({ appTheme: "dark" });
    fireEvent.press(screen.getByTestId("choice-paper-dark"));
    expect(onChange).toHaveBeenLastCalledWith({ paper: "dark" });
    fireEvent.press(screen.getByTestId("choice-layout-single"));
    expect(onChange).toHaveBeenLastCalledWith({ layout: "single" });
    // 2. The three switches start on (the status bar too), so each press asks for "off"
    fireEvent.press(screen.getByTestId("switch-markup"));
    expect(onChange).toHaveBeenLastCalledWith({ showMarkup: false });
    fireEvent.press(screen.getByTestId("switch-gridlines"));
    expect(onChange).toHaveBeenLastCalledWith({ showGridlines: false });
    fireEvent.press(screen.getByTestId("switch-status"));
    expect(onChange).toHaveBeenLastCalledWith({ showStatusBar: false });
    // 3. One call per press: no change was batched or repeated
    expect(onChange).toHaveBeenCalledTimes(6);
  });

  it("[F-NATIVE-15] before any theme is saved the chip shows the theme on screen, and Done closes the sheet", () => {
    // The first launch saves a theme at once, so this is only the moment before it; the provider here is light
    const { onClose, onChange } = renderSheet({ view: { ...VIEW, appTheme: undefined as never } });
    expect(checked("choice-theme-light")).toBe(true);
    // Choosing Dark from there saves it like any other choice
    fireEvent.press(screen.getByTestId("choice-theme-dark"));
    expect(onChange).toHaveBeenLastCalledWith({ appTheme: "dark" });
    fireEvent.press(screen.getByTestId("settings-done"));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("[F-NATIVE-15] a two-page layout is offered on a tablet only, and a spread saved there shows as a column on a phone", () => {
    // 1. A phone offers a column and one page
    renderSheet({ view: { ...VIEW, layout: "facing" } });
    expect(screen.queryByTestId("choice-layout-facing")).toBeNull();
    expect(checked("choice-layout-continuous")).toBe(true);
    screen.unmount();
    // 2. A tablet offers the spread too, and shows it chosen
    renderSheet({ view: { ...VIEW, layout: "facing" }, tablet: true });
    expect(checked("choice-layout-facing")).toBe(true);
  });

  it("[F-NATIVE-15] clearing the recent files asks first: Cancel keeps the list, Clear removes the names; with none listed the row is off", () => {
    // 1. The row shows how many files are listed, and pressing it asks instead of clearing
    const { onClearRecents } = renderSheet({ recentCount: 3 });
    expect(screen.getByText("3 files")).toBeTruthy();
    fireEvent.press(screen.getByTestId("setting-clear-recents"));
    expect(screen.getByTestId("clear-recents-modal")).toBeTruthy();
    expect(onClearRecents).not.toHaveBeenCalled();
    // 2. Cancel closes the question and clears nothing
    fireEvent.press(screen.getByTestId("clear-recents-cancel"));
    expect(screen.queryByTestId("clear-recents-modal")).toBeNull();
    expect(onClearRecents).not.toHaveBeenCalled();
    // 3. Asking again and confirming clears once
    fireEvent.press(screen.getByTestId("setting-clear-recents"));
    fireEvent.press(screen.getByTestId("clear-recents-confirm"));
    expect(onClearRecents).toHaveBeenCalledTimes(1);
    expect(screen.queryByTestId("clear-recents-modal")).toBeNull();
    screen.unmount();
    // 4. With nothing listed the row is disabled and one file reads in the singular
    renderSheet({ recentCount: 0 });
    expect(screen.getByTestId("setting-clear-recents").props.accessibilityState.disabled).toBe(true);
    expect(screen.getByText("0 files")).toBeTruthy();
    screen.unmount();
    renderSheet({ recentCount: 1 });
    expect(screen.getByText("1 file")).toBeTruthy();
  });

  it("[F-NATIVE-15] About shows the version and opens the bundled fonts, each with what it is for and its licence; Back returns", () => {
    // 1. The version row names the version from the host
    renderSheet();
    expect(screen.getByText("Version 3.0")).toBeTruthy();
    // 2. The fonts row opens its page: the title changes, the settings are gone, each family has its lines
    fireEvent.press(screen.getByTestId("setting-fonts"));
    expect(screen.getByTestId("fonts-page")).toBeTruthy();
    expect(screen.getByText("Bundled fonts")).toBeTruthy();
    expect(screen.queryByTestId("setting-theme")).toBeNull();
    expect(screen.getByTestId("font-carlito")).toBeTruthy();
    expect(screen.getByText(/Stands in for Calibri/)).toBeTruthy();
    expect(screen.getByText("4 styles")).toBeTruthy();
    expect(screen.getByTestId("font-noto-sans-math")).toBeTruthy();
    expect(screen.getByText(/Draws the symbols and maths signs/)).toBeTruthy();
    expect(screen.getByText("1 style")).toBeTruthy();
    // 3. Back returns to the settings
    fireEvent.press(screen.getByTestId("settings-back"));
    expect(screen.queryByTestId("fonts-page")).toBeNull();
    expect(screen.getByTestId("setting-theme")).toBeTruthy();
  });

  it("[F-NATIVE-15] a host without About data has no About group", () => {
    // A test build of the UI gives the bridge no About data; the other groups are unaffected
    renderSheet({ about: undefined });
    expect(screen.queryByText("About")).toBeNull();
    expect(screen.queryByTestId("setting-fonts")).toBeNull();
    expect(screen.getByTestId("setting-clear-recents")).toBeTruthy();
  });
});

describe("settings logic", () => {
  it("[F-NATIVE-16] the layout choices and the words of the fonts page come from the device and the catalog", () => {
    // 1. A spread needs a tablet; a saved spread is shown as the column a phone draws
    expect(layoutChoices(false)).toEqual(["continuous", "single"]);
    expect(layoutChoices(true)).toEqual(["continuous", "single", "facing"]);
    expect(shownLayout("facing", false)).toBe("continuous");
    expect(shownLayout("facing", true)).toBe("facing");
    expect(shownLayout("single", false)).toBe("single");
    // 2. A family that stands in for others names them; a symbol fallback says what it is for
    expect(describeFont({ family: "Caladea", styles: 4, licence: "OFL-1.1", substitutes: ["Cambria", "Georgia"] })).toEqual({ role: "Stands in for Cambria, Georgia", styles: "4 styles", licence: "Licence OFL-1.1" });
    expect(describeFont({ family: "Noto Sans Math", styles: 1, licence: "OFL-1.1", substitutes: [] }).role).toBe(t("mobile.fonts.role-symbols"));
  });
});
