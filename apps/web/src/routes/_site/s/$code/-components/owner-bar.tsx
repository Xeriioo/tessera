import { IconCheck, IconPencil, IconSettings } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { Button } from "@tessera/ui/components/button";
import { useState } from "react";

import { useManagedShare } from "@/hooks/use-managed-share";
import { MY_SHARES_KEY } from "@/hooks/use-shares";
import * as m from "@/paraglide/messages";
import { ManageShareDialog } from "@/routes/_site/-components/manage-share-dialog";
import { toManaged } from "@/routes/_site/shares/-components/to-managed";

/** What the owner of a space or an album does to it, from the page everybody else sees. */
export function OwnerBar({
  code,
  editing,
  onEdit,
}: {
  code: string;
  editing: boolean;
  onEdit: (editing: boolean) => void;
}) {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [open, setOpen] = useState(false);
  const managed = useManagedShare(code);
  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: ["share", code] });
    void queryClient.invalidateQueries({ queryKey: MY_SHARES_KEY });
  };

  return (
    <div className="-mx-2 -my-1 flex justify-between">
      <Button
        aria-pressed={editing}
        className="h-9 px-2.5 text-muted-foreground"
        onClick={() => onEdit(!editing)}
        type="button"
        variant="ghost"
      >
        {editing ? <IconCheck /> : <IconPencil />}
        {editing ? m.share_edit_done() : m.share_edit_files()}
      </Button>
      <Button
        className="h-9 px-2.5 text-muted-foreground"
        disabled={!managed.data}
        onClick={() => setOpen(true)}
        type="button"
        variant="ghost"
      >
        <IconSettings />
        {m.share_open_settings()}
      </Button>
      <ManageShareDialog
        onDeleted={() => {
          void queryClient.invalidateQueries({ queryKey: MY_SHARES_KEY });
          void navigate({ search: { page: 1 }, to: "/shares" });
        }}
        onOpenChange={setOpen}
        onSettingsChange={refresh}
        onWordsChange={refresh}
        open={open}
        share={managed.data ? toManaged(managed.data) : null}
      />
    </div>
  );
}
