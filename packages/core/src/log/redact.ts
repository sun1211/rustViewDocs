// Redaction (convention §13): runs before every sink so no file name, path, URL or e-mail reaches a log.

const PATH = /(?:[A-Za-z]:\\|\/)(?:[^\s"']+[\\/])+[^\s"']*/g;
const URL_RE = /\b[a-z][a-z0-9+.-]*:\/\/[^\s"']+/gi;
const EMAIL = /[\w.+-]+@[\w-]+\.[\w.-]+/g;

/** Replaces paths, URLs and e-mail addresses in a message with placeholders. */
export function redact(message: string): string {
  // URLs first (they contain slashes that would otherwise look like paths)
  return message.replace(URL_RE, "<url>").replace(PATH, "<path>").replace(EMAIL, "<email>");
}

/** A file name reduced to its extension, the only part of a name that may be logged. */
export function redactFileName(name: string): string {
  const dot = name.lastIndexOf(".");
  // No extension: nothing safe to keep
  return dot >= 0 ? `<file>${name.slice(dot).toLowerCase()}` : "<file>";
}
