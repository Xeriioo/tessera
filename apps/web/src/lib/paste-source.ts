import {
  languageFromClassName,
  normalizeLanguage,
} from "@tessera/upload/languages";

/**
 * JSON that VS Code and its forks (Cursor, Windsurf, VSCodium, github.dev and
 * other Monaco editors) write beside the text
 * (src/vs/editor/browser/controller/editContext/clipboardUtils.ts).
 */
const VSCODE_MIME = "vscode-editor-data";

/** Every `class` attribute in copied HTML, for the code block's language. */
const CLASS_ATTRIBUTE = /\bclass="(?<value>[^"]*)"/gu;

/**
 * The language the clipboard says its text is in: from the editor it was
 * copied in, or a web page's code block (GitHub, or pages rendered by Prism or
 * highlight.js). `null` leaves it to detectLanguage.
 */
export function pastedLanguage(data: DataTransfer): string | null {
  return (
    readVscodeLanguage(data.getData(VSCODE_MIME)) ??
    languageInHtml(data.getData("text/html"))
  );
}

/** The first code-block class in `html` that names a language we know. */
function languageInHtml(html: string): string | null {
  for (const match of html.matchAll(CLASS_ATTRIBUTE)) {
    const language = languageFromClassName(match.groups?.value ?? "");
    if (language) {
      return language;
    }
  }
  return null;
}

function readVscodeLanguage(raw: string): string | null {
  try {
    const { mode } = JSON.parse(raw) as { mode?: unknown };
    return typeof mode === "string" ? normalizeLanguage(mode) : null;
  } catch {
    // Not from VS Code. The format is internal to it as well, so it may break.
    return null;
  }
}
