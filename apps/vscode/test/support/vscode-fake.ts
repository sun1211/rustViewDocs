// An in-memory `vscode` module for unit tests (plan VS0-07): only what the host code uses, with a `fake` controller to drive and inspect it.
// The root vitest config aliases `vscode` to this file; the real module exists only inside VS Code.
// It implements behaviour, not types: the host is type-checked against `@types/vscode`, and the integration suite runs the real thing.

/** A listener list with the shape of `vscode.EventEmitter`. */
export class EventEmitter<T> {
  private readonly listeners = new Set<(value: T) => unknown>();

  /** The event: subscribe with a function, get a disposable back. */
  readonly event = (listener: (value: T) => unknown): { dispose(): void } => {
    this.listeners.add(listener);
    return { dispose: () => { this.listeners.delete(listener); } };
  };

  /** Calls every listener (a copy of the list, so listeners may unsubscribe). */
  fire(value: T): void {
    for (const listener of [...this.listeners]) listener(value);
  }

  dispose(): void {
    this.listeners.clear();
  }
}

/** Runs a function when disposed (`vscode.Disposable`). */
export class Disposable {
  constructor(private readonly callOnDispose: () => void) {}

  dispose(): void {
    this.callOnDispose();
  }

  /** Combines disposables. */
  static from(...disposables: readonly { dispose(): unknown }[]): Disposable {
    return new Disposable(() => { for (const d of disposables) d.dispose(); });
  }
}

/** A URI: scheme, authority and path are what the host reads. */
export class Uri {
  private constructor(readonly scheme: string, readonly authority: string, readonly path: string, readonly query: string = "", readonly fragment: string = "") {}

  /** A `file:` URI from a path. */
  static file(path: string): Uri {
    return new Uri("file", "", path.startsWith("/") ? path : `/${path.replace(/\\/g, "/")}`);
  }

