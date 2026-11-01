/** Exhaustiveness guard for switches over unions (convention §7); reaching it means a case was forgotten. */
export function assertNever(value: never): never {
  // Only reachable through a type hole (e.g. data from outside the type system): fail loudly
  throw new Error(`Unexpected value: ${String(value)}`);
}
