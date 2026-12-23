/**
 * Recognising a language someone else already named: VS Code's mode, a file
 * name, or the class a web page put on a code block.
 */
import { indexed } from "./table";

/** Plain text is left out: a tool saying so has recognised nothing. */
const BY_NAME = indexed(({ extensions, id, names }) =>
  id === "plaintext" ? [] : [id, ...(names ?? []), ...extensions]
);
const BY_EXTENSION = indexed(({ extensions }) => extensions);
const BY_FILE = indexed(({ families, files }) => [
  ...(files ?? []),
  ...(families ?? []),
]);
const BY_FAMILY = indexed(({ families }) => families);

/**
 * The language another tool calls `id`. Unknown ids return null instead of
 * plaintext, so detectLanguage still gets a chance to guess.
 */
export function normalizeLanguage(id: string): string | null {
  return BY_NAME.get(id.toLowerCase()) ?? null;
}

/**
 * A code block's class names, as Prism, highlight.js and markdown-it write
 * them (`language-ts`, `lang-rs`) or GitHub does (`highlight-source-js`).
 */
const LANGUAGE_CLASS = /\b(?:language|lang|highlight-source)-(?<id>[\w+#-]+)/gu;

/**
 * The language a code block's `class` attribute names, if it names one this
 * project knows. `null` leaves it to `detectLanguage`.
 */
export function languageFromClassName(className: string): string | null {
  for (const match of className.matchAll(LANGUAGE_CLASS)) {
    const language = match.groups?.id
      ? normalizeLanguage(match.groups.id)
      : null;
    if (language) {
      return language;
    }
  }
  return null;
}

/**
 * The language a file name or path is in: by its whole name (`Dockerfile`,
 * `Cargo.lock`), its extension (`/blob/main/src/app.tsx`), or the name it is a
 * variant of (`.env.local`). `null` for one we do not know.
 */
export function languageFromPath(path: string): string | null {
  const name = path.slice(path.search(/[^/\\]*$/u)).toLowerCase();
  const whole = BY_FILE.get(name);
  if (whole) {
    return whole;
  }
  const dot = name.lastIndexOf(".");
  if (dot === -1) {
    return null;
  }
  const extension = dot > 0 ? BY_EXTENSION.get(name.slice(dot + 1)) : undefined;
  if (extension) {
    return extension;
  }
  // `.env.local` is a variant of `.env`, whose own dot does not count
  const suffix = name.indexOf(".", 1);
  return suffix > 0 ? (BY_FAMILY.get(name.slice(0, suffix)) ?? null) : null;
}
