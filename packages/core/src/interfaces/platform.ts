// Platform capability contracts implemented by apps and adapter packages (architect §4.4).
// All read-only: there is deliberately no write API.

export interface FileSource {
  /** Size in bytes without reading the content (so limits can be enforced first). */
  size(id: string): Promise<number>;
  read(id: string): Promise<Uint8Array>;
  name(id: string): string;
}

export interface LinkLauncher { open(url: string): Promise<void> }
export interface ViewInteraction {
  askPassword(fileName: string, retry: boolean): Promise<string | undefined>;
  confirmExternalLink(url: string): Promise<boolean>;
}
export interface KeyValueStore {
  get(key: string): Promise<string | undefined>;
  set(key: string, value: string): Promise<void>;
}
export interface Clipboard { writeText(text: string): Promise<void> }
export interface Clock { now(): number }
