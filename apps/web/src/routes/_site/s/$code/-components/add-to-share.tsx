import { IconCheck, IconPlus } from "@tabler/icons-react";
import { useState } from "react";

import { PanelButton } from "@/components/panel-button";
import * as m from "@/paraglide/messages";
import { useFilePicker } from "@/routes/_site/-components/file-picker";
import {
  rememberedName,
  SenderName,
} from "@/routes/_site/-components/sender-name";
import { SendingFiles } from "@/routes/_site/-components/sending-files";
import { useFileIntake } from "@/routes/_site/-components/use-file-intake";

import type { Adding } from "./use-adding";

/**
 * Sends more files to the share on the page: chosen, dropped anywhere or pasted.
 * They leave at once, as they do for a file request.
 */
export function AddToShare({
  adding,
  yours,
}: {
  adding: Adding;
  /** Its owner, who has no name to give. */
  yours: boolean;
}) {
  const [name, setName] = useState(rememberedName);
  const picker = useFilePicker((files) =>
    adding.send(files, yours ? undefined : name)
  );
  const held = useFileIntake({
    enabled: adding.free && !adding.added,
    guarded: adding.uploading,
    onFiles: (files) => adding.send(files, yours ? undefined : name),
  });

  if (!adding.free) {
    return (
      <div className="border-t pt-2">
        <SendingFiles
          failure={adding.failure?.reason ?? null}
          files={adding.files}
          onCancel={adding.cancel}
          onDiscard={adding.discard}
          onRetry={adding.retry}
          progress={adding.progress}
        />
      </div>
    );
  }
  return (
    <>
      {picker.input}
      <PanelButton
        disabled={adding.added}
        icon={adding.added ? <IconCheck /> : <IconPlus />}
        label={labelOf(adding.added, held !== null)}
        onClick={() => picker.open()}
        variant="secondary"
      />
      {!yours && <SenderName name={name} onChange={setName} />}
    </>
  );
}

function labelOf(added: boolean, held: boolean): string {
  if (added) {
    return m.share_added();
  }
  return held ? m.share_add_drop() : m.share_add_files();
}
