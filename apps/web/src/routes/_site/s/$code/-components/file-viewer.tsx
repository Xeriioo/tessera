import {
  IconArrowLeft,
  IconArrowRight,
  IconDownload,
  IconX,
} from "@tabler/icons-react";
import { Button } from "@tessera/ui/components/button";
import { cn } from "@tessera/ui/lib/utils";
import { animate, motion, useReducedMotion } from "motion/react";
import {
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";

import { AudioPlayer } from "@/components/audio-player/audio-player";
import { useLineLink } from "@/components/code-view/use-line-link";
import { VideoPlayer } from "@/components/video-player/video-player";
import { EASE_OUT } from "@/lib/motion";
import * as m from "@/paraglide/messages";
import { FileTile, tileMarkOf } from "@/routes/_site/-components/file-tile";

import { PreviewPlaceholder } from "./file-previews/preview-placeholder";
import { SvgPreview } from "./file-previews/svg-preview";
import { PdfPages, usePdf } from "./pdf-pages";
import { TextReader } from "./text-preview";
import { SHARES_PHOTOS, usePicture } from "./use-picture";
import { useTextContent } from "./use-text-content";
import { useViewerGestures } from "./use-viewer-gestures";
import type { ViewerMotion } from "./use-viewer-gestures";
import type { ViewedFile } from "./viewed-file";
import { fitted } from "./viewer-geometry";
import type { Box } from "./viewer-geometry";

const BAR = 64;
const STRIP = 84;
/** Between two files, so they do not touch as they slide. */
const GAP = 24;
const FLIGHT = { duration: 0.42, ease: EASE_OUT } as const;

/**
 * Files one at a time over the whole screen. A picture grows out of its place
 * on the page and goes back into it. A `dialog` element, so the rest of the page
 * is out of reach and Escape works without any help.
 */
export function FileViewer({
  files,
  onClosed,
  onSave,
  originOf,
  startId,
}: {
  files: ViewedFile[];
  /** Once it has left the screen. */
  onClosed: () => void;
  /** `held` is the picture itself, where it can be given to the system. */
  onSave: (file: ViewedFile, held: File | null) => void;
  /** The picture on the page a file is shown by, if any. */
  originOf: (id: string) => HTMLElement | null;
  startId: string;
}) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const boxRef = useRef<HTMLDivElement>(null);
  const reduced = useReducedMotion() ?? false;
  const [index, setIndex] = useState(() =>
    Math.max(
      0,
      files.findIndex((file) => file.id === startId)
    )
  );
  const screen = useScreen();
  const [aspects, setAspects] = useState<Record<string, number>>(() =>
    knownAspects(files, originOf)
  );
  const [leaving, setLeaving] = useState(false);
  const [held, setHeld] = useState<{ file: File | null; id: string } | null>(
    null
  );
  const file = files[index];
  const room = roomOf(screen, files.length > 1);
  const picture = file?.kind === "image";
  const box = file && picture ? fitted(aspects[file.id] ?? 4 / 3, room) : null;

  const close = useHistoryClose(() => setLeaving(true));
  const gestures = useViewerGestures({
    box,
    index,
    last: files.length - 1,
    onClose: close,
    onMove: setIndex,
    screen,
    stride: screen.width + GAP,
    zoomable: picture,
  });
  const { panX, panY, presence, scale } = gestures.motion;

  const leave = useEffectEvent(async () => {
    const element = boxRef.current;
    const origin = file ? originOf(file.id) : null;
    const fade = animate(presence, 0, { duration: reduced ? 0.15 : 0.3 });
    if (element && origin && picture && !reduced) {
      origin.scrollIntoView({ block: "nearest" });
      const now = element.getBoundingClientRect();
      panX.jump(0);
      panY.jump(0);
      scale.jump(1);
      await fly(element, now, origin.getBoundingClientRect(), "in");
    }
    await fade;
    onClosed();
  });
  useEffect(() => {
    if (leaving) {
      void leave();
    }
  }, [leaving]);

  const enter = useEffectEvent(() => {
    const dialog = dialogRef.current;
    if (dialog && !dialog.open) {
      dialog.showModal();
      dialog.focus();
    }
    const origin = originOf(startId);
    const element = boxRef.current;
    if (reduced) {
      return;
    }
    presence.jump(0);
    void animate(presence, 1, { duration: 0.3 });
    if (origin && element && box) {
      void fly(element, origin.getBoundingClientRect(), box, "out");
    }
  });
  useLayoutEffect(() => {
    enter();
  }, []);

  // The place on the page is empty while its picture is up here
  const id = file?.id;
  const hide = useEffectEvent((which: string) => originOf(which));
  useEffect(() => {
    const origin = id === undefined ? null : hide(id);
    if (!origin) {
      return;
    }
    origin.style.opacity = "0";
    return () => {
      origin.style.opacity = "";
    };
  }, [id]);

  const wheel = useEffectEvent(gestures.onWheel);
  useEffect(() => {
    const dialog = dialogRef.current;
    const handler = (event: WheelEvent) => wheel(event);
    // React listens passively, and the page must not zoom along
    dialog?.addEventListener("wheel", handler, { passive: false });
    return () => dialog?.removeEventListener("wheel", handler);
  }, []);

  const move = (by: number) =>
    setIndex((now) => Math.min(files.length - 1, Math.max(0, now + by)));

  const handleKeyDown = (event: React.KeyboardEvent) => {
    const owned =
      event.target instanceof Element &&
      event.target.closest("[data-viewer-own]");
    if (owned) {
      return;
    }
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      event.preventDefault();
      move(event.key === "ArrowRight" ? 1 : -1);
    }
  };

  if (!file) {
    return null;
  }
  return createPortal(
    <dialog
      aria-label={file.name}
      className="fixed inset-0 m-0 size-full max-h-none max-w-none overflow-hidden bg-transparent text-foreground outline-none backdrop:bg-transparent"
      onCancel={(event) => {
        event.preventDefault();
        close();
      }}
      onKeyDown={handleKeyDown}
      ref={dialogRef}
      tabIndex={-1}
    >
      <motion.div
        className="absolute inset-0 bg-background"
        style={{ opacity: presence }}
      />
      <div
        className={cn("absolute inset-0 select-none", picture && "touch-none")}
        {...gestures.handlers}
      >
        <motion.div
          className="absolute inset-0"
          style={{ x: gestures.motion.track }}
        >
          {files.map((entry, place) => {
            const current = place === index;
            // Its neighbours are ready before they are swiped to
            if (Math.abs(place - index) > 1 || (leaving && !current)) {
              return null;
            }
            return (
              <div
                className="absolute inset-y-0 w-full"
                inert={!current}
                key={entry.id}
                style={{ left: place * (screen.width + GAP) }}
              >
                {entry.kind === "image" ? (
                  <PictureSlide
                    box={fitted(aspects[entry.id] ?? 4 / 3, room)}
                    file={entry}
                    motion={current ? gestures.motion : null}
                    onAspect={(aspect) =>
                      setAspects((known) =>
                        Math.abs((known[entry.id] ?? 0) - aspect) < 0.01
                          ? known
                          : { ...known, [entry.id]: aspect }
                      )
                    }
                    onHeld={(kept) => setHeld({ file: kept, id: entry.id })}
                    ref={current ? boxRef : undefined}
                  />
                ) : (
                  current && (
                    <motion.div
                      className="absolute flex items-center justify-center"
                      style={{ ...room, opacity: presence }}
                    >
                      <OtherSlide file={entry} room={room} />
                    </motion.div>
                  )
                )}
              </div>
            );
          })}
        </motion.div>
      </div>
      <motion.div
        className="contents *:transition-opacity"
        style={{ opacity: presence }}
      >
        <ViewerBar
          file={file}
          hidden={leaving}
          index={index}
          onClose={close}
          onSave={() => onSave(file, held?.id === file.id ? held.file : null)}
          total={files.length}
        />
        {files.length > 1 && (
          <>
            <Arrows
              first={index === 0}
              hidden={leaving}
              last={index === files.length - 1}
              onMove={move}
            />
            <Strip
              files={files}
              hidden={leaving}
              index={index}
              onPick={setIndex}
            />
          </>
        )}
      </motion.div>
    </dialog>,
    document.body
  );
}

