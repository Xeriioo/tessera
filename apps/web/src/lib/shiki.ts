import type { GrammarState } from "shiki/core";
import {
  createBundledHighlighter,
  createSingletonShorthands,
} from "shiki/core";
import { createJavaScriptRegexEngine } from "shiki/engine/javascript";

// Fine-grained bundle: only the languages this app needs, instead of shiki's
// default full bundle (~328 language chunks, ~10MB). rust-embed bakes all of
// `dist/` into the binary, so unused languages are dead weight there even
// though the browser only fetches what it uses.
// The other places to update are listed in @tessera/upload's
// `languages/index.ts`, and shiki.test.ts fails for one missing here.
const GRAMMARS = {
  c: () => import("@shikijs/langs/c"),
  cpp: () => import("@shikijs/langs/cpp"),
  csharp: () => import("@shikijs/langs/csharp"),
  css: () => import("@shikijs/langs/css"),
  dart: () => import("@shikijs/langs/dart"),
  diff: () => import("@shikijs/langs/diff"),
  docker: () => import("@shikijs/langs/docker"),
  dotenv: () => import("@shikijs/langs/dotenv"),
  elixir: () => import("@shikijs/langs/elixir"),
  go: () => import("@shikijs/langs/go"),
  graphql: () => import("@shikijs/langs/graphql"),
  html: () => import("@shikijs/langs/html"),
  ini: () => import("@shikijs/langs/ini"),
  java: () => import("@shikijs/langs/java"),
  javascript: () => import("@shikijs/langs/javascript"),
  json: () => import("@shikijs/langs/json"),
  jsx: () => import("@shikijs/langs/jsx"),
  kotlin: () => import("@shikijs/langs/kotlin"),
  log: () => import("@shikijs/langs/log"),
  lua: () => import("@shikijs/langs/lua"),
  make: () => import("@shikijs/langs/make"),
  markdown: () => import("@shikijs/langs/markdown"),
  nix: () => import("@shikijs/langs/nix"),
  perl: () => import("@shikijs/langs/perl"),
  php: () => import("@shikijs/langs/php"),
  powershell: () => import("@shikijs/langs/powershell"),
  python: () => import("@shikijs/langs/python"),
  r: () => import("@shikijs/langs/r"),
  ruby: () => import("@shikijs/langs/ruby"),
  rust: () => import("@shikijs/langs/rust"),
  scala: () => import("@shikijs/langs/scala"),
  scss: () => import("@shikijs/langs/scss"),
  shellscript: () => import("@shikijs/langs/shellscript"),
  sql: () => import("@shikijs/langs/sql"),
  svelte: () => import("@shikijs/langs/svelte"),
  swift: () => import("@shikijs/langs/swift"),
  terraform: () => import("@shikijs/langs/terraform"),
  toml: () => import("@shikijs/langs/toml"),
  tsx: () => import("@shikijs/langs/tsx"),
  typescript: () => import("@shikijs/langs/typescript"),
  vue: () => import("@shikijs/langs/vue"),
  xml: () => import("@shikijs/langs/xml"),
  yaml: () => import("@shikijs/langs/yaml"),
};

type Grammar = keyof typeof GRAMMARS;

/** Languages whose grammar goes by another name here than in the table. */
const OTHER_NAMES: Record<string, Grammar> = {
  dockerfile: "docker",
  makefile: "make",
  svg: "xml",
};

const THEMES = {
  "dark-plus": () => import("@shikijs/themes/dark-plus"),
  "light-plus": () => import("@shikijs/themes/light-plus"),
};

const { getSingletonHighlighter } = createSingletonShorthands(
  createBundledHighlighter<Grammar, keyof typeof THEMES>({
    engine: () => createJavaScriptRegexEngine(),
    langs: GRAMMARS,
    themes: THEMES,
  })
);

/** Minified code: a grammar takes seconds on one line, and says nothing in it. */
const MAX_LINE_LENGTH = 2000;

export interface Token {
  text: string;
  /** Both themes' colours, as `--shiki-light` and `--shiki-dark`. */
  style?: Record<string, string>;
}

/** Colours a run of lines, picking up where the run before it ended. */
export type Highlighter = (
  code: string,
  after?: GrammarState
) => { lines: Token[][]; state?: GrammarState };

/** `null` for a language without a grammar, such as plain text. */
export async function highlighterFor(
  language: string
): Promise<Highlighter | null> {
  const grammar = OTHER_NAMES[language] ?? language;
  if (!isGrammar(grammar)) {
    return null;
  }
  const shiki = await getSingletonHighlighter({
    langs: [grammar],
    themes: ["dark-plus", "light-plus"],
  });
  return (code, after) => {
    const { grammarState, tokens } = shiki.codeToTokens(code, {
      defaultColor: false,
      grammarState: after,
      lang: grammar,
      themes: { dark: "dark-plus", light: "light-plus" },
      tokenizeMaxLineLength: MAX_LINE_LENGTH,
    });
    return {
      lines: tokens.map((line) =>
        line.map(({ content, htmlStyle }) => ({
          style: htmlStyle,
          text: content,
        }))
      ),
      state: grammarState,
    };
  };
}

function isGrammar(name: string): name is Grammar {
  return Object.hasOwn(GRAMMARS, name);
}
