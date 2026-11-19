// The settings sheet of the phone home screen (design "SettingsSheet" / "MobileSettingsScreen"): a tall bottom sheet with the stored
// preferences, a way to clear the recent list, and About with the bundled fonts and the version.
import { useState, type ReactElement } from "react";
import { ScrollView, View } from "react-native";
import type { PageLayoutMode, PaperTheme, ViewSettings } from "@viewdocs/core/domain";
import { AppText } from "../components/app-text.js";
import { BottomSheet } from "../components/bottom-sheet.js";
import { Button } from "../components/button.js";
import { ClearRecentsDialog } from "../components/dialogs.js";
import type { IconName } from "../icons/icon.js";
import { IconButton } from "../components/icon-button.js";
import { Segmented } from "../components/segmented.js";
import { SettingGroup, SettingLabel, SettingRow } from "../components/setting-row.js";
import { Switch } from "../components/switch.js";
import { t } from "../i18n.js";
import { PAPER_CHOICES, THEME_CHOICES, describeFont, layoutChoices, shownLayout } from "../logic/settings.js";
import { useTheme } from "../theme/theme-context.js";
import type { AboutInfo, FontCredit } from "./host.js";

/** Props of the settings sheet. */
export interface SettingsSheetProps {
  readonly view: ViewSettings;
  /** How many recent files are listed (the Clear row shows it and is off at zero). */
  readonly recentCount: number;
  /** Tablet width: a two-page spread is offered. */
  readonly tablet: boolean;
  /** True when the system asked for reduced motion: switches jump instead of sliding. */
  readonly reduceMotion: boolean;
  /** The version and fonts; without it the About group is left out. */
  readonly about: AboutInfo | undefined;
  /** Saves a change at once (every row is an existing stored setting; there is no Save button). */
  readonly onChange: (patch: Partial<ViewSettings>) => void;
  /** Removes the names from the recent list (after the question was answered yes). */
  readonly onClearRecents: () => void;
  readonly onClose: () => void;
}

/** The two pages of the sheet: the settings, and the list of bundled fonts the About group opens. */
type Page = "settings" | "fonts";

/** The sheet: a fixed head (title and Done) over a body that scrolls; changes apply as they are made. */
export function SettingsSheet(props: SettingsSheetProps): ReactElement {
  // 1. Which page shows, and whether the "clear recent files?" question is up
  // 2. The question is drawn inside the sheet's own modal, because two sibling modals cannot be shown at once on iOS
  // 3. Each page has its own scroll view (keyed by the page), so a page opens at its top however far the other was scrolled
  const [page, setPage] = useState<Page>("settings");
  const [confirming, setConfirming] = useState(false);
  return (
    <BottomSheet tall onClose={props.onClose} testID="settings-sheet">
      <SheetHead page={page} onBack={() => { setPage("settings"); }} onClose={props.onClose} />
      <ScrollView key={page} style={{ flexShrink: 1 }} contentContainerStyle={{ paddingHorizontal: 12, paddingBottom: 4 }} testID="settings-body">
        {renderPage(page, props, () => { setConfirming(true); }, () => { setPage("fonts"); })}
      </ScrollView>
      {renderClearQuestion(confirming, props.onClearRecents, () => { setConfirming(false); })}
    </BottomSheet>
  );
}

/** The head: a back arrow on the fonts page, the title, and Done at the right; it stays put while the body scrolls. */
function SheetHead({ page, onBack, onClose }: { readonly page: Page; readonly onBack: () => void; readonly onClose: () => void }): ReactElement {
  // Padding is the design's 4 / 16 / 12; the title takes the free width so Done sits at the right edge
  const theme = useTheme();
  // The title is one line and is cut with an ellipsis if a translation is long, so Done never moves off screen
  // Done closes the sheet from either page; the back arrow only returns from the fonts page to the settings
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: theme.space[3], paddingTop: 4, paddingHorizontal: theme.space[4], paddingBottom: 12 }}>
      {renderBack(page === "fonts", onBack)}
      <View style={{ flex: 1 }}>
        <AppText variant="ui-title" numberOfLines={1} testID="settings-title">{getTitle(page)}</AppText>
      </View>
      <Button label={t("mobile.settings.done")} onPress={onClose} testID="settings-done" />
    </View>
  );
}

