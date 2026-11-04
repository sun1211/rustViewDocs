// Starts and watches the engine utility process (architect §6.1, §11 "Isolation and recovery"). The engine runs away
// from the UI; if it dies, the app restarts it and the window reconnects. Other windows and the app itself stay up.
import { utilityProcess, type MessagePortMain, type UtilityProcess } from "electron";
import type { FromEngine, ToEngine } from "../shared/messages.js";

/** Callbacks for what the engine asks of the main process. */
export interface EngineEvents {
  readonly onMessage: (message: FromEngine) => void;
  /** The process ended unexpectedly; a new one has been started. */
  readonly onRestart: () => void;
}

/** A running engine process and the ways to talk to it. */
export interface EngineProcess {
  /** Sends a message, optionally transferring ports. */
  post(message: ToEngine, ports?: readonly MessagePortMain[]): void;
  /** Stops the process for good (quitting). */
  stop(): void;
}

/** Forks the engine host and keeps it alive. */
export function startEngine(entry: string, env: Readonly<Record<string, string>>, events: EngineEvents): EngineProcess {
  // The process is restarted from here, so the rest of the app never holds a dead handle
  let child: UtilityProcess | undefined;
  let stopped = false;
  // Spawn (or respawn) the process and wire its messages and its exit
  const spawn = (): void => {
    // stdio is inherited so engine warnings reach the terminal in development
    child = utilityProcess.fork(entry, [], { serviceName: "ViewDocs engine", env: { ...process.env, ...env }, stdio: "inherit" });
    child.on("message", (message: FromEngine) => { events.onMessage(message); });
    child.on("exit", () => {
      // An exit while the app is quitting is expected; any other is a crash of the engine only
      if (stopped) return;
      child = undefined;
      spawn();
      events.onRestart();
    });
  };
  spawn();
  return {
    post: (message, ports) => { child?.postMessage(message, ports ? [...ports] : undefined); },
    stop: () => { stopped = true; child?.kill(); },
  };
}
