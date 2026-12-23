import { describe, expect, it } from "vite-plus/test";

import { detectLanguage, recognizeLanguage } from "./detect";
import examples from "./examples.json";
import rules from "./rules.json";
import { LANGUAGES } from "./table";

/**
 * `examples.json` is also what `tess` is tested against, which keeps the two
 * readings of `rules.json` from drifting. The point is not to cover every
 * language but to catch a new rule breaking an existing one: add a case with
 * each new language, above all for one that is easily stolen (mermaid's
 * `graph TD` used to be taken by yaml or markdown).
 */
describe("detectLanguage", () => {
  it.each(examples.texts)("reads $text as $language", ({ language, text }) => {
    expect(detectLanguage(text)).toBe(language);
  });

  it("has rules for languages of the table only", () => {
    const known = new Set(LANGUAGES.map(({ id }) => id));
    const named = [
      ...rules.rules.map(({ id }) => id),
      ...rules.upgrades.flatMap(({ from, to }) => [from, to]),
    ];
    expect(named.filter((id) => !known.has(id))).toEqual([]);
  });

  it("answers fast enough to run at every key, whatever is typed", () => {
    const runs = ["\n", "\t\n", "a", "a: ", "<a ", "(a, ", "{ a ", "# a\n"];
    for (const run of runs) {
      const started = performance.now();
      detectLanguage(`x${run.repeat(20_000)}x`);
      // Tens of milliseconds at worst; a pattern that backtracks takes minutes
      expect(performance.now() - started).toBeLessThan(2000);
    }
  });
});

describe("recognizeLanguage", () => {
  it("believes the name first, then the text", () => {
    expect(recognizeLanguage("notes.md", '{"a": [1, 2, 3]}')).toBe("markdown");
    expect(recognizeLanguage("payload", '{"a": [1, 2, 3]}')).toBe("json");
    expect(recognizeLanguage("payload", "nothing to see here")).toBeNull();
  });
});
