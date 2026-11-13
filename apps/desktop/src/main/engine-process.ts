// Starts and watches the engine utility process (architect §6.1, §11 "Isolation and recovery"). The engine runs away
// from the UI; if it dies, the app restarts it and the window reconnects. Other windows and the app itself stay up.
import { utilityProcess, type MessagePortMain, type UtilityProcess } from "electron";
import type { FromEngine, ToEngine } from "../shared/messages.js";
import { nextRestart } from "./restart-policy.js";

/** Callbacks for what the engine asks of the main process. */
export interface EngineEvents {
  readonly onMessage: (message: FromEngine) => void;
  /** The process ended unexpectedly (before a restart is decided): documents it held are gone, and anything waiting on it is lost. */
  readonly onExit: () => void;
  /** A new process has been started after an unexpected exit. */
  readonly onRestart: () => void;
  /** The process keeps dying (a fourth exit within a minute, after three restarts): it will not be started again. */
  readonly onGiveUp: () => void;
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
  // When the process died unexpectedly, for the restart policy
  const exits: number[] = [];
  // Spawn (or respawn) the process and wire its messages and its exit
  const spawn = (): void => {
    // stdio is inherited so engine warnings reach the terminal in development
    child = utilityProcess.fork(entry, [], { serviceName: "ViewDocs engine", env: { ...process.env, ...env }, stdio: "inherit" });
    child.on("message", (message: FromEngine) => { events.onMessage(message); });
    child.on("exit", () => {
      // An exit while the app is quitting is expected; any other is a crash of the engine only
      if (stopped) return;
      child = undefined;
      events.onExit();
      // The policy spaces restarts out and gives up when the engine cannot stay up, so a document that crashes it cannot make the app spin
      const now = Date.now();
      const decision = nextRestart(exits, now);
      exits.push(now);
      if (!decision.restart) { events.onGiveUp(); return; }
      setTimeout(() => {
        // The app may have started quitting while the restart waited
        if (stopped) return;
        spawn();
        events.onRestart();
      }, decision.delayMs);
    });
  };
  spawn();
  return {
    post: (message, ports) => { child?.postMessage(message, ports ? [...ports] : undefined); },
    stop: () => { stopped = true; child?.kill(); },
  };
}
