import {
  IconLink,
  IconTextWrap,
  IconCheck,
  IconCopy,
} from "@tabler/icons-react";
import { Button } from "@tessera/ui/components/button";
import {
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@tessera/ui/components/tabs";
import { Toggle } from "@tessera/ui/components/toggle";
import { cn } from "@tessera/ui/lib/utils";
import { Suspense, lazy, useState } from "react";

import { CodeView, linesOf } from "@/components/code-view/code-view";
import type { LinkedLines } from "@/components/code-view/use-line-link";
import { MermaidDiagram } from "@/components/mermaid/mermaid-diagram";
import { SvgImage } from "@/components/svg-image";
import type { LineRange } from "@/lib/line-link";
import * as m from "@/paraglide/messages";

import { useCopy } from "./copy-button";
import { PreviewPlaceholder } from "./file-previews/preview-placeholder";
import { useScrollFade } from "./use-scroll-fade";
import type { ReadyText, TextContent } from "./use-text-content";

const MarkdownView = lazy(async () => {
  const view = await import("@/components/code-view/markdown-view");
  return { default: view.MarkdownView };
});

/** Languages that can be rendered: shown rendered by default, with a toggle back to the source. */
const RENDERABLE = new Set(["markdown", "mermaid", "svg"]);
/** A longer document is laid out all at once, which a phone feels. */
const MAX_RENDERED_CHARS = 200_000;
/** Tabs, runs of spaces and box drawing only line up in a fixed-width font. */
const ALIGNED = /\t| {3}|[\u2500-\u257F]/u;
/** Leaves room for the name above and the buttons below. */
const ON_PAGE = "max-h-[max(52svh,calc(100svh-25rem))]";

/** The text, edge to edge under the ticket's heading. */
export function TextPreview({
  content,
  errorMessage,
  link,
}: {
  content: TextContent;
  errorMessage?: string;
  link: LinkedLines;
}) {
  if (content.status === "loading") {
    return (
      <div className="border-t [&>div]:border-b-0">
        <PreviewPlaceholder />
      </div>
    );
  }
  if (content.status !== "ready") {
    return (
      <p className="border-t px-4 py-6 text-muted-foreground text-sm sm:px-5">
        {content.status === "too-large"
          ? m.share_preview_too_large()
          : (errorMessage ?? m.share_preview_failed())}
      </p>
    );
  }
  return (
    <div className="border-t">
      <TextReader content={content} link={link} />
    </div>
  );
}

/** Reads like a letter: sentences, and nothing to line up or to point at. */
function isProse({ code, language }: ReadyText): boolean {
  return language === "plaintext" && !ALIGNED.test(code);
}

/** A text and the few things to do with it, on the page or over it. */
export function TextReader({
  content,
  fill = false,
  link,
}: {
  content: ReadyText;
  /** Takes the whole height it is given, and brings its own Copy. */
  fill?: boolean;
  link: LinkedLines;
}) {
  const { code, language } = content;
  const { fade, props } = useScrollFade();
  const [wrap, setWrap] = useState(false);
  const renderable =
    RENDERABLE.has(language) && code.length <= MAX_RENDERED_CHARS;
  const [pane, setPane] = useState<"rendered" | "source">(
    renderable && !link.lines ? "rendered" : "source"
  );
  const room = fill ? "min-h-0 flex-1" : ON_PAGE;

  if (isProse(content) && !link.lines) {
    return (
      <div
        className={cn(
          "overflow-auto whitespace-pre-wrap px-4 py-5 text-base leading-relaxed wrap-anywhere sm:px-5",
          fill ? "size-full" : ON_PAGE,
          fade
        )}
        {...props}
      >
        {code}
      </div>
    );
  }

  const source = (
    <CodeView
      className={cn("bg-panel", room, fade)}
      code={code}
      language={language}
      lines={link.lines}
      onLines={link.onLines}
      target={link.target}
      wrap={wrap}
      {...props}
    />
  );
  return (
    <Tabs
      className={cn("gap-0", fill && "size-full")}
      onValueChange={(value) =>
        setPane(value === "rendered" ? "rendered" : "source")
      }
      value={pane}
    >
      <div className="flex h-11 shrink-0 items-center gap-1 border-b pr-2.5 pl-4 sm:pl-5">
        {renderable && (
          <TabsList className="-ml-1.5 mr-2">
            <TabsTrigger className="px-2.5" value="rendered">
              {m.code_tab_preview()}
            </TabsTrigger>
            <TabsTrigger className="px-2.5" value="source">
              {m.code_tab_edit()}
            </TabsTrigger>
          </TabsList>
        )}
        {pane === "source" && <LineStatus code={code} lines={link.lines} />}
        <div className="ml-auto flex items-center gap-1">
          {pane === "source" && (
            <Toggle
              aria-label={m.code_wrap()}
              className="size-8 text-muted-foreground aria-pressed:text-foreground pointer-coarse:size-9"
              onPressedChange={setWrap}
              pressed={wrap}
              title={m.code_wrap()}
            >
              <IconTextWrap />
            </Toggle>
          )}
          {fill && (
            <CopyIcon
              icon={<IconCopy />}
              label={m.share_copy()}
              text={() => code}
            />
          )}
        </div>
      </div>
      {renderable ? (
        <>
          <TabsContent
            className={cn(fill && "flex min-h-0 flex-col")}
            value="rendered"
          >
            <Rendered className={room} content={content} />
          </TabsContent>
          <TabsContent
            className={cn(fill && "flex min-h-0 flex-col")}
            value="source"
          >
            {source}
          </TabsContent>
        </>
      ) : (
        source
      )}
    </Tabs>
  );
}

/** How long the text is or, once lines are chosen, which, with their link. */
function LineStatus({
  code,
  lines,
}: {
  code: string;
  lines: LineRange | null;
}) {
  const count = linesOf(code).length;
  if (!lines) {
    return (
      <p className="text-muted-foreground text-sm tabular-nums">
        {count === 1 ? m.code_one_line() : m.code_line_count({ count })}
      </p>
    );
  }
  const { from, to } = lines;
  return (
    <>
      <p className="text-sm tabular-nums">
        {from === to ? m.code_line({ line: from }) : m.code_lines({ from, to })}
      </p>
      <CopyIcon
        icon={<IconLink />}
        label={m.code_copy_link()}
        text={() => window.location.href}
      />
    </>
  );
}

function CopyIcon({
  icon,
  label,
  text,
}: {
  icon: React.ReactNode;
  label: string;
  text: () => string;
}) {
  const { copied, copy } = useCopy();
  return (
    <Button
      aria-label={copied ? m.share_copied() : label}
      className="size-8 text-muted-foreground pointer-coarse:size-9"
      onClick={() => copy(text())}
      size="icon"
      title={label}
      type="button"
      variant="ghost"
    >
      {copied ? <IconCheck /> : icon}
    </Button>
  );
}

function Rendered({
  className,
  content: { code, language },
}: {
  className: string;
  content: ReadyText;
}) {
  const { fade, props } = useScrollFade();
  if (language === "markdown") {
    return (
      <div
        className={cn("overflow-auto px-4 py-5 sm:px-5", className, fade)}
        {...props}
      >
        <Suspense fallback={<PreviewPlaceholder />}>
          <MarkdownView code={code} />
        </Suspense>
      </div>
    );
  }
  if (language === "svg") {
    // Always through SvgImage (blob + <img>), never into the DOM: scripts in an SVG would run.
    return (
      <SvgImage
        alt={m.code_tab_preview()}
        className="h-64 rounded-none border-0 bg-panel p-6 sm:h-[min(24rem,52svh)]"
        source={code}
      />
    );
  }
  return (
    <MermaidDiagram
      className="h-[min(24rem,52svh)] [&_.rounded-md]:rounded-none [&_.rounded-md]:border-0"
      code={code}
      title={m.mermaid_diagram()}
    />
  );
}
