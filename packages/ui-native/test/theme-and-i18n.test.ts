// The design tokens as theme objects, and the shared message catalog (plan MOB-19): every token reaches the theme, the formatter is the
// one core ships, and every message key a screen asks for exists.
import { COLORS, RADIUS, SIZE, SPACE, TYPE, TYPE_TRACKING } from "@viewdocs/tokens";
import { createTheme, resolveTheme } from "../src/theme/theme";
import { messageKeys, t } from "../src/i18n";

describe("theme", () => {
  it("[F-NATIVE-01] a theme carries every colour of its token set and the shared spacing, radii, sizes and type scale", () => {
    // 1. Colours are copied whole, so a token added to the design system reaches the theme
    const light = createTheme("light");
    const dark = createTheme("dark");
    expect(Object.keys(light.colors).sort()).toEqual(Object.keys(COLORS.light).sort());
    expect(dark.colors.topbar).toBe(COLORS.dark.topbar);
    expect(light.colors.page).toBe(dark.colors.page);
    // 2. The numbers come from the tokens, not from the components
    expect(light.space[4]).toBe(SPACE["space-4"]);
    expect(light.radius.lg).toBe(RADIUS["radius-lg"]);
    expect(light.size.topbar).toBe(SIZE["topbar-h"]);
    expect(Object.keys(light.text)).toEqual(Object.keys(TYPE));
    // 3. Touch targets are 44
    expect(light.size.touch).toBe(44);
  });

  it("[F-NATIVE-01] revision 2 of the design system reaches the theme: the new radii, the brand gradient and the tight display tracking", () => {
    // 1. The radius scale grows with the object; xs and xl are the two new steps
    const light = createTheme("light");
    expect(light.radius.xs).toBe(RADIUS["radius-xs"]);
    expect(light.radius.xl).toBe(RADIUS["radius-xl"]);
    expect(light.radius.sm).toBe(8);
    // 2. The gradient is rose, violet, sky in the theme's own hues, at 0, 45 and 100 percent
    expect(light.gradient.colors).toEqual([COLORS.light["hue-rose"], COLORS.light["hue-violet"], COLORS.light["hue-sky"]]);
    expect(light.gradient.locations).toEqual([0, 0.45, 1]);
    expect(createTheme("dark").gradient.colors[0]).toBe(COLORS.dark["hue-rose"]);
    // 3. The display style is 24/32 light and tracked at -0.01em (in pixels); the others are not tracked
    expect(light.text["ui-display"]).toEqual({ size: 24, line: 32, weight: "400", tracking: (TYPE_TRACKING["ui-display"] ?? 0) * 24 });
    expect(light.text["ui-body"].tracking).toBe(0);
  });

  it("[F-NATIVE-02] with no saved choice the system decides, and a saved light or dark choice wins over it", () => {
    // Nothing saved yet (first launch): the system decides
    expect(resolveTheme(undefined, true)).toBe("dark");
    expect(resolveTheme(undefined, false)).toBe("light");
    // A saved choice wins over the system, both ways
    expect(resolveTheme("light", true)).toBe("light");
    expect(resolveTheme("dark", false)).toBe("dark");
  });
});

describe("messages", () => {
  it("[F-NATIVE-03] fills placeholders and plural branches from the shared catalog; an unknown key shows itself", () => {
    // Check the outcome
    expect(t("viewer.page-of", { page: 3, count: 24 })).toBe("Page 3 of 24");
    expect(t("warning.fonts-substituted", { count: 1 })).toBe("1 font was replaced with similar fonts.");
    expect(t("warning.fonts-substituted", { count: 3 })).toBe("3 fonts were replaced with similar fonts.");
    expect(t("no.such.key")).toBe("no.such.key");
  });

  it("[F-NATIVE-04] the mobile strings are in the catalog and none is empty, apart from the silent 'cancelled' error", () => {
    // The catalogs are merged, so a key from the new mobile file must be among them
    const keys = messageKeys();
    // Every message formats to something (an empty string would show as a blank label)
    expect(keys).toContain("mobile.home.title");
    for (const key of keys) if (key !== "error.cancelled") expect(t(key).length).toBeGreaterThan(0);
  });
});
