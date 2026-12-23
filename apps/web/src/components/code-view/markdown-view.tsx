import { languageFromClassName } from "@tessera/upload/languages";
import Markdown from "react-markdown";
import type { Components, ExtraProps } from "react-markdown";
import remarkGfm from "remark-gfm";

import "./code-view.css";
import "./markdown-view.css";
import { ColouredLine } from "./coloured-line";
import { useHighlight } from "./use-highlight";

const PLUGINS = [remarkGfm];

/**
 * Someone else's Markdown, as React elements. Its HTML is dropped, so none of
 * it runs, and its pictures are named rather than loaded: fetching one would
 * tell its host who is reading, on a share the server itself may not read.
 */
const COMPONENTS: Components = {
  a: ({ children, href }) =>
    // A relative link has nowhere to go, and `#section` would take the place
    // of an encrypted share's key in the address
    href && /^(?:https?|mailto):/iu.test(href) ? (
      <a href={href} rel="noreferrer noopener nofollow" target="_blank">
        {children}
      </a>
    ) : (
      children
    ),
  img: ({ alt }) =>
    alt ? <span className="text-muted-foreground">[{alt}]</span> : null,
  pre: Fence,
};

export function MarkdownView({ code }: { code: string }) {
  return (
    <div className="markdown-view">
      <Markdown components={COMPONENTS} remarkPlugins={PLUGINS} skipHtml>
        {code}
      </Markdown>
    </div>
  );
}

/** A code block, coloured when it says what it is. */
function Fence({ children, node }: React.ComponentProps<"pre"> & ExtraProps) {
  const [block] = node?.children ?? [];
  const [content] = block?.type === "element" ? block.children : [];
  if (block?.type !== "element" || content?.type !== "text") {
    return <pre className="code-view bg-panel">{children}</pre>;
  }
  const { className } = block.properties;
  const name = Array.isArray(className) ? className.join(" ") : "";
  return (
    <CodeBlock
      code={content.value.replace(/\n$/u, "")}
      language={languageFromClassName(name) ?? "plaintext"}
    />
  );
}

function CodeBlock({ code, language }: { code: string; language: string }) {
  const colours = useHighlight(code, language).flat();
  return (
    <pre className="code-view bg-panel">
      <code>
        {code.split("\n").map((text, index) => (
          // oxlint-disable-next-line react/no-array-index-key -- lines never move
          <span key={index}>
            <ColouredLine text={text} tokens={colours[index]} />
            {"\n"}
          </span>
        ))}
      </code>
    </pre>
  );
}
