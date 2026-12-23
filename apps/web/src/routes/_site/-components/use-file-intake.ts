import type { FileEntry } from "@tessera/upload";
import { useEffect, useEffectEvent, useState } from "react";

import { entriesFromDataTransfer } from "./file-picker";
import { heldFiles, pastedEntries } from "./held-files";
import type { HeldFiles } from "./held-files";

/**
 * Takes files dropped anywhere on the page, or pasted. While `enabled` is
 * false a drop is still caught if `guarded`: the browser would leave the page
 * to open the file, and an upload under way would go with it.
 *
 * Returns what is held over the page, or `null`.
 */
export function useFileIntake({
  enabled,
  guarded,
  onFiles,
}: {
  enabled: boolean;
  guarded: boolean;
  onFiles: (entries: FileEntry[]) => void;
}): HeldFiles | null {
  const [held, setHeld] = useState<HeldFiles | null>(null);

  const receive = useEffectEvent((entries: FileEntry[]) => {
    if (entries.length > 0) {
      onFiles(entries);
    }
  });

  useEffect(() => {
    if (!(enabled || guarded)) {
      return;
    }
    // Enter and leave fire for every element crossed, so count them
    let depth = 0;
    const stop = () => {
      depth = 0;
      setHeld(null);
    };
    const enter = (event: DragEvent) => {
      const files = heldFiles(event.dataTransfer);
      if (!files) {
        return;
      }
      depth += 1;
      if (enabled && depth === 1) {
        setHeld(files);
      }
    };
    const leave = () => {
      depth -= 1;
      if (depth <= 0) {
        stop();
      }
    };
    const over = (event: DragEvent) => {
      if (heldFiles(event.dataTransfer)) {
        // Without this the browser opens the file instead of dropping it
        event.preventDefault();
      }
    };
    const drop = async (event: DragEvent) => {
      const { dataTransfer } = event;
      stop();
      if (!(dataTransfer && heldFiles(dataTransfer))) {
        return;
      }
      event.preventDefault();
      if (enabled) {
        receive(await entriesFromDataTransfer(dataTransfer));
      }
    };
    const paste = (event: ClipboardEvent) => {
      const entries = pastedEntries(event.clipboardData, new Date());
      if (enabled && !event.defaultPrevented && entries.length > 0) {
        event.preventDefault();
        receive(entries);
      }
    };

    window.addEventListener("dragenter", enter);
    window.addEventListener("dragleave", leave);
    window.addEventListener("dragover", over);
    window.addEventListener("drop", drop);
    window.addEventListener("paste", paste);
    return () => {
      stop();
      window.removeEventListener("dragenter", enter);
      window.removeEventListener("dragleave", leave);
      window.removeEventListener("dragover", over);
      window.removeEventListener("drop", drop);
      window.removeEventListener("paste", paste);
    };
  }, [enabled, guarded]);

  return held;
}
