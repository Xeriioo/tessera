import { cn } from "@tessera/ui/lib/utils";
import { motion } from "motion/react";

import { EASE_OUT } from "@/lib/motion";

export type PanelWidth = "code" | "gallery" | "media" | "narrow" | "text";

const WIDTHS: Record<PanelWidth, string> = {
  code: "max-w-4xl",
  gallery: "max-w-3xl",
  media: "max-w-xl",
  narrow: "max-w-[29rem]",
  text: "max-w-2xl",
};

/**
 * The surface every public page sits on, in two layers: `PanelTop`, raised,
 * holds what the page is about, and `PanelBase`, under it, what goes with it.
 */
export function Panel({
  children,
  width = "narrow",
}: {
  children: React.ReactNode;
  width?: PanelWidth;
}) {
  return (
    <motion.article
      animate={{ opacity: 1, y: 0 }}
      className={cn(
        "w-full text-card-foreground transition-[max-width] duration-300 ease-out motion-reduce:transition-none",
        WIDTHS[width]
      )}
      initial={{ opacity: 0, y: 8 }}
      transition={{ duration: 0.45, ease: EASE_OUT }}
    >
      {children}
    </motion.article>
  );
}

export function PanelTop({
  children,
  className,
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "group/top relative z-10 overflow-hidden rounded-[1.125rem] border border-raised-border bg-raised",
        className
      )}
    >
      {children}
    </div>
  );
}

/**
 * Tucked under the raised layer by the size of its corners, so they show on it.
 * With `unfold` it slides out from under there instead of being there at once.
 */
export function PanelBase({
  children,
  className,
  unfold = false,
}: {
  children: React.ReactNode;
  className?: string;
  unfold?: boolean;
}) {
  return (
    <motion.div
      animate={{ height: "auto" }}
      className="-mt-[1.125rem] overflow-hidden rounded-b-[1.125rem] border border-t-0 bg-panel pt-[1.125rem]"
      initial={unfold ? { height: 0 } : false}
      transition={{ duration: 0.45, ease: EASE_OUT }}
    >
      <div className={cn("flex flex-col gap-3.5 p-4 sm:p-5", className)}>
        {children}
      </div>
    </motion.div>
  );
}

/** The name of what was shared and one line about it, under a preview of it. */
export function PanelHeading({
  children,
  message,
  title,
}: {
  children?: React.ReactNode;
  /** A few words from whoever shared it, kept as they typed them. */
  message?: string | null;
  /** Left out where the name is a field of its own. */
  title?: string;
}) {
  return (
    <header className="relative flex min-w-0 flex-col gap-0.5 px-4 pt-4 pb-4.5 sm:px-5 group-has-data-tile-hero/top:items-center group-has-data-tile-hero/top:gap-1 group-has-data-tile-hero/top:px-6 group-has-data-tile-hero/top:pt-4.5 group-has-data-tile-hero/top:pb-10 group-has-data-tile-hero/top:text-center">
      {title && (
        <h1
          className="line-clamp-3 text-balance text-base leading-snug wrap-anywhere"
          title={title}
        >
          {title}
        </h1>
      )}
      {children && (
        <div className="flex flex-col text-muted-foreground text-sm tabular-nums group-has-data-tile-hero/top:items-center">
          {children}
        </div>
      )}
      {message && (
        <p className="mt-2 max-w-prose whitespace-pre-line text-pretty text-sm leading-relaxed wrap-anywhere">
          {message}
        </p>
      )}
    </header>
  );
}

/** Holds the panel's place. It waits a moment, since most lookups finish before anyone would see it. */
export function PanelSkeleton() {
  return (
    <div
      aria-hidden="true"
      className="fade-in w-full max-w-[29rem] animate-in fill-mode-both delay-300 duration-300"
    >
      <PanelTop className="flex h-52 flex-col items-center justify-center gap-2.5">
        <div className="mb-2 size-12 rounded-[1rem] bg-tile" />
        <div className="h-4 w-2/5 rounded bg-tile" />
        <div className="h-3.5 w-1/4 rounded bg-tile" />
      </PanelTop>
      <PanelBase>
        <div className="h-12 rounded-[0.875rem] bg-tile" />
        <div className="h-3 w-2/5 rounded bg-tile" />
      </PanelBase>
    </div>
  );
}
