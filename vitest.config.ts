// Vitest runs every package's tests from source (`.js` imports resolve to `.ts`).
import { defineConfig } from "vitest/config";
export default defineConfig({ test: { include: ["packages/*/test/**/*.test.ts"], testTimeout: 20_000 } });
