import { useQueryClient } from "@tanstack/react-query";
import { Link, Navigate } from "@tanstack/react-router";
import { buttonVariants } from "@tessera/ui/components/button";
import { Skeleton } from "@tessera/ui/components/skeleton";
import { cn } from "@tessera/ui/lib/utils";
import { useState } from "react";

import { DeadSharesNote } from "@/components/dead-shares-note";
import {
  SelectAllRow,
  SelectDeadButton,
  SelectionBar,
} from "@/components/selection-bar";
import { useRowSelection } from "@/hooks/use-row-selection";
import {
  MY_SHARES_KEY,
  SHARES_PAGE_SIZE,
  useMyShares,
} from "@/hooks/use-shares";
import * as m from "@/paraglide/messages";

import { ManageShareDialog } from "../../-components/manage-share-dialog";
import type { ManagedShare } from "../../-components/manage-share-dialog";
import { DeleteShareDialog } from "./delete-share-dialog";
import { shareState } from "./share-fields";
import type { Share } from "./share-fields";
import { SharesFilter } from "./shares-filter";
import { SharesList } from "./shares-list";
import { SharesPagination } from "./shares-pagination";
import { SharesTable } from "./shares-table";
import { toManaged } from "./to-managed";

/**
 * Data and paging for "My shares". The layout depends on width: a list on narrow
 * screens, a table on wide ones.
 *
 * Switched in CSS, not `useIsMobile`: both render and one shows, so the first paint has
 * the right layout instead of flashing the table before the list. A page holds at most
 * 20 rows, so the extra DOM is negligible.
 */
export function MyShares({ only, page }: { only?: "spaces"; page: number }) {
  const offset = (page - 1) * SHARES_PAGE_SIZE;
  const shares = useMyShares(only ?? "made", offset);
  const [deleting, setDeleting] = useState<Share[]>([]);
  const [managing, setManaging] = useState<ManagedShare | null>(null);
  const [manageOpen, setManageOpen] = useState(false);
  const queryClient = useQueryClient();
  const rows = shares.data?.data ?? [];
  const selection = useRowSelection(
    rows.map((share) => share.code),
    page
  );

  // Changing expiry or limits makes the expiry column stale; deleting also
  // changes the total and the paging.
  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: MY_SHARES_KEY });

  const deadCodes = rows
    .filter((share) => shareState(share) !== "live")
    .map((share) => share.code);

  const handleDeleteSelected = () =>
    setDeleting(rows.filter((share) => selection.isSelected(share.code)));

  // Drop deleted ones from the selection and the dialog; what stays in the dialog is what to retry.
  const handleDeleted = (codes: string[]) => {
    selection.deselect(codes);
    setDeleting((current) =>
      current.filter((share) => !codes.includes(share.code))
    );
  };

  const handleManage = (share: Share) => {
    setManaging(toManaged(share));
    setManageOpen(true);
  };

  if (shares.isPending) {
    return <SharesSkeleton />;
  }

  if (shares.isError) {
    return <p className="text-destructive text-sm">{m.shares_error()}</p>;
  }

  const { total } = shares.data.meta;

  // Deleting the last row of the last page leaves it empty: go back to the new
  // last page instead of showing "no shares yet".
  if (rows.length === 0 && page > 1) {
    return (
      <Navigate
        replace
        search={{
          only,
          page: Math.max(1, Math.ceil(total / SHARES_PAGE_SIZE)),
        }}
        to="/shares"
      />
    );
  }

  if (rows.length === 0 && only) {
    return (
      <div className="space-y-4">
        <SharesFilter only={only} />
        <p className="rounded-lg border bg-card px-6 py-14 text-center text-muted-foreground text-sm">
          {m.shares_empty_spaces()}
        </p>
      </div>
    );
  }

  if (rows.length === 0) {
    return (
      <div className="flex flex-col items-center gap-4 rounded-lg border bg-card px-6 py-14">
        <p className="text-muted-foreground text-sm">{m.shares_empty()}</p>
        <Link className={buttonVariants()} to="/">
          {m.upload_choose_files()}
        </Link>
      </div>
    );
  }

  return (
    <div
      className={cn(
        "space-y-4",
        selection.selected.length > 0 && "max-md:pb-20"
      )}
    >
      <SharesFilter only={only} />
      <div className="md:hidden">
        <SelectAllRow deadIds={deadCodes} selection={selection} />
        <SharesList
          onDelete={(share) => setDeleting([share])}
          onManage={handleManage}
          selection={selection}
          shares={rows}
        />
      </div>
      <div className="relative">
        <div className="hidden overflow-hidden rounded-xl border bg-card md:block">
          <SharesTable
            onDelete={(share) => setDeleting([share])}
            onManage={handleManage}
            selection={selection}
            shares={rows}
          />
        </div>
        <SelectionBar
          deadIds={deadCodes}
          onDelete={handleDeleteSelected}
          overHeader
          selection={selection}
        />
      </div>

      {deadCodes.length > 0 && (
        <div className="flex items-center justify-between gap-4">
          <DeadSharesNote>{m.shares_dead_note()}</DeadSharesNote>
          <SelectDeadButton
            className="max-md:hidden"
            deadIds={deadCodes}
            selection={selection}
          />
        </div>
      )}

      <SharesPagination offset={offset} page={page} total={total} />

      <DeleteShareDialog
        onDeleted={handleDeleted}
        onOpenChange={(open) => {
          if (!open) {
            setDeleting([]);
          }
        }}
        shares={deleting}
      />

      <ManageShareDialog
        onDeleted={refresh}
        onOpenChange={setManageOpen}
        onSettingsChange={refresh}
        onWordsChange={refresh}
        open={manageOpen}
        share={managing}
      />
    </div>
  );
}

/** The rows' place while they load. It waits a moment, since most lists arrive before anyone would see it. */
function SharesSkeleton() {
  return (
    <div className="fade-in animate-in fill-mode-both divide-y rounded-xl border bg-card delay-300 duration-300">
      <output className="sr-only">{m.shares_loading()}</output>
      {["w-48", "w-64", "w-40", "w-56"].map((width) => (
        <div className="flex h-16 items-center gap-3.5 px-4" key={width}>
          <Skeleton className="h-9 w-7" />
          <div className="flex flex-col gap-2">
            <Skeleton className={cn("h-3.5", width)} />
            <Skeleton className="h-3 w-20" />
          </div>
        </div>
      ))}
    </div>
  );
}
