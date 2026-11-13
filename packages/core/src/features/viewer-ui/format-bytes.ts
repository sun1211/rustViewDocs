// Byte sizes for display, base 1024 as file managers show them. Pure: the unit names are not translated.

/** Byte units. */
const UNITS = ["B", "KB", "MB", "GB"] as const;

/** "1.4 MB": one decimal above bytes, none for bytes. */
export function formatBytes(bytes: number): string {
  // 1. Climb the unit ladder until the number is below 1024 (or the largest unit is reached)
  let value = Math.max(0, bytes);
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  // 2. Bytes show whole; larger sizes get one decimal
  const digits = unit === 0 ? 0 : 1;
  return `${value.toFixed(digits)} ${UNITS[unit]}`;
}

/** Translates the error limit parameter (bytes) to a readable size so "limit 52428800" reads "limit 50.0 MB". */
export function describeErrorParams(params: Readonly<Record<string, string | number>>): Readonly<Record<string, string | number>> {
  const out: Record<string, string | number> = { ...params };
  // Only the byte limits are sizes; counts keep their number
  if (typeof out.max === "number" && out.limit === "maxFileBytes") out.max = formatBytes(out.max);
  return out;
}
