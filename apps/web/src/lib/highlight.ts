import type { HighlightReply, HighlightRequest } from "./highlight-worker";
import type { Token } from "./shiki";

/** Lines coloured, and shown, at a time. */
export const CHUNK_LINES = 50;

type OnChunk = (chunk: number, lines: Token[][]) => void;

/**
 * Some grammars take seconds on some files. What has no colours by then stays
 * plain, and the processor is given back.
 */
const BUDGET_MS = 10_000;

let worker: Worker | null = null;
let nextId = 0;
const waiting = new Map<number, OnChunk>();
let watchdog: ReturnType<typeof setTimeout> | undefined;

/**
 * Colours `code` away from the page's own thread, which stays free to scroll
 * whatever the file, and hands it over by chunks of `CHUNK_LINES` lines.
 * Returns what gives up on it.
 */
export function highlight(
  code: string,
  language: string,
  onChunk: OnChunk
): () => void {
  worker ??= start();
  const id = nextId;
  nextId += 1;
  waiting.set(id, onChunk);
  watch();
  const request: HighlightRequest = {
    chunkLines: CHUNK_LINES,
    code,
    id,
    language,
  };
  // oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker's postMessage takes no origin
  worker.postMessage(request);
  return () => settle(id);
}

function start(): Worker {
  const started = new Worker(new URL("highlight-worker.ts", import.meta.url), {
    type: "module",
  });
  started.addEventListener(
    "message",
    ({ data }: MessageEvent<HighlightReply>) => {
      if ("done" in data) {
        settle(data.id);
      } else {
        waiting.get(data.id)?.(data.chunk, data.lines);
      }
    }
  );
  // Its script did not load. The text is readable without it.
  started.addEventListener("error", stop);
  return started;
}

/** Nobody waits for `id` any more. Without anyone else, the worker goes too. */
function settle(id: number) {
  if (!waiting.delete(id)) {
    return;
  }
  if (waiting.size === 0) {
    stop();
  } else {
    watch();
  }
}

function watch() {
  clearTimeout(watchdog);
  watchdog = setTimeout(stop, BUDGET_MS);
}

function stop() {
  clearTimeout(watchdog);
  worker?.terminate();
  worker = null;
  waiting.clear();
}
