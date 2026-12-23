import { IconPlayerPlayFilled } from "@tabler/icons-react";
import { useIsMobile } from "@tessera/ui/hooks/use-mobile";
import { cn } from "@tessera/ui/lib/utils";
import { useState } from "react";

import * as m from "@/paraglide/messages";
import { FileTile, tileMarkOf } from "@/routes/_site/-components/file-tile";

import { arranged } from "./gallery-rows";
import type { ViewedFile } from "./viewed-file";

/** Past this many the rest waits behind the last one, so the download button stays near. */
const SHOWN = 12;

/**
 * The photos and videos of a share, edge to edge on the raised layer. Every row
 * is full, whatever their number.
 */
export function Gallery({
  files,
  onOpen,
}: {
  files: ViewedFile[];
  onOpen: (id: string) => void;
}) {
  const [all, setAll] = useState(false);
  const mobile = useIsMobile();
  const folded = !all && files.length > SHOWN;
  const shown = folded ? files.slice(0, SHOWN) : files;
  const hidden = files.length - shown.length;
  const rows = arranged(shown, mobile ? 3 : 4);

  return (
    <div className="flex flex-col gap-0.5 border-b bg-panel">
      {rows.map((row) => (
        <div className="flex gap-0.5" key={row[0]?.id}>
          {row.map((file) => {
            const more = folded && file === shown.at(-1);
            return (
              <button
                aria-label={
                  more ? m.share_gallery_more({ count: hidden + 1 }) : file.name
                }
                className={cn(
                  "group/photo relative min-w-0 flex-1 cursor-zoom-in overflow-hidden outline-none",
                  row.length === 1 ? "aspect-video" : "aspect-square",
                  more && "cursor-pointer"
                )}
                key={file.id}
                onClick={() => (more ? setAll(true) : onOpen(file.id))}
                type="button"
              >
                <Tile file={file} />
                {file.kind === "video" && !more && (
                  <span className="absolute bottom-2 left-2 flex size-7 items-center justify-center rounded-full bg-black/55 text-white">
                    <IconPlayerPlayFilled size={13} />
                  </span>
                )}
                {more && (
                  <span className="absolute inset-0 flex items-center justify-center bg-black/55 text-white text-xl tabular-nums">
                    +{hidden + 1}
                  </span>
                )}
                {/* Over the picture: a ring around the button would be under its neighbours */}
                <span className="absolute inset-0 group-focus-visible/photo:ring-2 group-focus-visible/photo:ring-ring group-focus-visible/photo:ring-inset" />
              </button>
            );
          })}
        </div>
      ))}
    </div>
  );
}

function Tile({ file }: { file: ViewedFile }) {
  const [failed, setFailed] = useState(false);
  if (!file.thumb || failed) {
    return (
      <span className="flex size-full items-center justify-center bg-tile/50">
        <FileTile className="bg-transparent" mark={tileMarkOf(file.name)} />
      </span>
    );
  }
  return (
    <span className="block size-full" data-photo={file.id}>
      <img
        alt=""
        className="size-full object-cover transition-transform duration-500 ease-out group-hover/photo:scale-[1.035] motion-reduce:transition-none"
        decoding="async"
        loading="lazy"
        onError={() => setFailed(true)}
        src={file.thumb}
      />
    </span>
  );
}