function PictureSlide({
  box,
  file,
  motion: moved,
  onAspect,
  onHeld,
  ref,
}: {
  box: Box;
  file: ViewedFile;
  /** Only the file on screen is moved by the fingers. */
  motion: ViewerMotion | null;
  onAspect: (aspect: number) => void;
  onHeld: (file: File | null) => void;
  ref?: React.Ref<HTMLDivElement>;
}) {
  const [loaded, setLoaded] = useState(false);
  const { file: kept, src } = usePicture(file.url, file.name, true);
  const current = moved !== null;
  const report = useEffectEvent(onHeld);
  useEffect(() => {
    if (current) {
      report(kept);
    }
  }, [current, kept]);

  const measure = ({
    currentTarget: image,
  }: React.SyntheticEvent<HTMLImageElement>) => {
    if (image.naturalHeight > 0) {
      onAspect(image.naturalWidth / image.naturalHeight);
    }
  };
  return (
    <motion.div
      className="absolute cursor-zoom-in overflow-hidden rounded-lg bg-panel"
      ref={ref}
      style={{
        ...box,
        scale: moved?.scale ?? 1,
        x: moved?.panX ?? 0,
        y: moved?.panY ?? 0,
      }}
    >
      {file.thumb && (
        <img
          alt=""
          className="absolute inset-0 size-full object-cover"
          draggable={false}
          onLoad={measure}
          src={file.thumb}
        />
      )}
      {src && (
        <img
          alt={file.name}
          className={cn(
            "absolute inset-0 size-full object-cover transition-opacity duration-200",
            !loaded && "opacity-0"
          )}
          draggable={false}
          onLoad={(event) => {
            measure(event);
            setLoaded(true);
          }}
          src={src}
        />
      )}
    </motion.div>
  );
}

