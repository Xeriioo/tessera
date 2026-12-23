import { Check, Copy } from "lucide-react";
import { useEffect, useState } from "react";

import { PanelButton } from "@/components/panel-button";
import { copyText } from "@/lib/copy-text";
import * as m from "@/paraglide/messages";

const COPIED_MS = 2000;

export function CopyButton({
  text,
}: {
  /** Null while the text loads: the button keeps its place, so nothing moves when it arrives. */
  text: string | null;
}) {
  const { copied, copy } = useCopy();
  return (
    <PanelButton
      disabled={text === null}
      icon={copied ? <Check /> : <Copy />}
      label={copied ? m.share_copied() : m.share_copy()}
      onClick={() => text !== null && copy(text)}
    />
  );
}

/** Copies, and says so for a moment. */
export function useCopy() {
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!copied) {
      return;
    }
    const timer = setTimeout(() => setCopied(false), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copied]);

  const copy = async (text: string) => {
    if (await copyText(text)) {
      setCopied(true);
    }
  };
  return { copied, copy };
}
