// TopBar (design "TopBar"): one 48 px row for every format. Sidebar toggle, file chip, pager, zoom, fit, search,
// full screen (Present on PowerPoint) and More. Excel drops the pager and Fit; the phone layout keeps only the essentials.
import { useCallback, useState, type ReactElement } from "react";
import type { DocumentKind } from "@viewdocs/core/domain";
import type { FitMode } from "@viewdocs/react";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import type { MoreAction, MoreItem } from "../logic/more-items.js";
import { FileChip } from "./view-only-badge.js";
import { IconButton } from "./icon-button.js";
import { MoreMenu } from "./more-menu.js";
import { PageInput, type PageInputProps } from "./page-input.js";
import { PopoverHost } from "./popover.js";
import { FitDropdown, ZoomControl, type ZoomControlProps } from "./zoom-controls.js";

/** Props of the top bar. Optional groups are `undefined` where the format does not show them. */
export interface TopBarProps {
  readonly kind: DocumentKind;
  readonly name: string;
  readonly phone: boolean;
  readonly sidebarOpen: boolean;
  readonly searchOpen: boolean;
  /** Absent for Excel. */
  readonly pager: PageInputProps | undefined;
  /** Absent on the phone layout (pinch to zoom). */
  readonly zoom: ZoomControlProps | undefined;
  /** Fit dropdown (Word and PowerPoint, wide layouts only). */
  readonly fit: { readonly fit: FitMode; readonly onFit: (fit: FitMode) => void; readonly onActual: () => void } | undefined;
  /** Whether the host can enter full screen. */
  readonly canFullscreen: boolean;
  readonly moreItems: readonly MoreItem[];
  readonly onToggleSidebar: () => void;
  readonly onSearch: () => void;
  readonly onFullscreen: () => void;
  readonly onPresent: () => void;
  readonly onMoreAction: (action: MoreAction) => void;
  readonly onFileClick: () => void;
}

/** The toolbar. */
export function TopBar(props: TopBarProps): ReactElement {
  // Left group: sidebar toggle and the file chip
  // Middle: pager and zoom (not for Excel, not on the phone)
  // Right: search, full screen or Present, More
  const { kind, name, phone, sidebarOpen, searchOpen, pager, zoom, fit, moreItems, onToggleSidebar, onSearch, onMoreAction, onFileClick } = props;
  const [menuOpen, setMenuOpen] = useState(false);
  const closeMenu = useCallback(() => { setMenuOpen(false); }, []);
  // Choosing a menu item runs its action and closes the menu
  const handleAction = (action: MoreAction): void => { setMenuOpen(false); onMoreAction(action); };

  return (
    <header className="vd-topbar" data-testid="top-bar">
      <IconButton icon="menu" label={t("ui.sidebar-toggle")} shortcut="F4" active={sidebarOpen} onClick={onToggleSidebar} testId="sidebar-toggle" />
      <FileChip kind={kind} name={name} compact={phone} onClick={onFileClick} />
      <span className="vd-topbar__spacer" />
      {renderPager(pager)}
      {renderZoomGroup(zoom, fit)}
      <IconButton icon="search" label={t("ui.search.label")} shortcut="Ctrl+F" active={searchOpen} onClick={onSearch} testId="search-toggle" />
      {renderFullscreen(props)}
      <PopoverHost
        open={menuOpen}
        onClose={closeMenu}
        trigger={<IconButton icon="more" label={t("ui.more")} active={menuOpen} hasPopup expanded={menuOpen} onClick={() => { setMenuOpen(!menuOpen); }} testId="more-button" />}
      >
        <MoreMenu items={moreItems} onAction={handleAction} />
      </PopoverHost>
    </header>
  );
}

/** The pager, except for Excel. */
function renderPager(pager: PageInputProps | undefined): ReactElement | undefined {
  if (!pager) return undefined;
  return <PageInput {...pager} />;
}

/** Separator, zoom control and fit dropdown, as far as the layout shows them. */
function renderZoomGroup(zoom: ZoomControlProps | undefined, fit: TopBarProps["fit"]): ReactElement | undefined {
  // The separator groups the page controls apart from the zoom controls
  // Fit lives next to zoom on wide layouts
  if (!zoom) return undefined;
  return (
    <>
      <span className="vd-sep" />
      <ZoomControl {...zoom} />
      {renderFit(fit)}
    </>
  );
}

/** Fit dropdown, when the format and width show it. */
function renderFit(fit: TopBarProps["fit"]): ReactElement | undefined {
  if (!fit) return undefined;
  return <FitDropdown fit={fit.fit} onFit={fit.onFit} onActual={fit.onActual} />;
}

/** "Present" on PowerPoint, "Full screen" elsewhere; neither on the phone layout. */
function renderFullscreen(props: TopBarProps): ReactElement | undefined {
  // PowerPoint shows Present (primary) instead of Full screen
  // The phone layout shows neither
  if (props.phone) return undefined;
  if (props.kind === "slides") {
    return (
      <button type="button" className="vd-btn is-primary" style={{ height: 32, margin: "0 4px" }} onClick={props.onPresent} data-testid="present-button">
        <Icon name="play" size={16} />
        {t("ui.present")}
      </button>
    );
  }
  if (!props.canFullscreen) return undefined;
  return <IconButton icon="full" label={t("ui.fullscreen")} shortcut="F11" onClick={props.onFullscreen} testId="fullscreen-button" />;
}
