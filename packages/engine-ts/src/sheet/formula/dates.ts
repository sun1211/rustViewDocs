// Excel serial dates (1900 system with the Lotus leap-year bug, and the 1904 system).
// Engine: $GRIDCRAFT core (1900/1904 dates).

/** Serial → { y, m, d } (UTC calendar). Serial 60 in the 1900 system is the fictitious 1900-02-29. */
export function serialToYmd(serial: number, date1904: boolean): { readonly y: number; readonly m: number; readonly d: number } {
  const days = Math.floor(serial);
  if (!date1904 && days === 60) return { y: 1900, m: 2, d: 29 };
  // Before day 60 the 1900 system has no off-by-one; from 61 on it counts the fake leap day
  const base = date1904 ? Date.UTC(1904, 0, 1) : days < 60 ? Date.UTC(1899, 11, 31) : Date.UTC(1899, 11, 30);
  const dt = new Date(base + days * 86400000);
  return { y: dt.getUTCFullYear(), m: dt.getUTCMonth() + 1, d: dt.getUTCDate() };
}

/** { y, m, d } → serial; months/days out of range roll over like Excel's DATE. */
export function ymdToSerial(y: number, m: number, d: number, date1904: boolean): number {
  // Excel treats years 0-1899 as offsets from 1900
  const year = y < 1900 ? y + 1900 : y;
  const ms = Date.UTC(year, m - 1, d);
  if (date1904) return Math.round((ms - Date.UTC(1904, 0, 1)) / 86400000);
  const serial = Math.round((ms - Date.UTC(1899, 11, 30)) / 86400000);
  // Dates before March 1900 are one less because of the fake leap day
  return serial <= 60 ? serial - 1 : serial;
}

/** Day of week (0 = Sunday) of a serial. */
export function weekday(serial: number, date1904: boolean): number {
  const { y, m, d } = serialToYmd(serial, date1904);
  return new Date(Date.UTC(y, m - 1, d)).getUTCDay();
}
