// Configuration of `@vscode/test-cli` (plan VS0-07): the integration suite runs inside a real VS Code, on a temporary copy of the fixture
// workspace, with an empty profile and the end-to-end hooks switched on. `pnpm vscode:test:integration` runs it (see scripts/run-integration.mjs).
// Two runs, each in its own VS Code: the activation test needs an extension that nobody has activated yet, so it has a window of its own.
import { cpSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "@vscode/test-cli";
import { findVsCode } from "./test/support/vscode-binary.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const installed = findVsCode();

/** One run: its own temporary workspace (the tests may touch files: they work on a copy), profile and window. */
function run(label, files) {
  // (short names: VS Code puts a socket in the user data folder, and a socket path may not be longer than about 100 characters on macOS)
  const work = mkdtempSync(join(tmpdir(), `dvi-${label.slice(0, 3)}-`));
  const workspace = join(work, "workspace");
  cpSync(join(here, "test/fixtures/workspace"), workspace, { recursive: true });
  return {
    label, files,
    extensionDevelopmentPath: here,
    workspaceFolder: workspace,
    // A VS Code from this machine when there is one, otherwise the stable download (version and platform pinned by test-electron)
    ...(installed ? { useInstallation: { fromPath: installed } } : { version: "stable" }),
    // An empty profile each run; no other extension; no welcome tab
    launchArgs: [`--user-data-dir=${join(work, "ud")}`, `--extensions-dir=${join(work, "ext")}`, "--disable-extensions", "--skip-welcome", "--skip-release-notes", "--disable-telemetry"],
    env: { DOCVIEWER_E2E: "1", DOCVIEWER_TEST_WORKSPACE: workspace, DOCVIEWER_E2E_RELEASE_MS: "1500" },
    mocha: { ui: "bdd", timeout: 60_000, color: false },
  };
}

// DOCVIEWER_TEST_FILES (set by `--files`) runs just those files in one window
export default defineConfig(process.env.DOCVIEWER_TEST_FILES
  ? [run("selected", process.env.DOCVIEWER_TEST_FILES)]
  : [run("activation", "test/integration/00-activate.spec.mjs"), run("suite", "test/integration/0[1-9]-*.spec.mjs")]);
