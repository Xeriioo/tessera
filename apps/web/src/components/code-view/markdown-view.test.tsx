import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vite-plus/test";

import { MarkdownView } from "./markdown-view";

const html = (code: string) =>
  renderToStaticMarkup(<MarkdownView code={code} />);

describe("MarkdownView", () => {
  it("renders headings, tables and code", () => {
    const page = html(
      "# Title\n\n| a |\n| - |\n| 1 |\n\n```rs\nlet a = 1;\n```\n"
    );
    expect(page).toContain("<h1>Title</h1>");
    expect(page).toContain("<td>1</td>");
    expect(page).toContain("let a = 1;");
  });

  it("drops HTML instead of running it", () => {
    const page = html(
      'before <script>alert(1)</script>\n\n<img src=x onerror="alert(1)">\n\n<iframe src="https://evil.test"></iframe>'
    );
    expect(page).toContain("before");
    expect(page).not.toMatch(/<(?:script|img|iframe)|onerror/u);
  });

  it("names pictures without fetching them", () => {
    const page = html("![a badge](https://tracker.test/pixel.png)");
    expect(page).toContain("[a badge]");
    expect(page).not.toContain("tracker.test");
  });

  it("only links to other sites, and tells them nothing", () => {
    const page = html(
      "[out](https://a.test) [in](#install) [rel](docs/x.md) [bad](javascript:alert(1))"
    );
    expect(page.match(/<a /gu)).toHaveLength(1);
    expect(page).toContain('rel="noreferrer noopener nofollow"');
    expect(page).not.toMatch(/javascript:|#install|docs\/x/u);
  });
});
