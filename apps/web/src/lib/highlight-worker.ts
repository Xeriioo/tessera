import { highlighterFor } from "./shiki";
import type { Token } from "./shiki";

export interface HighlightRequest {
  /** Lines to colour, and hand over, at a time. */
  chunkLines: number;
  code: string;
  id: number;
  language: string;
}

/** One chunk of a request's lines, or word that there is no more to come. */
export type HighlightReply =
  | { chunk: number; id: number; lines: Token[][] }
  | { done: true; id: number };

const reply = (message: HighlightReply) =>
  // oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker's postMessage takes no origin
  self.postMessage(message);

self.addEventListener(
  "message",
  async ({ data }: MessageEvent<HighlightRequest>) => {
    const { chunkLines, code, id, language } = data;
    const highlight = await highlighterFor(language);
    if (highlight) {
      const lines = code.split("\n");
      let state: Parameters<typeof highlight>[1];
      for (let at = 0; at < lines.length; at += chunkLines) {
        const text = lines.slice(at, at + chunkLines).join("\n");
        const coloured = highlight(text, state);
        ({ state } = coloured);
        reply({ chunk: at / chunkLines, id, lines: coloured.lines });
      }
    }
    reply({ done: true, id });
  }
);
