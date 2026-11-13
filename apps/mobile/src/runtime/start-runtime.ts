// Starts the engine host and connects a remote viewer to it. Today the host runs on the UI's JavaScript thread, time-sliced by the
// protocol server (one request per turn); the UI only talks to it through a `Transport`, so moving it to a background runtime
// (ADR 0011) changes this file and nothing above it.
import { createRemoteViewer, serveViewer, type RemoteViewer } from "@viewdocs/protocol";
import { createEngineHost, type EngineHost, type EngineHostOptions } from "../engine/host.js";
import { installTextDecoder } from "../engine/text-decoder.js";
import { createDirectPair } from "./direct-transport.js";

/** A running engine: the viewer the UI uses, and the host controls the app shell needs (open a path, stats). */
export interface EngineRuntime {
  /** The viewer proxy; its snapshots arrive as events. */
  readonly viewer: RemoteViewer;
  /** Host-side controls that are not part of the viewer API. */
  readonly host: EngineHost;
  /** Stops serving and rejects pending calls. */
  dispose(): void;
}

/** Boots the host and connects to it. */
export async function startRuntime(options: EngineHostOptions): Promise<EngineRuntime> {
  // 1. Hermes' TextDecoder is too small for the engine (UTF-16 parts, latin1 fonts, fatal UTF-8)
  installTextDecoder(globalThis as { TextDecoder?: unknown });
  // 2. Core and the engine, composed over the device capabilities
  const host = await createEngineHost(options);
  // 3. Serve the masked viewer on one end of a direct pair; the UI gets the other end
  const [serverEnd, clientEnd] = createDirectPair();
  const stop = serveViewer(host.viewer, serverEnd, { onLoad: (n) => { host.setForeground(n); } });
  const viewer = createRemoteViewer(clientEnd);
  return { viewer, host, dispose: () => { viewer.dispose(); stop(); serverEnd.close(); } };
}
