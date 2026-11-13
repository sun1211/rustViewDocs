// KeyValueStore the engine host can use synchronously (architect §4.4) although the device writes asynchronously: the
// settings are loaded once at boot, reads come from memory, and every change is saved behind it, one write at a time.
import type { KeyValueStore } from "@viewdocs/core";

/** Saves the whole map; the device side writes a temporary file and renames it (atomic replace). */
export type SaveSettings = (entries: Readonly<Record<string, string>>) => Promise<void>;

/** A settings map that persists itself after every change. */
export class SyncedKeyValueStore implements KeyValueStore {
  private readonly data = new Map<string, string>();
  private saving: Promise<void> = Promise.resolve();
  private dirty = false;

  /** Starts from the settings read at boot; `save` persists, `onError` hears a failed save (a log, never a throw). */
  constructor(initial: Readonly<Record<string, string>>, private readonly save: SaveSettings, private readonly onError: () => void) {
    for (const [k, v] of Object.entries(initial)) this.data.set(k, v);
  }

  /** Current value or `undefined`. */
  get(key: string): string | undefined { return this.data.get(key); }

  /** Stores a value and schedules a save. */
  set(key: string, value: string): void { this.data.set(key, value); this.schedule(); }

  /** Removes a value and schedules a save. */
  delete(key: string): void { this.data.delete(key); this.schedule(); }

  /** Resolves when every change made so far has been written (tests and shutdown). */
  async flush(): Promise<void> {
    await this.saving;
  }

  /** Queues one save; changes made while a save runs are folded into the next one. */
  private schedule(): void {
    // Several changes in one turn share one write: mark dirty and let the chain pick it up
    if (this.dirty) return;
    this.dirty = true;
    this.saving = this.saving.then(async () => {
      // Clear the flag before snapshotting, so a change during the write schedules another save
      this.dirty = false;
      try {
        await this.save(Object.fromEntries(this.data));
      } catch {
        // A failed save must not break reading: the next change tries again, and the host logs it
        this.onError();
      }
    });
  }
}
