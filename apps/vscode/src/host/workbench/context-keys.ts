// The context keys of the extension (plan VS3-01 step 3): `docViewer.active`, `docViewer.kind` and `docViewer.engineStopped`, for the
// `when` clauses of commands, menus and keybindings. A key is set only when its value changes.
import { CONTEXT_KEYS } from "../../shared/ids.js";
import type { EngineState } from "../engine/engine-supervisor.js";
import type { SessionRegistry } from "../editor/session-registry.js";

/** Sets a context key (`commands.executeCommand("setContext", key, value)`). */
export type SetContext = (key: string, value: string | boolean) => PromiseLike<unknown>;

/** Keeps the context keys in step with the registry and the engine state. */
export class ContextKeys {
  private readonly last = new Map<string, string | boolean>();

  constructor(private readonly setContext: SetContext, private readonly registry: SessionRegistry) {}

  /** Recomputes the keys from the registry and the engine state; only changed keys are set. */
  update(engine: EngineState): void {
    // 1. A ViewDocs editor is active, and which kind of document it shows ("" when none, so `==` clauses are simple)
    const active = this.registry.active();
    this.set(CONTEXT_KEYS.active, active !== undefined);
    this.set(CONTEXT_KEYS.kind, active?.kind ?? "");
    // 2. The engine was given up on: the Restart command is shown
    this.set(CONTEXT_KEYS.engineStopped, engine === "stopped");
  }

  private set(key: string, value: string | boolean): void {
    // Unchanged values are not sent again (VS Code treats every setContext as a change)
    if (this.last.get(key) === value) return;
    this.last.set(key, value);
    void this.setContext(key, value);
  }
}
