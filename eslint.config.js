// Root ESLint flat config. Carries the convention §8 rendering rule (all .tsx) and the shared-package bans (§13, §18).
import js from "@eslint/js";
import tseslint from "typescript-eslint";

export default tseslint.config(
  // Build output, dependencies and the read-only engine references are never linted
  { ignores: ["**/dist/**", "**/.tsbuild/**", "**/node_modules/**", "docs/**", "engine/**", "**/*.d.ts", "packages/fonts/**", "packages/i18n/**", "apps/mobile/ios/**", "apps/mobile/android/**", "apps/mobile/e2e/.artifacts/**", "apps/**/e2e/screenshots/**", "apps/*/release/**", "apps/vscode/.vscode-test/**", "apps/vscode/test/e2e/.runs/**"] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    files: ["**/*.ts", "**/*.tsx"],
    rules: {
      // §7: no `any`; unknown + narrowing instead
      "@typescript-eslint/no-explicit-any": "error",
      // §13 / §18: shared packages log through @viewdocs/core/log, never console.*
      "no-console": "error",
      // §7 / §18: absent values are undefined, never null
      "no-restricted-syntax": ["error", { selector: "Literal[raw='null']", message: "Use undefined, not null (convention §7)." }],
      "@typescript-eslint/no-unused-vars": ["error", { argsIgnorePattern: "^_", varsIgnorePattern: "^_" }],
    },
  },
  {
    // §8: no inline conditions inside JSX (applies to every .tsx in the repo)
    files: ["**/*.tsx"],
    rules: {
      "no-restricted-syntax": ["error",
        { selector: "JSXExpressionContainer ConditionalExpression", message: "No conditional expression inside JSX (including props and map callbacks). Use a named function (convention §8)." },
        { selector: "JSXExpressionContainer LogicalExpression", message: "No logical expression inside JSX (including props and map callbacks). Use a named function (convention §8)." },
        { selector: "JSXExpressionContainer > CallExpression > ArrowFunctionExpression.callee", message: "No IIFE in JSX. Use a named render function (convention §8)." },
        { selector: "Literal[raw='null']", message: "Use undefined, not null (convention §7)." },
      ],
    },
  },
  {
    // React Native tooling (Metro, Babel, Detox, Jest) loads its configuration with `require`: those files are CommonJS by necessity
    files: ["apps/mobile/*.config.js", "apps/mobile/.detoxrc.js", "apps/mobile/e2e/*.config.js", "packages/ui-native/*.config.cjs", "apps/vscode/test/support/memfs-extension/*.js"],
    languageOptions: { sourceType: "commonjs", globals: { module: "writable", require: "readonly", __dirname: "readonly", process: "readonly" } },
    rules: { "@typescript-eslint/no-require-imports": "off" },
  },
  {
    // ui-native component tests run under Jest, whose globals are not Vitest's
    files: ["packages/ui-native/test/**/*.{ts,tsx}"],
    languageOptions: { globals: { jest: "readonly", describe: "readonly", it: "readonly", expect: "readonly", beforeEach: "readonly", afterEach: "readonly" } },
  },
  {
    // ADR 0011 §9: the platform log adapter is the one place in the mobile app that may call `console`
    files: ["apps/mobile/src/adapters/native-log-sink.ts"],
    rules: { "no-console": "off" },
  },
  {
    // §5.1: core must not import platform modules (Node built-ins, React, DOM-bound libraries, engine adapters)
    files: ["packages/core/src/**/*.ts"],
    rules: {
      "no-restricted-imports": ["error", { patterns: ["node:*", "fs", "path", "os", "react", "react-native", "electron", "@viewdocs/engine-*", "@viewdocs/node", "@viewdocs/protocol", "@viewdocs/react", "@viewdocs/ui-*"] }],
    },
  },
  {
    // Developer tools and tests may print and use Node freely
    files: ["tools/**/*.{ts,mjs,js}", "**/test/**/*.{ts,tsx}", "apps/**/{e2e,scripts}/**/*.{mjs,ts}"],
    languageOptions: { globals: { process: "readonly", console: "readonly", TextEncoder: "readonly", TextDecoder: "readonly", Buffer: "readonly", document: "readonly", window: "readonly", performance: "readonly", requestAnimationFrame: "readonly" } },
    rules: { "no-console": "off" },
  },
  {
    // The VS Code extension's scripts and tests (Node ESM): Node globals, plus Mocha's in the integration suite that runs inside VS Code
    files: ["apps/vscode/{scripts,test}/**/*.mjs", "apps/vscode/.vscode-test.mjs"],
    languageOptions: { globals: { process: "readonly", console: "readonly", Buffer: "readonly", setTimeout: "readonly", clearTimeout: "readonly", setInterval: "readonly", clearInterval: "readonly", URL: "readonly", performance: "readonly", fetch: "readonly", AbortController: "readonly", TextDecoder: "readonly", TextEncoder: "readonly" } },
    rules: { "no-console": "off" },
  },
  {
    files: ["apps/vscode/test/integration/**/*.mjs"],
    languageOptions: { globals: { describe: "readonly", it: "readonly", before: "readonly", after: "readonly", beforeEach: "readonly", afterEach: "readonly" } },
  },
  {
    // E2E callbacks run inside the webview page (`frame.evaluate`), where the browser's globals exist
    files: ["apps/vscode/test/e2e/**/*.mjs", "apps/vscode/scripts/perf.mjs"],
    languageOptions: { globals: { document: "readonly", window: "readonly", HTMLCanvasElement: "readonly", getComputedStyle: "readonly", getSelection: "readonly", MessagePort: "readonly", DataTransfer: "readonly", File: "readonly", DragEvent: "readonly", KeyboardEvent: "readonly", MutationObserver: "readonly", PerformanceObserver: "readonly", CanvasRenderingContext2D: "readonly", requestAnimationFrame: "readonly" } },
  },
  {
    // End-to-end scripts also hold callbacks that run inside the page (`page.evaluate`), where the browser's globals exist
    files: ["apps/**/e2e/**/*.mjs"],
    languageOptions: { globals: { getComputedStyle: "readonly", getSelection: "readonly", MessagePort: "readonly", DataTransfer: "readonly", File: "readonly", DragEvent: "readonly", MutationObserver: "readonly", PerformanceObserver: "readonly", CanvasRenderingContext2D: "readonly" } },
  },
);
