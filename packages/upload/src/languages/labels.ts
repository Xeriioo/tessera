import { LANGUAGES } from "./table";

/**
 * Language value to display name, plain text first and the rest by name.
 * Shared by the site's select, its share page's default name when there is no
 * title, and the extension, so none of them can drift.
 */
export const LANGUAGE_LABELS: ReadonlyMap<string, string> = new Map(
  LANGUAGES.map(({ id, label }) => [id, label] as const)
);

export function languageLabel(language: string): string | null {
  return LANGUAGE_LABELS.get(language) ?? null;
}

/** What a note in this language is saved as, without the dot. */
export function languageExtension(language: string): string {
  const known = LANGUAGES.find(({ id }) => id === language);
  return known?.extensions[0] ?? "txt";
}
