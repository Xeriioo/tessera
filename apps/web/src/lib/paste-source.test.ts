import { describe, expect, it } from "vite-plus/test";

import { pastedLanguage } from "./paste-source";

function clipboard(entries: Record<string, string>) {
  return {
    getData: (type: string) => entries[type] ?? "",
  } as unknown as DataTransfer;
}

describe("pastedLanguage", () => {
  it("reads the language VS Code writes", () => {
    const data = clipboard({
      "text/plain": "const a = 1;",
      "vscode-editor-data": JSON.stringify({
        mode: "typescriptreact",
        version: 1,
      }),
    });
    expect(pastedLanguage(data)).toBe("tsx");
  });

  it("ignores malformed VS Code metadata", () => {
    const data = clipboard({ "vscode-editor-data": "{not json" });
    expect(pastedLanguage(data)).toBeNull();
  });

  it("reads the language class from a web code block", () => {
    const data = clipboard({
      "text/html":
        '<pre><code class="hljs language-python">print(1)</code></pre>',
    });
    expect(pastedLanguage(data)).toBe("python");
  });

  it("returns null for languages the menu does not have", () => {
    const data = clipboard({
      "vscode-editor-data": JSON.stringify({ mode: "haskell" }),
    });
    expect(pastedLanguage(data)).toBeNull();
  });

  it("says nothing of plain text", () => {
    expect(pastedLanguage(clipboard({ "text/plain": "hi" }))).toBeNull();
  });
});
