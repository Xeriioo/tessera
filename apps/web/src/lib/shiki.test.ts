import { LANGUAGE_LABELS } from "@tessera/upload/languages";
import examples from "@tessera/upload/languages/examples.json";
import { describe, expect, it } from "vite-plus/test";

import { highlighterFor } from "./shiki";

/** Plain text has nothing to colour, and a diagram is drawn instead. */
const WITHOUT_GRAMMAR = new Set(["mermaid", "plaintext"]);

const LANGUAGES = [...LANGUAGE_LABELS.keys()].filter(
  (language) => !WITHOUT_GRAMMAR.has(language)
);

function textIn(language: string): string {
  const example = examples.texts.find((entry) => entry.language === language);
  expect(example, `examples.json has no text in ${language}`).toBeDefined();
  return example?.text ?? "";
}

describe("highlighterFor", () => {
  it.each(LANGUAGES)("colours %s", async (language) => {
    const highlight = await highlighterFor(language);
    const code = textIn(language);
    const { lines } = highlight?.(code) ?? { lines: [] };

    const text = lines.map((line) => line.map((token) => token.text).join(""));
    expect(text.join("\n")).toBe(code.replaceAll("\r\n", "\n"));
    const colours = lines.flat().map(({ style }) => style?.["--shiki-dark"]);
    expect(new Set(colours).size).toBeGreaterThan(1);
  });

  it("carries a comment over from one run of lines to the next", async () => {
    const highlight = await highlighterFor("css");
    const first = highlight?.("/* a");
    const comment = first?.lines[0]?.[0]?.style;
    const next = highlight?.("b */", first?.state);
    expect(next?.lines[0]?.[0]?.style).toEqual(comment);
  });

  it("has nothing for a language it does not know", async () => {
    expect(await highlighterFor("cobol")).toBeNull();
    expect(await highlighterFor("constructor")).toBeNull();
  });
});
