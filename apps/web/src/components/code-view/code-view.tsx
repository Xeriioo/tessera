import { cn } from "@tessera/ui/lib/utils";
import {
  memo,
  useEffect,
  useEffectEvent,
  useMemo,
  useRef,
  useState,
} from "react";
import { flushSync } from "react-dom";

import { diffMarks } from "@/lib/diff-lines";
import type { DiffMark } from "@/lib/diff-lines";
import { CHUNK_LINES } from "@/lib/highlight";
import { spanning } from "@/lib/line-link";
import type { LineRange } from "@/lib/line-link";
import type { Token } from "@/lib/shiki";
import * as m from "@/paraglide/messages";

import "./code-view.css";
import { ColouredLine } from "./coloured-line";
import { useHighlight } from "./use-highlight";

/** How far from the screen lines are drawn, for a fast scroll not to outrun them. */
const AHEAD = "800px 0px";

/**
 * Code with numbered lines, one or several of which can be pointed at.
 *
 * Lines are drawn by chunks as they come near the screen; before that a chunk
 * is its bare text, which takes the same room and can be searched. The colours
 * arrive later, on their own.
 */
export function CodeView({
  className,
  code,
  language,
  lines: linked,
  onLines,
  target,
  wrap,
  ...props
}: Omit<React.ComponentProps<"div">, "ref"> & {
  code: string;
  language: string;
  lines: LineRange | null;
  onLines: (lines: LineRange | null) => void;
  /** The lines the address points at when it is opened, to scroll there. */
  target?: LineRange | null;
  wrap: boolean;
}) {
  const listRef = useRef<HTMLDivElement>(null);
  const lines = useMemo(() => linesOf(code), [code]);
  const marks = useMemo(
    () => (language === "diff" ? diffMarks(lines) : null),
    [language, lines]
  );
  const text = useMemo(() => lines.join("\n"), [lines]);
  const columns = useMemo(() => widest(lines), [lines]);
  const colours = useHighlight(text, language);
  const count = Math.ceil(lines.length / CHUNK_LINES);
  const [drawn, setDrawn] = useState<ReadonlySet<number>>(() => new Set([0]));
  /** The one number reached with Tab; arrows go to the others. */
  const [cursor, setCursor] = useState(linked?.from ?? 1);
  /** Where a range starts, for Shift to end it elsewhere. */
  const [anchor, setAnchor] = useState(cursor);

  useEffect(() => {
    const list = listRef.current;
    if (!list) {
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        const near = entries
          .filter((entry) => entry.isIntersecting)
          .map(({ target: chunk }) => [...list.children].indexOf(chunk));
        setDrawn((last) => withAll(last, near));
      },
      { root: list.parentElement, rootMargin: AHEAD }
    );
    for (let chunk = 0; chunk < count; chunk += 1) {
      const element = list.children.item(chunk);
      if (element) {
        observer.observe(element);
      }
    }
    return () => observer.disconnect();
  }, [count]);

  /** The number of a line, drawn if it was not. */
  const numberOf = (line: number) => {
    // oxlint-disable-next-line react/no-flush-sync -- it has to exist to be scrolled to or focused
    flushSync(() => setDrawn((last) => withAll(last, [chunkOf(line)])));
    return listRef.current?.querySelector<HTMLElement>(
      `button[data-line="${line}"]`
    );
  };

  const show = useEffectEvent((line: number) =>
    numberOf(line)?.scrollIntoView({ block: "center", inline: "nearest" })
  );
  useEffect(() => {
    if (target) {
      // After the render under way, which cannot be flushed from inside
      queueMicrotask(() => show(target.from));
    }
  }, [target]);

  const point = (line: number, extend: boolean) => {
    setCursor(line);
    if (extend) {
      onLines(spanning(anchor, line));
      return;
    }
    setAnchor(line);
    const again = linked?.from === line && linked.to === line;
    onLines(again ? null : { from: line, to: line });
  };

  const handleClick = (event: React.MouseEvent) => {
    const line = lineAt(event.target);
    if (line) {
      point(line, event.shiftKey);
    }
  };

  const handleKeyDown = (event: React.KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    const line = lineAt(event.target);
    if (!(step && line)) {
      return;
    }
    event.preventDefault();
    const next = Math.min(lines.length, Math.max(1, line + step));
    if (event.shiftKey) {
      point(next, true);
    } else {
      setCursor(next);
    }
    numberOf(next)?.focus();
  };

  return (
    <div className={cn("code-view overflow-auto", className)} {...props}>
      {/* oxlint-disable-next-line jsx-a11y/no-static-element-interactions, jsx-a11y/click-events-have-key-events -- the numbers inside are buttons; this listens for thousands of them at once */}
      <div
        className="code-lines"
        data-wrap={wrap || undefined}
        onClick={handleClick}
        onKeyDown={handleKeyDown}
        ref={listRef}
        style={
          {
            "--code-columns": columns,
            "--code-digits": String(lines.length).length,
          } as React.CSSProperties
        }
      >
        {Array.from({ length: count }, (_, chunk) => {
          const first = chunk * CHUNK_LINES + 1;
          const within = clipped(linked, first);
          return (
            <Chunk
              cursor={chunkOf(cursor) === chunk ? cursor : null}
              drawn={drawn.has(chunk)}
              first={first}
              from={within?.from}
              // oxlint-disable-next-line react/no-array-index-key -- chunks never move
              key={chunk}
              lines={lines}
              marks={marks}
              to={within?.to}
              tokens={colours[chunk]}
            />
          );
        })}
      </div>
    </div>
  );
}

