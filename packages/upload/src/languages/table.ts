import languages from "./languages.json";

/** One entry of `languages.json`, which the command line reads as well. */
export interface Language {
  /** What a share stores, and what the highlighter knows it by. */
  id: string;
  label: string;
  /** Without the dot. The first one is what a note is saved as. */
  extensions: readonly string[];
  /** What else other tools call it. */
  names?: readonly string[];
  /** Whole file names, in lower case. */
  files?: readonly string[];
  /** File names that may carry a suffix: `Dockerfile`, `Dockerfile.dev`. */
  families?: readonly string[];
  /** What runs it, as a `#!` line names it, without a version. */
  interpreters?: readonly string[];
}

export const LANGUAGES: readonly Language[] = languages;

/** From every value of one field to the language it stands for. */
export function indexed(
  valuesOf: (language: Language) => readonly string[] | undefined
): ReadonlyMap<string, string> {
  return new Map(
    LANGUAGES.flatMap((language) =>
      (valuesOf(language) ?? []).map((value) => [value, language.id] as const)
    )
  );
}
