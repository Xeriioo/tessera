import { recognizeLanguage } from "@tessera/upload/languages";
import { useEffect, useState } from "react";

import { decodeText } from "@/lib/decode-text";

/** A larger text is handed over rather than shown. */
export const MAX_TEXT_BYTES = 1_000_000;

export interface ReadyText {
  status: "ready";
  code: string;
  language: string;
}

export type TextContent =
  | { status: "loading" }
  | { status: "too-large" }
  /** The file is not text, whatever its name says. */
  | { status: "binary" }
  | { status: "error" }
  | ReadyText;

const LOADING: TextContent = { status: "loading" };

/**
 * Fetches a text and tells its language. Held by the ticket rather than the
 * preview, since the stub's Copy button needs the text as well.
 */
export function useTextContent({
  language,
  name,
  sizeBytes,
  url,
}: {
  /** What its author said it is. Without that, its name and text tell. */
  language?: string | null;
  name?: string | null;
  sizeBytes?: number | null;
  /** Unset until there is a ticket to fetch with. */
  url?: string;
}): TextContent {
  const tooLarge = (sizeBytes ?? 0) > MAX_TEXT_BYTES;
  const [held, setHeld] = useState({ content: LOADING, url });

  useEffect(() => {
    if (tooLarge || !url) {
      return;
    }
    const controller = new AbortController();
    (async () => {
      let content: TextContent;
      try {
        content = await readText(url, controller.signal);
      } catch {
        content = { status: "error" };
      }
      if (!controller.signal.aborted) {
        setHeld({ content, url });
      }
    })();
    return () => controller.abort();
  }, [url, tooLarge]);

  if (tooLarge) {
    return { status: "too-large" };
  }
  const content = held.url === url ? held.content : LOADING;
  return content.status === "ready"
    ? {
        ...content,
        language:
          language ||
          recognizeLanguage(name ?? "", content.code) ||
          "plaintext",
      }
    : content;
}

async function readText(
  url: string,
  signal: AbortSignal
): Promise<TextContent> {
  const response = await fetch(url, { signal });
  if (!response.ok) {
    throw new Error(response.statusText);
  }
  const code = decodeText(new Uint8Array(await response.arrayBuffer()));
  return code === null
    ? { status: "binary" }
    : { code, language: "plaintext", status: "ready" };
}