function OtherSlide({ file, room }: { file: ViewedFile; room: Box }) {
  if (file.kind === "video") {
    return (
      <div
        className="w-full"
        data-viewer-own
        style={{ maxWidth: Math.min(room.width, (room.height * 16) / 9) }}
      >
        <VideoPlayer src={file.url} title={file.name} />
      </div>
    );
  }
  if (file.kind === "audio") {
    return (
      <div className="w-full max-w-lg px-4" data-viewer-own>
        <AudioPlayer src={file.url} title={file.name} />
      </div>
    );
  }
  if (file.kind === "svg") {
    return (
      <div className="w-full max-w-3xl *:border-0 *:bg-transparent">
        <SvgPreview filename={file.name} url={file.url} />
      </div>
    );
  }
  if (file.kind === "code") {
    return <CodeSlide file={file} />;
  }
  return <DocumentSlide file={file} />;
}

function CodeSlide({ file }: { file: ViewedFile }) {
  const content = useTextContent({ name: file.name, url: file.url });
  const link = useLineLink({ file: file.place });
  if (content.status === "ready") {
    return (
      <div
        className="size-full max-w-5xl select-text overflow-hidden border-raised-border bg-raised max-sm:border-y sm:rounded-[1.125rem] sm:border"
        data-viewer-own
      >
        <TextReader content={content} fill link={link} />
      </div>
    );
  }
  return content.status === "loading" ? (
    <LoadingSlide />
  ) : (
    <NoPreview file={file} />
  );
}

