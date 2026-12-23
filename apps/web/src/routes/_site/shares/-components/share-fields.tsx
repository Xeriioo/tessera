import type { components } from "@tessera/api/schema";
import { cn } from "@tessera/ui/lib/utils";
import { LockKeyhole, ShieldAlert, ShieldEllipsis } from "lucide-react";

import { isExpired } from "@/lib/expiry-label";
import * as m from "@/paraglide/messages";

import { tileMarkOf } from "../../-components/file-tile";
import type { TileMark } from "../../-components/file-tile";

export type Share = components["schemas"]["ShareResponse"];

/**
 * Whether a share can still be retrieved. Switched off comes first: `blocked`
 * when the malware scanner found a threat, `disabled` when an operator did it.
 * Otherwise inferred from expiry and remaining retrievals: either ends the
 * link, and a dead share's files are deleted on the next sweep while the record
 * stays a while longer.
 */
export type ShareState =
  | "live"
  | "expired"
  | "exhausted"
  | "blocked"
  | "disabled";

export function shareState(share: Share): ShareState {
  if (share.disabled) {
    return share.scan_state === "infected" ? "blocked" : "disabled";
  }
  if (isExpired(share.expires_at)) {
    return "expired";
  }
  if (share.uses_remaining === 0) {
    return "exhausted";
  }
  return "live";
}

/**
 * What the owner would recognise it by: its title, or the file it holds. `null` when
 * there is neither, a note without a title or an encrypted share, whose names are
 * sealed and never reach the server in the clear; the code stands in for those.
 */
export function shareName(share: Share): string | null {
  if (share.title) {
    return share.title;
  }
  const [first] = share.files;
  if (!first?.filename) {
    return null;
  }
  return share.files.length > 1
    ? m.shares_name_more_files({
        count: share.files.length - 1,
        name: first.filename,
      })
    : first.filename;
}

/** What the icon beside its name shows, which says what kind of share it is without a word for it. */
export function shareMark(share: Share): TileMark {
  if (share.encryption) {
    return "locked";
  }
  if (share.kind === "text") {
    return "note";
  }
  if (share.kind === "link") {
    return "link";
  }
  if (share.files.length > 1) {
    return "archive";
  }
  return tileMarkOf(share.files[0]?.filename ?? "");
}

/** Why it can no longer be retrieved. Nothing for a live share: the normal state needs no label. */
export function ShareStateLabel({ state }: { state: ShareState }) {
  const label = stateLabel(state);
  if (label === null) {
    return null;
  }
  const blocked = state === "blocked";
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center gap-1.5",
        blocked && "font-medium text-destructive"
      )}
    >
      {blocked && <ShieldAlert aria-hidden="true" className="size-3.5" />}
      {label}
    </span>
  );
}

/** What else to know about a share, after its code: that it asks for a password, or is still being scanned. */
export function ShareNotes({ share }: { share: Share }) {
  return (
    <>
      {share.sender_name && (
        <span className="max-w-48 truncate">
          {m.shares_from({ name: share.sender_name })}
        </span>
      )}
      {share.request && (
        <span className="max-w-48 truncate">{share.request.title}</span>
      )}
      {share.space && <span className="shrink-0">{m.shares_note_space()}</span>}
      {share.contributions && (
        <span className="shrink-0">{m.shares_note_contributions()}</span>
      )}
      {share.has_password && (
        <span className="inline-flex shrink-0 items-center gap-1">
          <LockKeyhole aria-hidden="true" className="size-3" />
          {m.shares_needs_password()}
        </span>
      )}
      {share.scanning && (
        <span className="inline-flex shrink-0 items-center gap-1 text-amber-700 dark:text-amber-400">
          <ShieldEllipsis aria-hidden="true" className="size-3 animate-pulse" />
          {m.shares_status_scanning()}
        </span>
      )}
    </>
  );
}

function stateLabel(state: ShareState): string | null {
  switch (state) {
    case "blocked": {
      return m.shares_status_blocked();
    }
    case "disabled": {
      return m.shares_status_disabled();
    }
    case "expired": {
      return m.all_shares_status_expired();
    }
    case "exhausted": {
      return m.all_shares_status_exhausted();
    }
    default: {
      return null;
    }
  }
}