interface ChunkProps {
  cursor: number | null;
  drawn: boolean;
  /** Its first line, counted from 1. */
  first: number;
  /** The lines of this chunk that are pointed at. */
  from?: number;
  to?: number;
  /** Of the whole text. */
  lines: readonly string[];
  marks: readonly DiffMark[] | null;
  tokens?: Token[][];
}

/** Only drawn again when something in it changes, not at every line chosen. */
const Chunk = memo(DrawnChunk);

function DrawnChunk({
  cursor,
  drawn,
  first,
  from = 0,
  lines,
  marks,
  to = 0,
  tokens,
}: ChunkProps) {
  const own = lines.slice(first - 1, first - 1 + CHUNK_LINES);
  const size = { "--code-chunk-lines": own.length } as React.CSSProperties;
  if (!drawn) {
    // The last line break is not drawn, and an empty last line needs its own
    return (
      <div
        className="code-chunk code-chunk-plain"
        style={size}
      >{`${own.join("\n")}\n`}</div>
    );
  }
  return (
    <div className="code-chunk" style={size}>
      {own.map((text, index) => {
        const line = first + index;
        return (
          <div
            className="code-line"
            data-linked={(line >= from && line <= to) || undefined}
            data-mark={marks?.[line - 1] ?? undefined}
            key={line}
          >
            <button
              aria-label={m.code_line({ line })}
              className="code-number"
              data-line={line}
              tabIndex={line === cursor ? 0 : -1}
              type="button"
            />
            <span className="code-line-text">
              <ColouredLine text={text} tokens={tokens?.[index]} />
              {"\n"}
            </span>
          </div>
        );
      })}
    </div>
  );
}

function widest(lines: readonly string[]): number {
  let most = 0;
  for (const line of lines) {
    most = Math.max(most, columnsOf(line));
  }
  return most;
}

/** At most this many columns: a tab takes four, and what is not ASCII two. */
function columnsOf(line: string): number {
  // oxlint-disable-next-line no-control-regex -- the whole of ASCII but tabs
  const wide = line.replaceAll(/[\u0000-\u0008\u000A-\u007F]+/gu, "");
  const tabs = wide.split("\t").length - 1;
  return line.length + wide.length + tabs * 2;
}

function withAll(
  chunks: ReadonlySet<number>,
  more: number[]
): ReadonlySet<number> {
  return more.every((chunk) => chunks.has(chunk))
    ? chunks
    : new Set([...chunks, ...more]);
}

function chunkOf(line: number): number {
  return Math.floor((line - 1) / CHUNK_LINES);
}

/** The part of `range` in the chunk starting at `first`. */
function clipped(range: LineRange | null, first: number): LineRange | null {
  const last = first + CHUNK_LINES - 1;
  if (!range || range.to < first || range.from > last) {
    return null;
  }
  return { from: Math.max(range.from, first), to: Math.min(range.to, last) };
}

function lineAt(target: EventTarget): number | null {
  const number =
    target instanceof Element
      ? target.closest<HTMLElement>("button[data-line]")
      : null;
  return number ? Number(number.dataset.line) : null;
}

/** A final line break ends the last line rather than starting another. */
export function linesOf(code: string): string[] {
  const lines = code.replaceAll("\r\n", "\n").split("\n");
  if (lines.length > 1 && lines.at(-1) === "") {
    lines.pop();
  }
  return lines;
}
