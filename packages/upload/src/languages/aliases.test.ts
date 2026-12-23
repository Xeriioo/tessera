import { describe, expect, it } from "vite-plus/test";

import {
  languageFromClassName,
  languageFromPath,
  normalizeLanguage,
} from "./aliases";
import examples from "./examples.json";
import { LANGUAGES } from "./table";

describe("normalizeLanguage", () => {
  it("maps other tools' names and extensions to ours, whatever their case", () => {
    expect(normalizeLanguage("ts")).toBe("typescript");
    expect(normalizeLanguage("TSX")).toBe("tsx");
    expect(normalizeLanguage("yml")).toBe("yaml");
    expect(normalizeLanguage("bash")).toBe("shellscript");
  });

  it("returns null for a name it does not know, so detection still gets a turn", () => {
    expect(normalizeLanguage("cobol")).toBeNull();
    // Not a key of the table, even though every object has it.
    expect(normalizeLanguage("constructor")).toBeNull();
    // Named, but it says nothing has been recognised.
    expect(normalizeLanguage("plaintext")).toBeNull();
  });
});

describe("languageFromClassName", () => {
  it.each([
    ["language-rust", "rust"],
    ["hljs language-js", "javascript"],
    ["lang-py s-code-block", "python"],
    ["highlight highlight-source-shell notranslate", "shellscript"],
    ["language-c++", "cpp"],
  ])("reads %s", (className, expected) => {
    expect(languageFromClassName(className)).toBe(expected);
  });

  it("skips a class it does not know for a later one it does", () => {
    expect(languageFromClassName("language-unknown lang-go")).toBe("go");
  });

  it("returns null when nothing names a language", () => {
    expect(languageFromClassName("")).toBeNull();
    expect(languageFromClassName("code-block highlighted")).toBeNull();
    expect(languageFromClassName("language-cobol")).toBeNull();
  });
});

describe("languageFromPath", () => {
  it.each(examples.names)("reads $name as $language", ({ language, name }) => {
    expect(languageFromPath(name)).toBe(language);
  });
});

describe("the table", () => {
  it("gives every name, extension and file to one language only", () => {
    for (const field of ["extensions", "files", "interpreters"] as const) {
      const all = LANGUAGES.flatMap((language) => language[field] ?? []);
      expect(all.filter((value, at) => all.indexOf(value) !== at)).toEqual([]);
    }
    const names = LANGUAGES.flatMap(({ id, names: others = [] }) => [
      id,
      ...others,
    ]);
    expect(names).toHaveLength(new Set(names).size);
  });
});
