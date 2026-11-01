// Root ESLint flat config. Carries the convention §8 rendering rule (all .tsx) and the shared-package bans (§13, §18).
import js from "@eslint/js";
import tseslint from "typescript-eslint";

export default tseslint.config(
  // Build output, dependencies and the read-only engine references are never linted
  { ignores: ["**/dist/**", "**/node_modules/**", "docs/**", "engine/**", "**/*.d.ts", "packages/fonts/**", "packages/i18n/**"] },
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
    // §5.1: core must not import platform modules (Node built-ins, React, DOM-bound libraries, engine adapters)
    files: ["packages/core/src/**/*.ts"],
    rules: {
      "no-restricted-imports": ["error", { patterns: ["node:*", "fs", "path", "os", "react", "react-native", "electron", "@viewdocs/engine-*", "@viewdocs/node", "@viewdocs/protocol", "@viewdocs/react", "@viewdocs/ui-*"] }],
    },
  },
  {
    // Developer tools and tests may print and use Node freely
    files: ["tools/**/*.{ts,mjs,js}", "**/test/**/*.ts"],
    languageOptions: { globals: { process: "readonly", console: "readonly", TextEncoder: "readonly", TextDecoder: "readonly", Buffer: "readonly" } },
    rules: { "no-console": "off" },
  },
);