function DocumentSlide({ file }: { file: ViewedFile }) {
  const state = usePdf(file.url);
  if (state.status === "ready") {
    return (
      <div className="size-full" data-viewer-own>
        <PdfPages className="size-full" pdf={state.pdf} title={file.name} />
      </div>
    );
  }
  return state.status === "loading" ? (
    <LoadingSlide />
  ) : (
    <NoPreview file={file} />
  );
}

function LoadingSlide() {
  return (
    <div className="w-full *:border-0 *:bg-transparent">
      <PreviewPlaceholder />
    </div>
  );
}

function NoPreview({ file }: { file: ViewedFile }) {
  return (
    <div className="flex flex-col items-center gap-3 text-muted-foreground text-sm">
      <FileTile
        className="size-14 [&_svg]:size-7"
        mark={tileMarkOf(file.name)}
      />
      {m.share_preview_failed()}
    </div>
  );
}

function ViewerBar({
  file,
  hidden,
  index,
  onClose,
  onSave,
  total,
}: {
  file: ViewedFile;
  hidden: boolean;
  index: number;
  onClose: () => void;
  onSave: () => void;
  total: number;
}) {
  return (
    <div
      className={cn(
        "absolute inset-x-0 top-0 flex items-center gap-2 pr-3 pl-4 sm:pr-4 sm:pl-6",
        hidden && "opacity-0"
      )}
      style={{ height: BAR }}
    >
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm">{file.name}</p>
        {total > 1 && (
          <p className="text-muted-foreground text-xs tabular-nums">
            {m.share_viewer_place({ place: index + 1, total })}
            {file.addedBy && ` · ${file.addedBy}`}
          </p>
        )}
      </div>
      <Button
        className="h-10 rounded-xl px-3.5"
        onClick={onSave}
        type="button"
        variant="outline"
      >
        <IconDownload />
        {SHARES_PHOTOS && file.kind === "image"
          ? m.share_viewer_save()
          : m.share_download()}
      </Button>
      <Button
        aria-label={m.share_viewer_close()}
        className="size-10 rounded-xl"
        onClick={onClose}
        size="icon"
        type="button"
        variant="ghost"
      >
        <IconX />
      </Button>
    </div>
  );
}

/** For a mouse. Fingers swipe, and would only hit these by mistake. */
function Arrows({
  first,
  hidden,
  last,
  onMove,
}: {
  first: boolean;
  hidden: boolean;
  last: boolean;
  onMove: (by: number) => void;
}) {
  const side =
    "absolute top-1/2 -translate-y-1/2 size-11 rounded-full disabled:opacity-0 pointer-coarse:hidden";
  return (
    <>
      <Button
        aria-label={m.share_viewer_previous()}
        className={cn(side, "left-4", hidden && "opacity-0")}
        disabled={first}
        onClick={() => onMove(-1)}
        size="icon"
        type="button"
        variant="outline"
      >
        <IconArrowLeft />
      </Button>
      <Button
        aria-label={m.share_viewer_next()}
        className={cn(side, "right-4", hidden && "opacity-0")}
        disabled={last}
        onClick={() => onMove(1)}
        size="icon"
        type="button"
        variant="outline"
      >
        <IconArrowRight />
      </Button>
    </>
  );
}

