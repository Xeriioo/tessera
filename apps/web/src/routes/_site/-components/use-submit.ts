import { toast } from "@tessera/ui/components/toast";
import type { UploadResultData } from "@tessera/upload";
import { useRef, useState } from "react";

import { apiErrorMessage } from "@/lib/api-error";
import * as m from "@/paraglide/messages";

export type SubmitStatus = "idle" | "uploading" | "done";

/**
 * Owns the submit interaction shared by every upload tab: `run` calls the API
 * and reports progress, and `result` is set once it finishes.
 *
 * States: idle -> (start) -> uploading -> done -> (reset) -> idle
 *         uploading -> (cancel) -> idle
 *         uploading -> (failure) -> idle, with a toast unless the caller shows it
 */
export function useSubmit() {
  const [status, setStatus] = useState<SubmitStatus>("idle");
  const [progress, setProgress] = useState(0);
  const [result, setResult] = useState<UploadResultData | null>(null);

  const controller = useRef<AbortController | null>(null);

  const cancel = () => controller.current?.abort();

  const reset = () => {
    setStatus("idle");
    setProgress(0);
    setResult(null);
  };

  // Ignored while a submit is already in flight (status !== "idle").
  const start = async (
    run: (
      onProgress: (percent: number) => void,
      signal: AbortSignal
    ) => Promise<UploadResultData | null>,
    /** Shows the failure in place of the toast. `at` is the percentage reached. */
    onFailure?: (reason: string, at: number) => void
  ) => {
    if (status !== "idle") {
      return;
    }
    setStatus("uploading");
    setProgress(0);
    const abort = new AbortController();
    controller.current = abort;
    let reached = 0;

    try {
      setResult(
        await run((percent) => {
          reached = percent;
          setProgress(percent);
        }, abort.signal)
      );
      setStatus("done");
    } catch (error) {
      reset();
      if (
        abort.signal.aborted ||
        (error instanceof DOMException && error.name === "AbortError")
      ) {
        return;
      }
      if (onFailure) {
        onFailure(apiErrorMessage(error, m.upload_failed()), reached);
        return;
      }
      toast.add({
        description: apiErrorMessage(error, m.common_try_again()),
        title: m.upload_failed(),
        type: "error",
      });
    }
  };

  return { cancel, progress, reset, result, start, status };
}
