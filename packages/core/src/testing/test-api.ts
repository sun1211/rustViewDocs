// The test API injected into contract suites so core does not depend on a test runner.

/** Matcher subset used by the suites (Vitest/Jest compatible). */
export interface Expectation {
  toBe(x: unknown): void;
  toEqual(x: unknown): void;
  toBeGreaterThan(n: number): void;
  toBeLessThanOrEqual(n: number): void;
  toContain(x: unknown): void;
  toBeInstanceOf(c: abstract new (...args: never[]) => unknown): void;
  readonly not: Expectation;
}
/** describe/it/expect as provided by the runner. */
export interface TestApi {
  describe(name: string, fn: () => void): void;
  it(name: string, fn: () => void | Promise<void>): void;
  expect(v: unknown): Expectation;
}

/** Runs `fn` and returns what it threw (or undefined). */
export async function caught(fn: () => unknown): Promise<unknown> {
  try { await fn(); return undefined; } catch (e) { return e; }
}
