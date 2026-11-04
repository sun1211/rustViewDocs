// ViewOnlyBadge and FileChip (design "ViewOnlyBadge", "FileChip"): the file name always carries "View only".
import type { ReactElement } from "react";
import { Icon, getKindIcon } from "../icons/icon.js";
import { t } from "../i18n.js";
import type { DocumentKind } from "@viewdocs/core/domain";

/** Gray pill with an eye icon; the tooltip explains the app has no edit or save. */
export function ViewOnlyBadge(): ReactElement {
  // The tooltip says why there is no edit or save
  return (
    <span className="vd-badge" title={t("ui.view-only-hint")} data-testid="view-only-badge">
      <Icon name="eye" size={12} />
      {t("ui.view-only")}
    </span>
  );
}

/** Props of the file chip. */
export interface FileChipProps {
  readonly kind: DocumentKind;
  readonly name: string;
  /** Mobile: leave the badge out. */
  readonly compact?: boolean | undefined;
  readonly onClick?: (() => void) | undefined;
}

/** Format icon, truncated file name and badge; clicking opens the document properties. */
export function FileChip({ kind, name, compact, onClick }: FileChipProps): ReactElement {
  // The chip shows the format icon, the name and the badge
  // The name is truncated by CSS; the full name is the tooltip
  return (
    <button type="button" className="vd-file" onClick={onClick} title={name} data-testid="file-chip">
      <Icon name={getKindIcon(kind)} />
      <span className="vd-file__name">{name}</span>
      {renderBadge(compact)}
    </button>
  );
}

/** The badge, except in the compact mobile bar. */
function renderBadge(compact: boolean | undefined): ReactElement | undefined {
  if (compact === true) return undefined;
  return <ViewOnlyBadge />;
}
