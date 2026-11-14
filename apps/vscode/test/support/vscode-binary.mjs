// Finds the VS Code the tests run against: `DOCVIEWER_VSCODE_PATH` (the Electron or Code executable), a VS Code installed on this machine, or
// nothing (the runner then downloads the stable version once, into .vscode-test). Using the installed one keeps local runs offline and fast.
import { existsSync } from "node:fs";

/** Where VS Code stable is usually installed, per platform. */
const CANDIDATES = {
  darwin: ["/Applications/Visual Studio Code.app/Contents/MacOS/Code", "/Applications/Visual Studio Code.app/Contents/MacOS/Electron"],
  win32: [`${process.env.LOCALAPPDATA ?? ""}\\Programs\\Microsoft VS Code\\Code.exe`, "C:\\Program Files\\Microsoft VS Code\\Code.exe"],
  linux: ["/usr/share/code/code", "/opt/visual-studio-code/code", "/usr/lib/code/code"],
};

/** The executable path to use, or `undefined` to download a copy. */
export function findVsCode() {
  // 1. An explicit path wins (CI, another version, insiders)
  const given = process.env.DOCVIEWER_VSCODE_PATH;
  if (given) return given;
  // 2. A machine install, unless the run asked for the download (`DOCVIEWER_VSCODE_DOWNLOAD=1`)
  if (process.env.DOCVIEWER_VSCODE_DOWNLOAD === "1") return undefined;
  return (CANDIDATES[process.platform] ?? []).find((path) => existsSync(path));
}