/** Every file in small, the one on screen kept in the middle. */
function Strip({
  files,
  hidden,
  index,
  onPick,
}: {
  files: ViewedFile[];
  hidden: boolean;
  index: number;
  onPick: (index: number) => void;
}) {
  const listRef = useRef<HTMLUListElement>(null);
  useEffect(() => {
    // Only the strip: `scrollIntoView` would drag the whole dialog sideways too
    const place = listRef.current?.children[index]?.getBoundingClientRect();
    const strip = listRef.current?.parentElement;
    const frame = strip?.getBoundingClientRect();
    if (strip && place && frame) {
      strip.scrollBy({
        behavior: "smooth",
        left: place.x + place.width / 2 - frame.x - frame.width / 2,
      });
    }
  }, [index]);

  return (
    <div
      className={cn(
        "absolute inset-x-0 bottom-0 flex items-center overflow-x-auto overscroll-contain px-4 pb-[env(safe-area-inset-bottom)] [scrollbar-width:none]",
        hidden && "opacity-0"
      )}
      style={{ height: STRIP }}
    >
      <ul className="mx-auto flex gap-1.5" ref={listRef}>
        {files.map((file, place) => (
          <li className="shrink-0" key={file.id}>
            <button
              aria-current={place === index}
              aria-label={file.name}
              className="block size-12 overflow-hidden rounded-[0.625rem] opacity-55 outline-none ring-offset-2 ring-offset-background transition-opacity hover:opacity-100 focus-visible:ring-2 focus-visible:ring-ring aria-current:opacity-100 aria-current:ring-2 aria-current:ring-foreground"
              onClick={() => onPick(place)}
              type="button"
            >
              {file.thumb ? (
                <img
                  alt=""
                  className="size-full object-cover"
                  draggable={false}
                  src={file.thumb}
                />
              ) : (
                <FileTile
                  className="size-full rounded-none"
                  mark={tileMarkOf(file.name)}
                />
              )}
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Moves the picture between its place on the page and its place up here. */
async function fly(
  element: HTMLElement,
  from: Box,
  to: Box,
  way: "in" | "out"
) {
  const px = (key: keyof Box) => [`${from[key]}px`, `${to[key]}px`];
  await animate(
    element,
    {
      borderRadius: way === "in" ? ["8px", "0px"] : ["0px", "8px"],
      height: px("height"),
      left: px("left"),
      top: px("top"),
      width: px("width"),
    },
    FLIGHT
  );
}

function roomOf(
  screen: { height: number; width: number },
  strip: boolean
): Box {
  const wide = screen.width >= 640;
  const side = wide ? 76 : 0;
  return {
    height: Math.max(120, screen.height - BAR - (strip ? STRIP : 24) - 8),
    left: side,
    top: BAR,
    width: screen.width - side * 2,
  };
}

/** The shapes of the pictures already on the page, so the first one opens at its size. */
function knownAspects(
  files: ViewedFile[],
  originOf: (id: string) => HTMLElement | null
): Record<string, number> {
  const known: Record<string, number> = {};
  for (const { id } of files) {
    const image = originOf(id)?.querySelector("img");
    if (image && image.naturalHeight > 0) {
      known[id] = image.naturalWidth / image.naturalHeight;
    }
  }
  return known;
}

function useScreen(): { height: number; width: number } {
  const [screen, setScreen] = useState(() => ({
    height: window.innerHeight,
    width: document.documentElement.clientWidth,
  }));
  useEffect(() => {
    const root = document.documentElement;
    const { overflow, paddingRight } = root.style;
    // Nothing scrolls behind it, and the page does not widen by the scrollbar
    root.style.paddingRight = `${window.innerWidth - root.clientWidth}px`;
    root.style.overflow = "hidden";
    const update = () =>
      setScreen({ height: window.innerHeight, width: window.innerWidth });
    update();
    window.addEventListener("resize", update);
    return () => {
      root.style.overflow = overflow;
      root.style.paddingRight = paddingRight;
      window.removeEventListener("resize", update);
    };
  }, []);
  return screen;
}

/**
 * Lets the back button close the viewer, which is what one presses on a phone.
 * Returns what closes it by any other means, through the same way.
 */
function useHistoryClose(onBack: () => void): () => void {
  const back = useEffectEvent(onBack);
  useEffect(() => {
    if (!isViewerEntry(window.history.state)) {
      window.history.pushState(
        { ...window.history.state, viewer: true },
        "",
        window.location.href
      );
    }
    const handler = () => back();
    window.addEventListener("popstate", handler);
    return () => window.removeEventListener("popstate", handler);
  }, []);
  return () => window.history.back();
}

function isViewerEntry(state: unknown): boolean {
  return typeof state === "object" && state !== null && "viewer" in state;
}
