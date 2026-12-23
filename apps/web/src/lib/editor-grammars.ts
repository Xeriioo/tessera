import type { StreamLanguage } from "@codemirror/language";
import type { Extension } from "@uiw/react-codemirror";

type Load = () => Promise<Extension>;

const javascript =
  (config: { jsx?: boolean; typescript?: boolean }): Load =>
  async () => {
    const mode = await import("@codemirror/lang-javascript");
    return mode.javascript(config);
  };

const html: Load = async () => {
  const mode = await import("@codemirror/lang-html");
  return mode.html();
};

/** A CodeMirror 5 mode, for a language without a parser of its own. */
const legacy =
  (load: () => Promise<Parameters<typeof StreamLanguage.define>[0]>): Load =>
  async () => {
    const [language, parser] = await Promise.all([
      import("@codemirror/language"),
      load(),
    ]);
    return language.StreamLanguage.define(parser);
  };

const clike = (name: "c" | "csharp" | "dart" | "kotlin" | "scala"): Load =>
  legacy(async () => {
    const modes = await import("@codemirror/legacy-modes/mode/clike");
    return modes[name];
  });

const properties = legacy(async () => {
  const mode = await import("@codemirror/legacy-modes/mode/properties");
  return mode.properties;
});

/**
 * What colours a language while it is typed. A language missing here is edited
 * as plain text, and still highlighted on the share page.
 */
const LOADERS: Record<string, Load> = {
  c: clike("c"),
  cpp: async () => {
    const mode = await import("@codemirror/lang-cpp");
    return mode.cpp();
  },
  csharp: clike("csharp"),
  css: async () => {
    const mode = await import("@codemirror/lang-css");
    return mode.css();
  },
  dart: clike("dart"),
  diff: legacy(async () => {
    const mode = await import("@codemirror/legacy-modes/mode/diff");
    return mode.diff;
  }),
  dockerfile: legacy(async () => {
    const mode = await import("@codemirror/legacy-modes/mode/dockerfile");
    return mode.dockerFile;
  }),
  dotenv: properties,
  go: async () => {
    const mode = await import("@codemirror/lang-go");
    return mode.go();
  },
  html,
  ini: properties,
  java: async () => {
    const mode = await import("@codemirror/lang-java");
    return mode.java();
  },
  javascript: javascript({ jsx: true }),
  json: async () => {
    const mode = await import("@codemirror/lang-json");
    return mode.json();
  },
  jsx: javascript({ jsx: true }),
  kotlin: clike("kotlin"),
  lua: legacy(async () => {
    const mode = await import("@codemirror/legacy-modes/mode/lua");
    return mode.lua;
  }),
  markdown: async () => {
    const mode = await import("@codemirror/lang-markdown");
    return mode.markdown();
  },
  perl: legacy(async () => {
    const mode = await import("@codemirror/legacy-modes/mode/perl");
    return mode.perl;
  }),
  php: async () => {
    const mode = await import("@codemirror/lang-php");
    return mode.php();
  },
  powershell: legacy(async () => {
    const mode = await import("@codemirror/legacy-modes/mode/powershell");
    return mode.powerShell;
  }),
  python: async () => {
    const mode = await import("@codemirror/lang-python");
    return mode.python();
  },
  r: legacy(async () => {
    const mode = await import("@codemirror/legacy-modes/mode/r");
    return mode.r;
  }),
  ruby: legacy(async () => {
    const mode = await import("@codemirror/legacy-modes/mode/ruby");
    return mode.ruby;
  }),
  rust: async () => {
    const mode = await import("@codemirror/lang-rust");
    return mode.rust();
  },
  scala: clike("scala"),
  scss: async () => {
    const mode = await import("@codemirror/lang-css");
    return mode.css();
  },
  shellscript: legacy(async () => {
    const mode = await import("@codemirror/legacy-modes/mode/shell");
    return mode.shell;
  }),
  sql: async () => {
    const mode = await import("@codemirror/lang-sql");
    return mode.sql();
  },
  svelte: html,
  svg: html,
  swift: legacy(async () => {
    const mode = await import("@codemirror/legacy-modes/mode/swift");
    return mode.swift;
  }),
  toml: legacy(async () => {
    const mode = await import("@codemirror/legacy-modes/mode/toml");
    return mode.toml;
  }),
  tsx: javascript({ jsx: true, typescript: true }),
  typescript: javascript({ typescript: true }),
  vue: html,
  xml: html,
  yaml: async () => {
    const mode = await import("@codemirror/lang-yaml");
    return mode.yaml();
  },
};

/** Kept past the form, which unmounts on a tab switch: no flash on the way back. */
const loaded = new Map<string, Extension>();

/** The grammar if it is already here. */
export function editorGrammar(language: string): Extension | undefined {
  return loaded.get(language);
}

/** Fetches a grammar, and says whether there is one that was not here before. */
export async function loadEditorGrammar(language: string): Promise<boolean> {
  const load = LOADERS[language];
  if (!load || loaded.has(language)) {
    return false;
  }
  try {
    loaded.set(language, await load());
    return true;
  } catch {
    // Offline, or a chunk gone after a deploy. Plain text can still be sent.
    return false;
  }
}
