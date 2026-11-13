import { useMemo, type ReactElement } from "react";
import { ScrollView, View } from "react-native";
import type { ViewSettings } from "@viewdocs/core/domain";
import type { PlatformCapabilities } from "@viewdocs/core/features";
import type { ViewerDocument } from "@viewdocs/core/services";
import { BottomSheet } from "../components/bottom-sheet.js";
import { SheetRow } from "../components/sheet-row.js";
import { AppText } from "../components/app-text.js";
import { t } from "../i18n.js";
import { buildMoreItems, type MoreAction } from "../logic/more-items.js";

/** Props of the More sheet. */
export interface MoreSheetProps {
  readonly doc: ViewerDocument;
  readonly view: ViewSettings;
  readonly capabilities: PlatformCapabilities | undefined;
  readonly notesOpen: boolean;
  /** Other open documents, to switch between them (empty when this is the only one). */
  readonly others: readonly ViewerDocument[];
  readonly onAction: (action: MoreAction) => void;
  readonly onActivate: (id: string) => void;
  readonly onOpenFile: () => void;
  readonly onClose: () => void;
}

/** The More menu as a bottom sheet (design "MobileMenuScreen"): the kind's items, then the open files and a way to open another. */
export function MoreSheet({ doc, view, capabilities, notesOpen, others, onAction, onActivate, onOpenFile, onClose }: MoreSheetProps): ReactElement {
  // The kind's items first, then a way to open another file and the list of other open documents
  // The list scrolls inside the sheet so a long list never grows past the screen
  const items = useMemo(() => buildMoreItems({ kind: doc.kind, view, capabilities, notesOpen }), [doc.kind, view, capabilities, notesOpen]);
  return (
    <BottomSheet title={doc.name} onClose={onClose} testID="more-sheet">
      <ScrollView style={{ maxHeight: 520 }}>
        {items.map((item) => <SheetRow key={item.id} icon={item.icon} label={item.label} hint={item.value} onPress={() => { onAction(item.action); }} testID={`more-${item.id}`} />)}
        <SheetRow icon="folder" label={t("ui.open-file")} onPress={onOpenFile} testID="more-open-file" />
        {renderOthers(others, onActivate)}
      </ScrollView>
    </BottomSheet>
  );
}

/** Other open documents, to switch between them; only shown when more than one file is open. */
function renderOthers(others: readonly ViewerDocument[], onActivate: (id: string) => void): ReactElement | undefined {
  // The label above the rows uses the muted colour so it reads as a heading, not an item
  // Shown only when more than one file is open; each row switches the active document
  if (others.length === 0) return undefined;
  return (
    <View testID="open-files">
      <AppText variant="ui-label" muted style={{ paddingHorizontal: 16, paddingTop: 8 }}>{t("ui.info.open-files")}</AppText>
      {others.map((d) => <SheetRow key={d.id} icon="file" label={d.name} onPress={() => { onActivate(d.id); }} testID="open-file-item" />)}
    </View>
  );
}
