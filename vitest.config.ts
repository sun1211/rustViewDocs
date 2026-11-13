// Vitest runs every package's tests from source (`.js` imports resolve to `.ts`). UI tests (`.test.tsx`) opt into jsdom
// with a `@vitest-environment jsdom` docblock; everything else runs on plain Node.
import { defineConfig } from "vitest/config";

export default defineConfig({
  esbuild: { jsx: "automatic" },
  test: {
    include: ["packages/*/test/**/*.test.{ts,tsx}", "apps/*/test/**/*.test.{ts,tsx}"],
    // ui-native components run under Jest with the React Native preset (ADR 0011); Detox specs run only under Detox
    exclude: ["**/node_modules/**", "packages/ui-native/**", "apps/*/e2e/**"],
    testTimeout: 20_000,
  },
});
