import { useEffect, useEffectEvent, useState } from "react";

import { linesIn, withLines } from "@/lib/line-link";
import type { LineRange } from "@/lib/line-link";

export interface LinkedLines {
  lines: LineRange | null;
  onLines: (lines: LineRange | null) => void;
  /** Where the address led, unlike `lines` that were chosen here since. */
  target: LineRange | null;
}

/**
 * The lines the page's address points at, kept there as they are chosen: the
 * address bar is the link to send.
 */
export function useLineLink({
  file,
  keyInFragment = false,
}: {
  /** Which file, counted from 1, in a share of several. */
  file?: number;
  /** An end-to-end encrypted share holds its key there. */
  keyInFragment?: boolean;
} = {}): LinkedLines {
  const read = () => {
    const link = linesIn(window.location.href, keyInFragment);
    return link && link.file === file ? link.lines : null;
  };
  const [target, setTarget] = useState(read);
  const [lines, setLines] = useState(target);

  const follow = useEffectEvent(() => {
    const next = read();
    setTarget(next);
    setLines(next);
  });
  useEffect(() => {
    const handler = () => follow();
    window.addEventListener("hashchange", handler);
    return () => window.removeEventListener("hashchange", handler);
  }, []);

  return {
    lines,
    onLines: (next) => {
      window.history.replaceState(
        window.history.state,
        "",
        withLines(
          window.location.href,
          next && { file, lines: next },
          keyInFragment
        )
      );
      setLines(next);
    },
    target,
  };
}
