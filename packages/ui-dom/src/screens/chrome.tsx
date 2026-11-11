// Pieces every screen assembles the same way: the banner (progress, file changed), the search bar and the status bar.
import type { ReactElement } from "react";
import type { ViewerApi, ViewerDocument } from "@viewdocs/core/services";
import { ignoreGone, type SearchState } from "@viewdocs/react";
import { Banner, LoadingBar, SearchBar, StatusBar } from "../components/bars.js";
import { t } from "../i18n.js";

/** Banner slot: the loading bar while another file opens, or the "changed on disk" strip. */
export function renderBanner(loading: boolean, doc: ViewerDocument, viewer: ViewerApi): ReactElement | undefined {
  if (loading) return <LoadingBar value={undefined} />;
  if (!doc.changedOnDisk) return undefined;
  // Reload is offered, never forced (convention §11.4)
  return <Banner text={t("ui.changed.text")} action={t("ui.reload")} onAction={() => { void viewer.reload(doc.id); }} onDismiss={() => { void viewer.dismissChange(doc.id).catch(ignoreGone); }} />;
}

/** The search bar, while open. */
export function renderSearch(open: boolean, search: SearchState, where: string | undefined, onClose: () => void): ReactElement | undefined {
  // The bar is controlled: nothing is stored here
  // Query, options and results all come from the search hook
  // Closing clears the query so highlights disappear
  if (!open) return undefined;
  return (
    <SearchBar
      query={search.query}
      matchCase={search.matchCase}
      total={search.total}
      position={search.position}
      searching={search.searching}
      where={where}
      suggestions={search.suggestions}
      onSuggestion={search.setQuery}
      onQuery={search.setQuery}
      onMatchCase={search.setMatchCase}
      onNext={search.next}
      onPrevious={search.previous}
      onClose={onClose}
    />
  );
}

/** The status bar, unless hidden from More. */
export function renderStatus(visible: boolean, left: string, mode: string | undefined, zoom: number | undefined): ReactElement | undefined {
  if (!visible) return undefined;
  return <StatusBar left={left} mode={mode} zoom={zoom} />;
}