/** The title of a page. */
function getTitle(page: Page): string {
  if (page === "fonts") return t("mobile.fonts.title");
  return t("mobile.settings.title");
}

/** The back arrow, only on the fonts page. */
function renderBack(show: boolean, onBack: () => void): ReactElement | undefined {
  if (!show) return undefined;
  return <IconButton icon="left" label={t("mobile.fonts.back")} onPress={onBack} testID="settings-back" />;
}

/** The body of the current page. */
function renderPage(page: Page, props: SettingsSheetProps, askClear: () => void, openFonts: () => void): ReactElement {
  // The fonts page needs the credits; a host that gave none never offers the way in, so the empty list is only a guard
  const fonts = props.about?.fonts ?? [];
  if (page === "fonts") return <FontsPage fonts={fonts} />;
  return <SettingsPage props={props} askClear={askClear} openFonts={openFonts} />;
}

/** The settings: Appearance, Viewing, Files and About, in the design's order. */
function SettingsPage({ props, askClear, openFonts }: { readonly props: SettingsSheetProps; readonly askClear: () => void; readonly openFonts: () => void }): ReactElement {
  // Every row reads the stored value from `view` and writes it back through `onChange`, so the sheet holds no copy of its own
  const { view, onChange } = props;
  const theme = useTheme();
  // Before the first launch has saved a theme there is none stored; the chip shows the one on screen
  const themeValue = view.appTheme ?? theme.name;
  // 1. Appearance: the app theme (light or dark; no Auto) and the Word page paper, each a segmented choice
  // 2. Viewing: the page layout (a spread only on a tablet) and the three on/off switches, all stored settings
  // 3. Files: the recent list, which is cleared only after a question; then About when the host has data for it
  return (
    <>
      <SettingLabel>{t("mobile.settings.appearance")}</SettingLabel>
      <SettingGroup>
        <SettingRow icon="theme" label={t("mobile.settings.theme")} note={t("mobile.settings.theme-note")} testID="setting-theme">
          <Segmented label={t("mobile.settings.theme")} options={THEME_CHOICES.map((value) => ({ value, label: t(`ui.more.theme-${value}`) }))} value={themeValue} onChange={(value) => { onChange({ appTheme: value }); }} testID="choice-theme" />
        </SettingRow>
        <SettingRow icon="file" label={t("mobile.settings.paper")} testID="setting-paper">
          <Segmented<PaperTheme> label={t("mobile.settings.paper")} options={PAPER_CHOICES.map((value) => ({ value, label: t(`ui.more.paper-${value}`) }))} value={view.paper} onChange={(value) => { onChange({ paper: value }); }} testID="choice-paper" />
        </SettingRow>
      </SettingGroup>
      <SettingLabel>{t("mobile.settings.viewing")}</SettingLabel>
      <SettingGroup>
        <SettingRow icon="layout" label={t("ui.more.layout")} note={t("mobile.settings.layout-note")} testID="setting-layout">
          <Segmented<PageLayoutMode> label={t("ui.more.layout")} options={layoutChoices(props.tablet).map((value) => ({ value, label: t(`ui.more.layout-${value}`) }))} value={shownLayout(view.layout, props.tablet)} onChange={(value) => { onChange({ layout: value }); }} testID="choice-layout" />
        </SettingRow>
        <SwitchRow id="markup" icon="eye" label={t("ui.more.markup")} note={t("mobile.settings.markup-note")} on={view.showMarkup} instant={props.reduceMotion} onChange={(on) => { onChange({ showMarkup: on }); }} />
        <SwitchRow id="gridlines" icon="grid" label={t("mobile.settings.gridlines")} note={t("mobile.settings.gridlines-note")} on={view.showGridlines} instant={props.reduceMotion} onChange={(on) => { onChange({ showGridlines: on }); }} />
        <SwitchRow id="status" icon="status" label={t("ui.more.status")} on={view.showStatusBar} instant={props.reduceMotion} onChange={(on) => { onChange({ showStatusBar: on }); }} />
      </SettingGroup>
      <SettingLabel>{t("mobile.settings.files")}</SettingLabel>
      <SettingGroup>
        <SettingRow icon="trash" label={t("mobile.settings.clear-recents")} note={t("mobile.settings.clear-recents-note")} hint={t("mobile.settings.recents-count", { count: props.recentCount })} disabled={props.recentCount === 0} onPress={askClear} testID="setting-clear-recents" />
      </SettingGroup>
      {renderAbout(props.about, openFonts)}
    </>
  );
}

