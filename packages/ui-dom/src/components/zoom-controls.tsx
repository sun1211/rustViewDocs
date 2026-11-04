// ZoomControl and FitDropdown (design "ZoomControl", "FitDropdown").
import { useCallback, useState, type ReactElement } from "react";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import type { FitMode } from "@viewdocs/react";
import { classNames } from "../logic/class-names.js";
import { IconButton } from "./icon-button.js";
import { PopoverHost } from "./popover.js";

/** Zoom presets of the dropdown, as fractions. */
export const ZOOM_PRESETS: readonly number[] = [0.5, 0.75, 1, 1.25, 1.5, 2, 3];

/** A choice in a menu of zoom or fit values. */
interface Choice {
  readonly id: string;
  readonly label: string;
  readonly checked: boolean;
  readonly apply: () => void;
}

/** Props of the zoom control. */
export interface ZoomControlProps {
  readonly zoom: number;
  readonly fit: FitMode;
  /** Label of the dropdown button ("100%" or "Fit width"). */
  readonly label: string;
  /** Tablet widths merge the fit options into this dropdown (design "Layout"). */
  readonly mergeFit: boolean;
  readonly onZoomIn: () => void;
  readonly onZoomOut: () => void;
  readonly onZoom: (zoom: number) => void;
  readonly onFit: (fit: FitMode) => void;
}

/** Zoom out, percentage dropdown, zoom in. */
export function ZoomControl(props: ZoomControlProps): ReactElement {
  // The dropdown lists the presets, and the fit options on tablet
  // A choice closes the menu
  // Buttons step through the same zoom steps as the keyboard
  const { zoom, fit, label, mergeFit, onZoomIn, onZoomOut, onZoom, onFit } = props;
  const [open, setOpen] = useState(false);
  const close = useCallback(() => { setOpen(false); }, []);
  // Presets (and the fit options on tablet) as one list; choosing an entry applies it and closes the menu
  const choices = buildZoomChoices({ zoom, fit, mergeFit, onZoom, onFit });
  const choose = (choice: Choice): void => { choice.apply(); setOpen(false); };

  return (
    <div className="vd-zoom">
      <IconButton icon="minus" label={t("ui.zoom.out")} shortcut="Ctrl –" onClick={onZoomOut} testId="zoom-out" />
      <PopoverHost
        open={open}
        onClose={close}
        alignLeft
        trigger={<ZoomTrigger label={label} open={open} onToggle={() => { setOpen(!open); }} />}
      >
        <ChoiceMenu choices={choices} onChoose={choose} />
      </PopoverHost>
      <IconButton icon="plus" label={t("ui.zoom.in")} shortcut="Ctrl +" onClick={onZoomIn} testId="zoom-in" />
    </div>
  );
}

/** The percentage button that opens the dropdown. */
function ZoomTrigger({ label, open, onToggle }: { readonly label: string; readonly open: boolean; readonly onToggle: () => void }): ReactElement {
  // The label shows the percentage or the fit mode
  return (
    <button type="button" className="vd-select" aria-haspopup="menu" aria-expanded={open} aria-label={t("ui.zoom.level")} onClick={onToggle} data-testid="zoom-level">
      {label}
      <Icon name="down" />
    </button>
  );
}

/** Builds the dropdown entries: presets, then (tablet) the fit options. */
function buildZoomChoices(o: { readonly zoom: number; readonly fit: FitMode; readonly mergeFit: boolean; readonly onZoom: (z: number) => void; readonly onFit: (f: FitMode) => void }): readonly Choice[] {
  // A preset is checked only when the zoom is fixed and equal to it
  const presets: Choice[] = ZOOM_PRESETS.map((value) => ({
    id: `zoom-${value}`, label: `${Math.round(value * 100)}%`, checked: o.fit === "none" && Math.abs(o.zoom - value) < 0.005, apply: () => { o.onZoom(value); },
  }));
  if (!o.mergeFit) return presets;
  return [...presets, ...buildFitChoices(o.fit, o.onFit, o.onZoom)];
}

/** Fit width, fit page and actual size as menu entries. */
export function buildFitChoices(fit: FitMode, onFit: (f: FitMode) => void, onZoom: (z: number) => void): readonly Choice[] {
  // Actual size is an action, not a mode, so it is never checked
  return [
    { id: "fit-width", label: t("ui.fit.width"), checked: fit === "width", apply: () => { onFit("width"); } },
    { id: "fit-page", label: t("ui.fit.page"), checked: fit === "page", apply: () => { onFit("page"); } },
    { id: "actual", label: t("ui.zoom.actual"), checked: false, apply: () => { onZoom(1); } },
  ];
}

/** A list of choices as menu items. */
export function ChoiceMenu({ choices, onChoose }: { readonly choices: readonly Choice[]; readonly onChoose: (c: Choice) => void }): ReactElement {
  // Radio semantics: one entry is checked
  return (
    <div className="vd-menu vd-menu--select" role="menu">
      {choices.map((choice) => <ChoiceItem key={choice.id} choice={choice} onChoose={onChoose} />)}
    </div>
  );
}

/** One row of a choice menu. */
function ChoiceItem({ choice, onChoose }: { readonly choice: Choice; readonly onChoose: (c: Choice) => void }): ReactElement {
  // The click chooses; the parent applies and closes
  return (
    <button type="button" role="menuitemradio" aria-checked={choice.checked} className={getChoiceClass(choice.checked)} onClick={() => { onChoose(choice); }} data-testid={`choice-${choice.id}`}>
      {choice.label}
    </button>
  );
}

/** The checked entry shows a dot (see `.vd-menu__item.is-checked`). */
function getChoiceClass(checked: boolean): string {
  return classNames("vd-menu__item", checked && "is-checked");
}

/** Props of the fit dropdown. */
export interface FitDropdownProps {
  readonly fit: FitMode;
  readonly onFit: (fit: FitMode) => void;
  readonly onActual: () => void;
}

/** Fit width / Fit page / Actual size (Word and PowerPoint only). */
export function FitDropdown({ fit, onFit, onActual }: FitDropdownProps): ReactElement {
  // Fit width, fit page and actual size
  // A choice closes the menu
  const [open, setOpen] = useState(false);
  const close = useCallback(() => { setOpen(false); }, []);
  // The same three choices as the merged tablet menu, shown on their own on desktop
  const choices = buildFitChoices(fit, onFit, () => { onActual(); });
  const choose = (choice: Choice): void => { choice.apply(); setOpen(false); };
  return (
    <PopoverHost
      open={open}
      onClose={close}
      alignLeft
      trigger={(
        <button type="button" className="vd-select" aria-haspopup="menu" aria-expanded={open} onClick={() => { setOpen(!open); }} data-testid="fit-dropdown">
          {t("ui.fit.label")}
          <Icon name="down" />
        </button>
      )}
    >
      <ChoiceMenu choices={choices} onChoose={choose} />
    </PopoverHost>
  );
}
