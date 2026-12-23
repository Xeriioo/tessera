/**
 * The languages a note can be marked as, shared by every client that makes or
 * shows one, so a web page's code block, the site's code tab and the command
 * line agree on names.
 *
 * Adding a language:
 *
 * 1. `languages.json`: its name, its extensions, the files known by name. The
 *    site's select, the extension and `tess` (which embeds the file) follow.
 * 2. `rules.json`: guessing it from the text, if it can be told apart, with a
 *    text to recognise in `examples.json`
 * 3. `GRAMMARS` in apps/web `lib/shiki.ts`: highlighting on the share page
 * 4. `extension_of` in apps/server `api/language.rs`: what a note is saved as,
 *    and its colours on a link's card
 *
 * A test fails for each of them that is missing.
 */
export {
  languageFromClassName,
  languageFromPath,
  normalizeLanguage,
} from "./aliases";
export { detectLanguage, recognizeLanguage } from "./detect";
export { LANGUAGE_LABELS, languageExtension, languageLabel } from "./labels";