/** Props of a row with a switch. */
interface SwitchRowProps {
  readonly id: string;
  readonly icon: IconName;
  readonly label: string;
  readonly note?: string | undefined;
  readonly on: boolean;
  readonly instant: boolean;
  readonly onChange: (on: boolean) => void;
}

/** A row whose control is a switch at the right edge; the switch carries the row's label as its accessible name. */
function SwitchRow({ id, icon, label, note, on, instant, onChange }: SwitchRowProps): ReactElement {
  // The test ids are `setting-<id>` for the row and `switch-<id>` for the switch
  return <SettingRow icon={icon} label={label} note={note} testID={`setting-${id}`} trailing={<Switch on={on} label={label} instant={instant} onChange={onChange} testID={`switch-${id}`} />} />;
}

/** The About group: the bundled fonts (opens a page) and the version. Left out when the host gave no About data. */
function renderAbout(about: AboutInfo | undefined, openFonts: () => void): ReactElement | undefined {
  // 1. A host that gave no About data (a test build of the UI) simply has no About group
  if (about === undefined) return undefined;
  // 2. The fonts row is the only row with a chevron: it opens the page; the version row is plain text
  return (
    <>
      <SettingLabel>{t("mobile.settings.about")}</SettingLabel>
      <SettingGroup>
        <SettingRow icon="info" label={t("mobile.settings.fonts")} chevron onPress={openFonts} testID="setting-fonts" />
        <SettingRow icon="file" label={t("mobile.settings.version", { version: about.version })} testID="setting-version" />
      </SettingGroup>
    </>
  );
}

/** The bundled fonts: a line of explanation, then one row per family with what it is for, its licence and its styles. */
function FontsPage({ fonts }: { readonly fonts: readonly FontCredit[] }): ReactElement {
  // The families come in the order of the font pack's manifest; each row is read-only
  const theme = useTheme();
  // The intro sits above the group in muted text; the rows are the same rows as the settings, so the page looks like part of the sheet
  return (
    <View testID="fonts-page">
      <View style={{ paddingHorizontal: theme.space[1], paddingVertical: theme.space[2] }}>
        <AppText muted>{t("mobile.fonts.intro")}</AppText>
      </View>
      <SettingGroup>
        {fonts.map((font) => <FontRow key={font.family} credit={font} />)}
      </SettingGroup>
    </View>
  );
}

/** One family: its name, what it is for and its licence on two lines, and the number of styles at the right. */
function FontRow({ credit }: { readonly credit: FontCredit }): ReactElement {
  // The words come from the catalog through `describeFont`, so the row holds no text of its own
  const lines = describeFont(credit);
  return <SettingRow label={credit.family} note={`${lines.role}\n${lines.licence}`} hint={lines.styles} testID={`font-${credit.family.toLowerCase().replace(/\s+/g, "-")}`} />;
}

/** The "clear recent files?" question, when it is up; answering closes it, and only "Clear" removes the names. */
function renderClearQuestion(confirming: boolean, clear: () => void, close: () => void): ReactElement | undefined {
  // Cancel and the back gesture answer "no"; neither touches the list
  if (!confirming) return undefined;
  return <ClearRecentsDialog onAnswer={(yes) => { close(); if (yes) clear(); }} />;
}
