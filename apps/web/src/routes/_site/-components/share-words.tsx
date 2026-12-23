import { toast } from "@tessera/ui/components/toast";
import { cn } from "@tessera/ui/lib/utils";
import { useEffect, useEffectEvent, useRef, useState } from "react";

import { apiErrorMessage } from "@/lib/api-error";
import { uploader } from "@/lib/uploader";
import * as m from "@/paraglide/messages";

/** The server's limits, in characters. */
export const TITLE_MAX = 200;
const MESSAGE_MAX = 500;
/** Saved this long after the last key, or on leaving the field. */
const PAUSE_MS = 900;

export interface Words {
  message: string;
  title: string;
}

/**
 * The title and the few words above the files, typed where the recipient will
 * read them. There is no save button: what is on screen is what they get.
 */
export function ShareWords({
  align = "start",
  code,
  initial,
  managementToken,
  onSaved,
  placeholder,
}: {
  align?: "center" | "start";
  code: string;
  initial: Words;
  managementToken?: string;
  onSaved?: (words: Words) => void;
  /** What stands in for a missing title. */
  placeholder: string;
}) {
  const [words, setWords] = useState(initial);
  const saved = useRef(initial);

  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const save = async (typed: Words) => {
    clearTimeout(timer.current ?? undefined);
    const next = { message: typed.message.trim(), title: typed.title.trim() };
    const before = saved.current;
    if (next.title === before.title && next.message === before.message) {
      return;
    }
    // Set first, so that leaving the field while this is on its way sends nothing twice
    saved.current = next;
    try {
      await uploader.updateShare(
        code,
        { message: next.message || null, title: next.title || null },
        managementToken
      );
      onSaved?.(next);
    } catch (error) {
      saved.current = before;
      toast.add({
        description: apiErrorMessage(error, m.common_try_again()),
        title: m.upload_result_update_failed(),
        type: "error",
      });
    }
  };

  const handleChange = (next: Words) => {
    setWords(next);
    clearTimeout(timer.current ?? undefined);
    timer.current = setTimeout(() => save(next), PAUSE_MS);
  };
  const handleBlur = () => save(words);

  // Closing the dialog a moment after the last key must not lose it
  const saveLast = useEffectEvent(() => save(words));
  useEffect(
    () => () => {
      saveLast();
    },
    []
  );

  const field = cn(
    "field-sizing-content w-full resize-none rounded-lg bg-transparent px-2.5 py-1.5 outline-none transition-colors placeholder:text-muted-foreground hover:bg-tile/60 focus:bg-tile",
    align === "center" && "text-center"
  );

  return (
    <div className="flex min-w-0 flex-col gap-0.5">
      <textarea
        aria-label={m.share_title_label()}
        className={cn(
          field,
          "text-base leading-snug wrap-anywhere placeholder:text-foreground"
        )}
        maxLength={TITLE_MAX}
        onBlur={handleBlur}
        onChange={(event) =>
          handleChange({
            ...words,
            title: event.target.value.replaceAll(/\s*\n\s*/gu, " "),
          })
        }
        onKeyDown={(event) => {
          if (event.key === "Enter" && !event.nativeEvent.isComposing) {
            event.preventDefault();
            event.currentTarget.blur();
          }
        }}
        placeholder={placeholder}
        rows={1}
        value={words.title}
      />
      <textarea
        aria-label={m.share_message_label()}
        className={cn(field, "text-sm leading-relaxed wrap-anywhere")}
        maxLength={MESSAGE_MAX}
        onBlur={handleBlur}
        onChange={(event) =>
          handleChange({ ...words, message: event.target.value })
        }
        placeholder={m.share_message_placeholder()}
        rows={1}
        value={words.message}
      />
    </div>
  );
}
