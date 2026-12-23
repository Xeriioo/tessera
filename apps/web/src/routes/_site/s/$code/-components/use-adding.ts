import { useQueryClient } from "@tanstack/react-query";
import type { FileEntry } from "@tessera/upload";
import { useEffect, useRef, useState } from "react";

import { useCapabilities } from "@/hooks/use-capabilities";
import { thumbnailOf } from "@/lib/thumbnail";
import { uploader } from "@/lib/uploader";
import { rememberName } from "@/routes/_site/-components/sender-name";
import { useSubmit } from "@/routes/_site/-components/use-submit";

/** How long the button says the files are there before it asks for more. */
const ADDED_MS = 2500;

interface Sending {
  files: FileEntry[];
  /** The file whose place it takes. */
  replaces?: string;
  senderName?: string;
}

/** Files on their way to a share that exists. What has landed is not sent again by a retry. */
export function useAdding(code: string, password?: string) {
  const queryClient = useQueryClient();
  const { data: capabilities } = useCapabilities();
  const { cancel, progress, reset, start, status } = useSubmit();
  const [sending, setSending] = useState<Sending>({ files: [] });
  const [failure, setFailure] = useState<{ at: number; reason: string } | null>(
    null
  );
  const landed = useRef(0);

  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: ["share", code] });

  const send = (next: Sending) => {
    landed.current = 0;
    setSending(next);
    setFailure(null);
    start(
      async (onProgress, signal) => {
        try {
          await uploader.addFiles(code, next.files, {
            onAdded: () => {
              landed.current += 1;
            },
            onProgress,
            password,
            replaces: next.replaces,
            senderName: next.senderName,
            signal,
            stripMetadata: capabilities?.strip_metadata,
            thumbnail: thumbnailOf,
          });
        } finally {
          // A cancelled one may have left some behind too
          if (landed.current > 0) {
            await refresh();
          }
        }
        return null;
      },
      (reason, at) => setFailure({ at, reason })
    );
  };

  const added = status === "done";
  useEffect(() => {
    if (!added) {
      return;
    }
    const timer = setTimeout(reset, ADDED_MS);
    return () => clearTimeout(timer);
    // oxlint-disable-next-line react/exhaustive-deps -- `reset` is new on every render and always does the same
  }, [added]);

  return {
    added,
    cancel,
    discard: () => setFailure(null),
    failure,
    files: sending.files,
    /** Nothing is on its way, and nothing waits to be tried again. */
    free: status !== "uploading" && !failure,
    progress: failure?.at ?? progress,
    refresh,
    replace: (file: string, entry: FileEntry) => {
      reset();
      send({ files: [entry], replaces: file });
    },
    retry: () => {
      const left = sending.files.slice(landed.current);
      send({ ...sending, files: left });
    },
    send: (files: FileEntry[], name?: string) => {
      send({
        files,
        senderName: name === undefined ? undefined : rememberName(name),
      });
    },
    uploading: status === "uploading",
  };
}

export type Adding = ReturnType<typeof useAdding>;
