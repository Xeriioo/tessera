import { Button } from "@tessera/ui/components/button";
import { formatBytes } from "@tessera/ui/lib/format";
import { cn } from "@tessera/ui/lib/utils";
import { Download } from "lucide-react";

import { reportMailedLink } from "@/lib/mailed-link";
import * as m from "@/paraglide/messages";
import { extensionOf, splitPath } from "@/routes/_site/-components/file-kind";
import { FileTile, tileMarkOf } from "@/routes/_site/-components/file-tile";

import { useScrollFade } from "./use-scroll-fade";
import { viewedKindOf } from "./viewed-file";

export interface ListedFile {
  /** Who added it, on a share its visitors add to. */
  addedBy?: string;
  id: string;
  path: string;
  sizeBytes: number;
}

/** Rows shown before the list scrolls: half a row more, so it is plain there is more. */
const LIST_HEIGHT = "max-h-[min(21.5rem,46svh)]";
/** Characters kept from the end of a long name, so "(2)" or "-final" stays readable. */
const TAIL_LENGTH = 6;

/** Everything in the share. Scrolls inside the panel, so the download button never leaves the screen. */
export function FileList({
  disabled,
  files,
  onDownload,
  onOpen,
}: {
  disabled?: boolean;
  files: ListedFile[];
  /** Only when the files can be taken one at a time. */
  onDownload?: (id: string) => void;
  /** Shows a file, for those the page can show. */
  onOpen?: (id: string) => void;
}) {
  const { fade, props } = useScrollFade();
  const shared = sharedFolder(files);
  if (files.length === 0) {
    return null;
  }

  return (
    <ul
      aria-label={m.share_file_count({ count: files.length })}
      className={cn(
        "flex flex-col overflow-y-auto overscroll-contain rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset",
        LIST_HEIGHT,
        fade
      )}
      {...props}
      // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- a scroll container has to be reachable by keyboard
      tabIndex={0}
    >
      {files.map((file) => {
        const { folder, name } = splitPath(file.path);
        const beside = [folder !== shared && folder, file.addedBy]
          .filter(Boolean)
          .join(" · ");
        return (
          <li
            className="flex min-h-15 shrink-0 items-center gap-3.5 py-2.5"
            key={file.id}
          >
            <FileTile mark={tileMarkOf(name)} />
            <div className="min-w-0 flex-1">
              {onOpen && viewedKindOf(name, file.sizeBytes) ? (
                <button
                  className="block max-w-full rounded-sm text-left underline-offset-4 outline-none hover:underline focus-visible:ring-2 focus-visible:ring-ring"
                  onClick={() => onOpen(file.id)}
                  type="button"
                >
                  <FileName name={name} />
                </button>
              ) : (
                <FileName name={name} />
              )}
              {beside && (
                <p className="truncate text-muted-foreground text-xs">
                  {beside}
                </p>
              )}
            </div>
            <span className="shrink-0 text-muted-foreground text-sm tabular-nums">
              {formatBytes(file.sizeBytes)}
            </span>
            {onDownload && (
              <Button
                aria-label={`${m.share_download()} ${name}`}
                className="-mr-1.5 size-10 rounded-full text-muted-foreground"
                disabled={disabled}
                onClick={() => {
                  reportMailedLink("done");
                  onDownload(file.id);
                }}
                size="icon"
                type="button"
                variant="ghost"
              >
                <Download />
              </Button>
            )}
          </li>
        );
      })}
    </ul>
  );
}

/** One line, cut in the middle: the end of a name is what tells `scan-01.pdf` from `scan-02.pdf`. */
function FileName({ name }: { name: string }) {
  const tail = extensionOf(name).length + 1 + TAIL_LENGTH;
  const cut = Math.max(name.length - tail, 0);
  return (
    <p className="flex text-[0.9375rem]" title={name}>
      <span className="truncate whitespace-pre">{name.slice(0, cut)}</span>
      <span className="shrink-0 whitespace-pre">{name.slice(cut)}</span>
    </p>
  );
}

/** The folder every file sits in, which the title already names. */
function sharedFolder(files: ListedFile[]): string | null {
  const folders = new Set(files.map((file) => splitPath(file.path).folder));
  const [only] = folders;
  return folders.size === 1 && only ? only : null;
}
