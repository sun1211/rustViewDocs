// Vitest runs every package's tests from source (`.js` imports resolve to `.ts`). UI tests (`.test.tsx`) opt into jsdom
// with a `@vitest-environment jsdom` docblock; everything else runs on plain Node.
import { defineConfig } from "vitest/config";

export default defineConfig({
  esbuild: { jsx: "automatic" },
  test: { include: ["packages/*/test/**/*.test.{ts,tsx}", "apps/*/test/**/*.test.{ts,tsx}"], testTimeout: 20_000 },
});
