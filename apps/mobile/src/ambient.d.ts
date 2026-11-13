// Globals the app uses that Hermes provides at run time but the React Native types do not declare.

/** Runs a callback after the current task, before timers (present in Hermes). */
declare function queueMicrotask(callback: () => void): void;
