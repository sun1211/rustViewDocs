// PageInput (design "PageInput"): previous, editable number, "/ total", next. Invalid input shakes and resets.
import { useEffect, useState, type ChangeEvent, type KeyboardEvent, type ReactElement } from "react";
import { t } from "../i18n.js";
import { classNames } from "../logic/class-names.js";
import { IconButton } from "./icon-button.js";

/** Props of the pager. `value` is the 1-based number shown. */
export interface PageInputProps {
  readonly value: number;
  readonly total: number;
  readonly noun: "page" | "slide";
  /** Called with the typed text on Enter; returns false when the text was not a valid number. */
  readonly onSubmit: (text: string) => boolean;
  readonly onPrevious: () => void;
  readonly onNext: () => void;
}

/** How long the invalid state (shake) lasts, in ms (design "Motion": 150 ms or less). */
const SHAKE_MS = 150;

/** The page or slide box of the top bar. */
export function PageInput({ value, total, noun, onSubmit, onPrevious, onNext }: PageInputProps): ReactElement {
  // The box mirrors the current number; typing edits a local copy until Enter
  // Enter validates in the parent, which knows the page count
  const [text, setText] = useState(String(value));
  const [invalid, setInvalid] = useState(false);
  // Follow the document: scrolling changes the current page, and the box shows it
  useEffect(() => { setText(String(value)); }, [value]);

  const handleChange = (event: ChangeEvent<HTMLInputElement>): void => { setText(event.target.value); };
  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>): void => {
    // Enter submits; a bad value shakes for 150 ms and the box returns to the current number
    if (event.key !== "Enter") return;
    if (onSubmit(text)) return;
    setInvalid(true);
    setText(String(value));
    setTimeout(() => { setInvalid(false); }, SHAKE_MS);
  };
  const handleBlur = (): void => { setText(String(value)); };

  return (
    <div className="vd-pager">
      <IconButton icon="left" label={t(`ui.${noun}.previous`)} shortcut="PgUp" onClick={onPrevious} testId="pager-previous" />
      <input
        className={getPageInputClass(invalid)}
        value={text}
        inputMode="numeric"
        aria-label={t(`ui.${noun}.input-label`)}
        onChange={handleChange}
        onKeyDown={handleKeyDown}
        onBlur={handleBlur}
        data-testid="pager-input"
      />
      <span className="vd-pager__total vd-tabnum">{t("ui.pager.total", { total })}</span>
      <IconButton icon="right" label={t(`ui.${noun}.next`)} shortcut="PgDn" onClick={onNext} testId="pager-next" />
    </div>
  );
}

/** The invalid state adds the danger border and the shake. */
function getPageInputClass(invalid: boolean): string {
  return classNames("vd-pageinput", invalid && "is-invalid");
}
