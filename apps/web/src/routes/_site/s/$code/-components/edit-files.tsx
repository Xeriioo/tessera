import { IconReplace, IconTrash } from "@tabler/icons-react";
import { useMutation } from "@tanstack/react-query";
import { api } from "@tessera/api";
import type { components } from "@tessera/api/schema";
import { Button } from "@tessera/ui/components/button";
import { toast } from "@tessera/ui/components/toast";
import { formatBytes } from "@tessera/ui/lib/format";
import { cn } from "@tessera/ui/lib/utils";
import { useRef, useState } from "react";

import { apiErrorMessage } from "@/lib/api-error";
import * as m from "@/paraglide/messages";
import { splitPath } from "@/routes/_site/-components/file-kind";
import { useFilePicker } from "@/routes/_site/-components/file-picker";
import { FileTile, tileMarkOf } from "@/routes/_site/-components/file-tile";

import type { Adding } from "./use-adding";
import { useScrollFade } from "./use-scroll-fade";

type SharedFile = components["schemas"]["SharedFile"];

/** Every file of a share, for its owner to replace or take out, pictures included. */
export function EditFiles({
  adding,
  code,
  files,
}: {
  adding: Adding;
  code: string;
  files: SharedFile[];
}) {
  const { fade, props } = useScrollFade();
  const [confirming, setConfirming] = useState<string | null>(null);
  const target = useRef<string | null>(null);
  const picker = useFilePicker(([entry]) => {
    if (entry && target.current) {
      adding.replace(target.current, entry);
    }
  });
  const removal = useMutation({
    mutationFn: async (file: string) => {
      const { error } = await api.DELETE("/api/v1/shares/{code}/files/{file}", {
        params: { path: { code, file } },
      });
      if (error) {
        throw error;
      }
      await adding.refresh();
    },
    onError: (error) =>
      toast.add({
        description: apiErrorMessage(error, m.common_try_again()),
        title: m.share_remove_failed(),
        type: "error",
      }),
    onSettled: () => setConfirming(null),
  });

  return (
    <>
      {picker.input}
      <ul
        aria-label={m.share_edit_files()}
        className={cn(
          "flex max-h-[min(21.5rem,46svh)] flex-col overflow-y-auto overscroll-contain rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset",
          fade
        )}
        {...props}
        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- a scroll container has to be reachable by keyboard
        tabIndex={0}
      >
        {files.map((file) => {
          const { name } = splitPath(file.filename ?? "");
          return (
            <li
              className="flex min-h-15 shrink-0 items-center gap-3.5 py-2.5"
              key={file.id}
            >
              <FileTile mark={tileMarkOf(name)} />
              <div className="min-w-0 flex-1">
                <p className="truncate text-[0.9375rem]" title={name}>
                  {name}
                </p>
                <p className="truncate text-muted-foreground text-xs tabular-nums">
                  {[formatBytes(file.size_bytes), file.added_by]
                    .filter(Boolean)
                    .join(" · ")}
                </p>
              </div>
              {confirming === file.id ? (
                <div className="flex shrink-0 gap-1">
                  <Button
                    autoFocus
                    disabled={removal.isPending}
                    onClick={() => removal.mutate(file.id)}
                    size="sm"
                    type="button"
                    variant="destructive"
                  >
                    {m.share_remove_confirm()}
                  </Button>
                  <Button
                    disabled={removal.isPending}
                    onClick={() => setConfirming(null)}
                    size="sm"
                    type="button"
                    variant="ghost"
                  >
                    {m.common_cancel()}
                  </Button>
                </div>
              ) : (
                <div className="-mr-1.5 flex shrink-0 text-muted-foreground">
                  <RowAction
                    disabled={!adding.free}
                    label={m.share_replace_file({ name })}
                    onClick={() => {
                      target.current = file.id;
                      picker.open();
                    }}
                  >
                    <IconReplace />
                  </RowAction>
                  {/* A share keeps at least one */}
                  {files.length > 1 && (
                    <RowAction
                      disabled={!adding.free}
                      label={m.share_remove_file({ name })}
                      onClick={() => setConfirming(file.id)}
                    >
                      <IconTrash />
                    </RowAction>
                  )}
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </>
  );
}

function RowAction({
  children,
  disabled,
  label,
  onClick,
}: {
  children: React.ReactNode;
  disabled: boolean;
  label: string;
  onClick: () => void;
}) {
  return (
    <Button
      aria-label={label}
      className="size-10 rounded-full hover:text-foreground [&_svg]:size-4.5"
      disabled={disabled}
      onClick={onClick}
      size="icon"
      title={label}
      type="button"
      variant="ghost"
    >
      {children}
    </Button>
  );
}
