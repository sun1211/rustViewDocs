// Runs the v1.0 engine tests with two hooks added in memory (no v1.0 file is changed): every document the engine
// opens and every picture it decodes is written to VD_CAPTURE.
import { join } from "node:path";

const SRC = process.env.VIEWDOCS_SRC;
const hooks = [
  ["/engine-ts/src/engine.ts", /(async open\(req: EngineOpenRequest, signal\?: AbortSignal\): Promise<EngineDocument> \{)/, "$1\n    globalThis.__capture?.(req.name, req.bytes, req.password);"],
  ["/engine-ts/src/image/decode.ts", /(export function decodeImage\([^\n]*\{)/, "$1\n  globalThis.__captureImage?.(bytes);"],
];

export default {
  root: SRC,
  plugins: [{
    name: "capture", enforce: "pre",
    transform(code, id) {
      const hook = hooks.find(([file]) => id.endsWith(file));
      if (!hook) return undefined;
      // A hook that no longer matches would silently capture nothing
      if (!hook[1].test(code)) throw new Error(`capture hook does not match ${id}`);
      return code.replace(hook[1], hook[2]);
    },
  }],
  server: { fs: { allow: [SRC, import.meta.dirname] } },
  test: { include: ["packages/engine-ts/test/**/*.test.ts"], setupFiles: [join(import.meta.dirname, "setup.mjs")], testTimeout: 60000 },
};