  /** Parses `scheme://authority/path?query#fragment`. */
  static parse(value: string): Uri {
    const match = /^([a-zA-Z][a-zA-Z0-9+.-]*):(?:\/\/([^/?#]*))?([^?#]*)(?:\?([^#]*))?(?:#(.*))?$/.exec(value);
    if (!match) throw new Error("invalid uri");
    return new Uri(match[1] ?? "", match[2] ?? "", match[3] ?? "", match[4] ?? "", match[5] ?? "");
  }

  /** Joins path segments, resolving `..` (as `Uri.joinPath` does). */
  static joinPath(base: Uri, ...segments: string[]): Uri {
    const parts = base.path.split("/");
    // Segments may themselves hold slashes or `..`, which `Uri.joinPath` resolves
    for (const segment of segments.join("/").split("/")) {
      if (segment === "..") parts.pop();
      else if (segment !== "" && segment !== ".") parts.push(segment);
    }
    return new Uri(base.scheme, base.authority, parts.join("/") || "/", base.query, base.fragment);
  }

  get fsPath(): string {
    return this.path;
  }

  toString(): string {
    const authority = this.authority !== "" || this.scheme === "file" ? `//${this.authority}` : "";
    return `${this.scheme}:${authority}${this.path}${this.query ? `?${this.query}` : ""}${this.fragment ? `#${this.fragment}` : ""}`;
  }
}

/** A glob relative to a base folder. */
export class RelativePattern {
  constructor(readonly baseUri: Uri, readonly pattern: string) {}
}

export const ViewColumn = { Active: -1, Beside: -2, One: 1, Two: 2 } as const;
export const ProgressLocation = { SourceControl: 1, Window: 10, Notification: 15 } as const;
export const FileType = { Unknown: 0, File: 1, Directory: 2, SymbolicLink: 64 } as const;

/** A text tab's input. */
export class TabInputText {
  constructor(readonly uri: Uri) {}
}

/** A custom editor tab's input. */
export class TabInputCustom {
  constructor(readonly uri: Uri, readonly viewType: string) {}
}

/** A file system error with a VS Code style code. */
export class FileSystemError extends Error {
  constructor(message: string, readonly code: string) {
    super(message);
  }
}

// ---- the fake world ------------------------------------------------------------------------------------------------

/** A webview panel the tests drive. */
export interface FakePanel {
  readonly webview: {
    options: unknown;
    html: string;
    readonly cspSource: string;
    asWebviewUri(uri: Uri): Uri;
    postMessage(message: unknown): Promise<boolean>;
    onDidReceiveMessage(listener: (message: unknown) => unknown): { dispose(): void };
    readonly posted: unknown[];
    /** Delivers a message as if the page had posted it. */
    receive(message: unknown): void;
  };
  active: boolean;
  visible: boolean;
  viewColumn: number | undefined;
  reveal(column?: number, preserveFocus?: boolean): void;
  onDidChangeViewState(listener: (event: { webviewPanel: FakePanel }) => unknown): { dispose(): void };
  onDidDispose(listener: () => unknown): { dispose(): void };
  dispose(): void;
  readonly revealed: number;
  /** Fires a view state change after the test set `active` or `visible`. */
  changeViewState(): void;
}

/** Creates a panel. */
function createPanel(): FakePanel {
  const received = new EventEmitter<unknown>();
  const viewState = new EventEmitter<{ webviewPanel: FakePanel }>();
  const disposed = new EventEmitter<undefined>();
  const posted: unknown[] = [];
  let revealed = 0;
  // The panel records what the host posts and lets the test play the page
  const panel: FakePanel = {
    webview: {
      options: undefined,
      html: "",
      cspSource: "vscode-webview://fake",
      // A webview URI keeps the path, so a test can see which file was asked for
      asWebviewUri: (uri) => Uri.parse(`vscode-webview://fake${uri.path}`),
      postMessage: async (message) => { posted.push(message); return true; },
      onDidReceiveMessage: (listener) => received.event(listener),
      posted,
      receive: (message) => { received.fire(message); },
    },
    active: true,
    visible: true,
    viewColumn: 1,
    // Counting reveals tells a test that a tab was brought forward
    reveal: () => { revealed++; },
    onDidChangeViewState: (listener) => viewState.event(listener),
    onDidDispose: (listener) => disposed.event(() => listener()),
    // Disposing a panel is what the user closing its tab does: the host hears it through onDidDispose
    dispose: () => { disposed.fire(undefined); },
    get revealed() { return revealed; },
    changeViewState: () => { viewState.fire({ webviewPanel: panel }); },
  };
  return panel;
}

/** A quick pick the tests drive. */
export interface FakeQuickPick {
  items: readonly { label: string; hit?: unknown }[];
  value: string;
  busy: boolean;
  title: string | undefined;
  placeholder: string | undefined;
  matchOnDescription: boolean;
  selectedItems: readonly { label: string; hit?: unknown }[];
  shown: boolean;
  disposed: boolean;
  show(): void;
  hide(): void;
  dispose(): void;
  onDidChangeValue(listener: (value: string) => unknown): { dispose(): void };
  onDidAccept(listener: () => unknown): { dispose(): void };
  onDidHide(listener: () => unknown): { dispose(): void };
  /** Test control: types a value. */
  type(value: string): void;
  /** Test control: accepts the item at `index`. */
  accept(index: number): void;
}

/** Creates a quick pick. */
function createQuickPick(): FakeQuickPick {
  const change = new EventEmitter<string>();
  const accept = new EventEmitter<undefined>();
  const hide = new EventEmitter<undefined>();
  // The pick keeps what the host set (items, title) and lets the test type and accept
  const pick: FakeQuickPick = {
    items: [], value: "", busy: false, title: undefined, placeholder: undefined, matchOnDescription: true, selectedItems: [], shown: false, disposed: false,
    show: () => { pick.shown = true; },
    hide: () => { pick.shown = false; hide.fire(undefined); },
    dispose: () => { pick.disposed = true; },
    onDidChangeValue: (listener) => change.event(listener),
    onDidAccept: (listener) => accept.event(() => listener()),
    onDidHide: (listener) => hide.event(() => listener()),
    // Typing sets the value first, as the real input does, then tells the listeners
    type: (value) => { pick.value = value; change.fire(value); },
    accept: (index) => { const item = pick.items[index]; pick.selectedItems = item ? [item] : []; accept.fire(undefined); },
  };
  return pick;
}

/** The output channel the fake creates: every line, by level. */
export interface FakeChannel {
  readonly name: string;
  readonly lines: { level: string; text: string }[];
  shown: number;
  disposed: boolean;
}

/** A configuration section's values by key. */
type ConfigValues = Record<string, unknown>;

/** State and controls of the fake `vscode`. Tests reset it with `fake.reset()`. */
class FakeWorld {
  readonly commands = new Map<string, (...args: unknown[]) => unknown>();
  readonly executed: { command: string; args: unknown[] }[] = [];
  readonly channels: FakeChannel[] = [];
  readonly providers = new Map<string, { provider: unknown; options: unknown }>();
  readonly panels: FakePanel[] = [];
  readonly quickPicks: FakeQuickPick[] = [];
  readonly messages: string[] = [];
  readonly progress: { title: string | undefined; settled: boolean }[] = [];
  readonly clipboard: { text: string } = { text: "" };
  readonly opened: string[] = [];
  readonly files = new Map<string, Uint8Array>();
  readonly directories = new Set<string>();
  readonly watchers: { pattern: RelativePattern; change: EventEmitter<undefined>; create: EventEmitter<undefined>; delete: EventEmitter<undefined>; disposed: boolean }[] = [];
  readonly config: ConfigValues = {};
  readonly windowState = new EventEmitter<{ focused: boolean }>();
  /** Fired when the tabs or tab groups change (a test calls `fake.tabsChanged.fire(undefined)` after setting `activeTab`). */
  readonly tabsChanged = new EventEmitter<undefined>();
  readonly configChange = new EventEmitter<{ affectsConfiguration(section: string): boolean }>();
  /** Paths the fake file system refuses to read, by error code. */
  readonly failures = new Map<string, string>();
  /** Writes attempted through the fake file system (the host must never make one). */
  readonly writes: string[] = [];
  openDialogResult: Uri[] | undefined;
  activeTab: { input: unknown } | undefined;
  activeTextEditor: { document: { uri: Uri } } | undefined;
  language = "en";

  /** Puts a file in the fake file system. */
  addFile(path: string, bytes: Uint8Array): void {
    this.files.set(path, bytes);
  }

  /** Creates a panel and registers it for inspection. */
  newPanel(): FakePanel {
    const panel = createPanel();
    this.panels.push(panel);
    return panel;
  }

  /** The handler registered for a command. */
  command(id: string): (...args: unknown[]) => unknown {
    const handler = this.commands.get(id);
    if (!handler) throw new Error(`command not registered: ${id}`);
    return handler;
  }

  /** Back to an empty world (tests call it in `beforeEach`). */
  reset(): void {
    // 1. What the host registered and did: commands, channels, providers, panels, pickers
    this.commands.clear();
    this.executed.length = 0;
    this.channels.length = 0;
    this.providers.clear();
    this.panels.length = 0;
    this.quickPicks.length = 0;
    this.messages.length = 0;
    this.progress.length = 0;
    // 2. What the host sent out: clipboard, opened links, messages
    this.clipboard.text = "";
    this.opened.length = 0;
    // 3. The fake world around it: files, folders, watchers, settings and forced failures
    this.files.clear();
    this.directories.clear();
    this.watchers.length = 0;
    for (const key of Object.keys(this.config)) delete this.config[key];
    this.failures.clear();
    this.writes.length = 0;
    this.openDialogResult = undefined;
    this.activeTab = undefined;
    this.activeTextEditor = undefined;
    this.language = "en";
  }
}

/** The controller tests use. */
export const fake = new FakeWorld();

// ---- the module surface --------------------------------------------------------------------------------------------

export const commands = {
  registerCommand: (id: string, handler: (...args: unknown[]) => unknown): Disposable => {
    // Registered commands are kept by id; disposing the registration removes the command
    fake.commands.set(id, handler);
    return new Disposable(() => { fake.commands.delete(id); });
  },
  executeCommand: async (id: string, ...args: unknown[]): Promise<unknown> => {
    fake.executed.push({ command: id, args });
    return fake.commands.get(id)?.(...args);
  },
};

export const window = {
  createOutputChannel: (name: string): { trace(m: string): void; debug(m: string): void; info(m: string): void; warn(m: string): void; error(m: string): void; show(): void; dispose(): void } => {
    // Every line is kept with its level so a test can read what was logged
    const channel: FakeChannel = { name, lines: [], shown: 0, disposed: false };
    fake.channels.push(channel);
    const at = (level: string) => (text: string): void => { channel.lines.push({ level, text }); };
    return { trace: at("trace"), debug: at("debug"), info: at("info"), warn: at("warn"), error: at("error"), show: () => { channel.shown++; }, dispose: () => { channel.disposed = true; } };
  },
  registerCustomEditorProvider: (viewType: string, provider: unknown, options: unknown): Disposable => {
    fake.providers.set(viewType, { provider, options });
    return new Disposable(() => { fake.providers.delete(viewType); });
  },
  showOpenDialog: async (): Promise<Uri[] | undefined> => fake.openDialogResult,
  showInformationMessage: async (message: string): Promise<undefined> => { fake.messages.push(message); return undefined; },
  createQuickPick: (): FakeQuickPick => { const pick = createQuickPick(); fake.quickPicks.push(pick); return pick; },
  withProgress: async <T>(options: { title?: string }, task: () => PromiseLike<T>): Promise<T> => {
    // The entry is kept so a test can see whether the progress was shown and whether it ended
    const entry = { title: options.title, settled: false };
    fake.progress.push(entry);
    try { return await task(); } finally { entry.settled = true; }
  },
  onDidChangeWindowState: (listener: (state: { focused: boolean }) => unknown): { dispose(): void } => fake.windowState.event(listener),
  get activeTextEditor(): { document: { uri: Uri } } | undefined { return fake.activeTextEditor; },
  tabGroups: {
    get activeTabGroup(): { activeTab: { input: unknown } | undefined; viewColumn: number } { return { activeTab: fake.activeTab, viewColumn: 1 }; },
    onDidChangeTabs: (listener: () => unknown): { dispose(): void } => fake.tabsChanged.event(() => listener()),
    onDidChangeTabGroups: (listener: () => unknown): { dispose(): void } => fake.tabsChanged.event(() => listener()),
  },
};

/** The read-only file system (and the write methods the host must never call, which record themselves). */
export const workspace = {
  fs: {
    stat: async (uri: Uri): Promise<{ size: number; type: number }> => {
      // A failure a test forced for this path comes first, then folders, then the file itself
      const code = fake.failures.get(uri.path);
      if (code) throw new FileSystemError("stat failed", code);
      if (fake.directories.has(uri.path)) return { size: 0, type: FileType.Directory };
      const bytes = fake.files.get(uri.path);
      if (!bytes) throw new FileSystemError("not found", "FileNotFound");
      return { size: bytes.byteLength, type: FileType.File };
    },
    readFile: async (uri: Uri): Promise<Uint8Array> => {
      // A copy is returned, as a real file system returns fresh bytes
      const code = fake.failures.get(uri.path);
      if (code) throw new FileSystemError("read failed", code);
      const bytes = fake.files.get(uri.path);
      if (!bytes) throw new FileSystemError("not found", "FileNotFound");
      return bytes.slice();
    },
    writeFile: async (uri: Uri): Promise<void> => { fake.writes.push(`writeFile ${uri.path}`); },
    delete: async (uri: Uri): Promise<void> => { fake.writes.push(`delete ${uri.path}`); },
    rename: async (uri: Uri): Promise<void> => { fake.writes.push(`rename ${uri.path}`); },
  },
  createFileSystemWatcher: (pattern: RelativePattern): { onDidChange: EventEmitter<undefined>["event"]; onDidCreate: EventEmitter<undefined>["event"]; onDidDelete: EventEmitter<undefined>["event"]; dispose(): void } => {
    const entry = { pattern, change: new EventEmitter<undefined>(), create: new EventEmitter<undefined>(), delete: new EventEmitter<undefined>(), disposed: false };
    fake.watchers.push(entry);
    return { onDidChange: (l) => entry.change.event(l), onDidCreate: (l) => entry.create.event(l), onDidDelete: (l) => entry.delete.event(l), dispose: () => { entry.disposed = true; } };
  },
  getConfiguration: (section?: string): { get<T>(key: string): T | undefined } => ({
    get: <T>(key: string): T | undefined => fake.config[section ? `${section}.${key}` : key] as T | undefined,
  }),
  onDidChangeConfiguration: (listener: (event: { affectsConfiguration(section: string): boolean }) => unknown): { dispose(): void } => fake.configChange.event(listener),
};

export const env = {
  get language(): string { return fake.language; },
  clipboard: { writeText: async (text: string): Promise<void> => { fake.clipboard.text = text; } },
  openExternal: async (uri: Uri): Promise<boolean> => { fake.opened.push(uri.toString()); return true; },
};
