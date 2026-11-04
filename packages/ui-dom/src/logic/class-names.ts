// Joins class names, skipping the falsy parts. Used by the `get<Thing>Class` helpers, never inside JSX (convention §8).

/** "a b" from `["a", false, "b"]`. */
export function classNames(...parts: readonly (string | false | undefined)[]): string {
  return parts.filter((p): p is string => typeof p === "string" && p !== "").join(" ");
}
