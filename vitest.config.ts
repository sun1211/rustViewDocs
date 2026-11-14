// Vitest runs every package's tests from source (`.js` imports resolve to `.ts`). UI tests (`.test.tsx`) opt into jsdom
// with a `@vitest-environment jsdom` docblock; everything else runs on plain Node.
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

export default defineConfig({
  esbuild: { jsx: "automatic" },
  // The VS Code extension's host code imports `vscode`, which only exists inside VS Code: tests get an in-memory fake (apps/vscode/test/support)
  resolve: { alias: { vscode: fileURLToPath(new URL("./apps/vscode/test/support/vscode-fake.ts", import.meta.url)) } },
  test: {
    include: ["packages/*/test/**/*.test.{ts,tsx}", "apps/*/test/**/*.test.{ts,tsx}"],
    // ui-native components run under Jest with the React Native preset (ADR 0011); Detox specs run only under Detox
    exclude: ["**/node_modules/**", "packages/ui-native/**", "apps/*/e2e/**", "apps/vscode/test/e2e/**", "apps/vscode/test/integration/**"],
    testTimeout: 20_000,
  },
});
