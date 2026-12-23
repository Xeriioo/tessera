import { useEffect, useState } from "react";

import { highlight } from "@/lib/highlight";
import type { Token } from "@/lib/shiki";

/** A text's coloured lines, by chunks. A chunk is missing until it is ready. */
export type ColouredChunks = readonly (Token[][] | undefined)[];

const NONE: ColouredChunks = [];

export function useHighlight(code: string, language: string): ColouredChunks {
  const [held, setHeld] = useState({ chunks: NONE, code, language });

  useEffect(() => {
    const chunks: Token[][][] = [];
    let frame = 0;
    // They come faster than the screen is drawn, so once per frame
    const show = () => {
      frame = 0;
      setHeld({ chunks: [...chunks], code, language });
    };
    const cancel = highlight(code, language, (chunk, lines) => {
      chunks[chunk] = lines;
      frame ||= requestAnimationFrame(show);
    });
    return () => {
      cancel();
      cancelAnimationFrame(frame);
    };
  }, [code, language]);

  return held.code === code && held.language === language ? held.chunks : NONE;
}
