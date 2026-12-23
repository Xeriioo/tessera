import { languageFromPath } from "./aliases";
import rules from "./rules.json";
import { indexed } from "./table";

// Guesses the language of pasted code, by the rules in `rules.json`. The
// command line has the same few steps in `apps/cli/src/language.rs`, over the
// same file, and `examples.json` holds both to the same answers.

/** Read from the start of the text: enough to tell, and cheap at every key. */
const SAMPLE_CHARS = 16_384;
const MIN_CHARS_TO_GUESS = 12;
const DEFAULT_MIN_HINTS = 2;
const DEFAULT_MIN_LINES = 2;

interface Rule {
  id: string;
  /** Syntax valid only in this language; one match settles it. */
  unique: readonly RegExp[];
  /** Matched by at least half the lines, and `minLines`: settles it as well. */
  lines?: RegExp;
  minLines: number;
  hints: readonly RegExp[];
  minHints: number;
  /** Lines starting with `# ` mean something, and are not left out. */
  wholeText: boolean;
}

const FLAGS = /^\(\?(?<flags>[ims]+)\)/u;

/**
 * A pattern as both regex engines write it. Rust reads flags from a leading
 * `(?m)`; here they have to be passed apart. `\s` matches newlines: `[ \t]` is
 * for spaces only.
 */
function compiled(source: string): RegExp {
  const flags = FLAGS.exec(source)?.groups?.flags ?? "";
  return new RegExp(source.replace(FLAGS, ""), `u${flags}`);
}

/** In order: on a tie the earlier one wins. */
const RULES: readonly Rule[] = rules.rules.map((rule) => ({
  hints: (rule.hints ?? []).map(compiled),
  id: rule.id,
  lines: rule.lines ? compiled(rule.lines) : undefined,
  minHints: rule.minHints ?? DEFAULT_MIN_HINTS,
  minLines: rule.minLines ?? DEFAULT_MIN_LINES,
  unique: (rule.unique ?? []).map(compiled),
  wholeText: rule.wholeText ?? false,
}));

/** Languages told apart from the one they extend: JSX from JavaScript. */
const UPGRADES = rules.upgrades.map(({ from, to, when }) => ({
  from,
  to,
  when: compiled(when),
}));

const BY_INTERPRETER = indexed(({ interpreters }) => interpreters);

/** `#!/usr/bin/env -S python3.12 -u` names `python`. */
function languageFromShebang(code: string): string | null {
  if (!code.startsWith("#!")) {
    return null;
  }
  const [line = ""] = code.slice(2).split("\n", 1);
  const program = line
    .trim()
    .split(/\s+/u)
    .map((word) => word.slice(word.lastIndexOf("/") + 1))
    .find((word) => word !== "env" && !/^-|=/u.test(word));
  const name = program?.toLowerCase().replace(/[\d.]+$/u, "") ?? "";
  return BY_INTERPRETER.get(name) ?? null;
}

function isJson(code: string): boolean {
  if (!/^[{[]/u.test(code)) {
    return false;
  }
  try {
    JSON.parse(code);
    return true;
  } catch {
    return false;
  }
}

/** A comment is prose, and prose has the words of any language in it. */
const COMMENT_LINE = /^[ \t]*#+[ \t]/u;

interface Sample {
  text: string;
  /** The text without its `# ` lines. */
  code: string;
  /** The lines of `code` that are not blank. */
  lines: readonly string[];
}

function sampleOf(text: string): Sample {
  const start = text.slice(0, SAMPLE_CHARS).replaceAll("\r\n", "\n");
  const lines = start.split("\n").filter((line) => !COMMENT_LINE.test(line));
  return {
    code: lines.join("\n"),
    lines: lines.filter((line) => line.trim() !== ""),
    text: start,
  };
}

function settledBy(rule: Rule, sample: Sample): boolean {
  const { lines: alike } = rule;
  if (alike) {
    const count = sample.lines.filter((line) => alike.test(line)).length;
    if (count >= rule.minLines && count * 2 >= sample.lines.length) {
      return true;
    }
  }
  const text = rule.wholeText ? sample.text : sample.code;
  return rule.unique.some((pattern) => pattern.test(text));
}

function scoredByHints(sample: Sample): string | null {
  let bestId: string | null = null;
  let bestCount = 0;

  for (const rule of RULES) {
    const text = rule.wholeText ? sample.text : sample.code;
    const count = rule.hints.filter((pattern) => pattern.test(text)).length;
    if (count >= rule.minHints && count > bestCount) {
      bestId = rule.id;
      bestCount = count;
    }
  }

  return bestId;
}

/**
 * Guesses the language of pasted text. Returns null when unsure; the caller
 * should keep the current choice, not fall back to plaintext.
 */
export function detectLanguage(code: string): string | null {
  const trimmed = code.trim();
  if (trimmed.length < MIN_CHARS_TO_GUESS) {
    return null;
  }
  const named = languageFromShebang(trimmed);
  if (named) {
    return named;
  }
  if (isJson(trimmed)) {
    return "json";
  }

  const sample = sampleOf(trimmed);
  const found =
    RULES.find((rule) => settledBy(rule, sample))?.id ?? scoredByHints(sample);
  const upgrade = UPGRADES.find(
    ({ from, when }) => from === found && when.test(sample.code)
  );
  return upgrade?.to ?? found;
}

/**
 * The language of a file, from the surest sign to the weakest: its name, its
 * `#!` line, then its text.
 */
export function recognizeLanguage(name: string, code: string): string | null {
  return languageFromPath(name) ?? detectLanguage(code);
}
