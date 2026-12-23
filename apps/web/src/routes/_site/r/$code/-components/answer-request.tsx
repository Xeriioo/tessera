import { IconFolder } from "@tabler/icons-react";
import { Button } from "@tessera/ui/components/button";
import { toast } from "@tessera/ui/components/toast";
import { formatBytes } from "@tessera/ui/lib/format";
import type { FileEntry } from "@tessera/upload";
import { useReducedMotion } from "motion/react";
import { useEffect, useState } from "react";

import { Panel, PanelBase, PanelHeading, PanelTop } from "@/components/panel";
import { PanelButton } from "@/components/panel-button";
import { useCapabilities } from "@/hooks/use-capabilities";
import type { PublicFileRequest } from "@/hooks/use-requests";
import { assignItems } from "@/lib/expected-items";
import { expiryLabel } from "@/lib/expiry-label";
import { acceptAttribute, takesFile, typeNames } from "@/lib/file-types";
import { reportMailedLink } from "@/lib/mailed-link";
import { thumbnailOf } from "@/lib/thumbnail";
import { uploader } from "@/lib/uploader";
import * as m from "@/paraglide/messages";
import { DropZone } from "@/routes/_site/-components/drop-zone";
import { useFilePicker } from "@/routes/_site/-components/file-picker";
import {
  MetadataField,
  offersMetadata,
  stripsMetadata,
} from "@/routes/_site/-components/metadata-field";
import {
  rememberedName,
  rememberName,
  SenderName,
} from "@/routes/_site/-components/sender-name";
import { SendingFiles } from "@/routes/_site/-components/sending-files";
import { useFileIntake } from "@/routes/_site/-components/use-file-intake";
import { useSubmit } from "@/routes/_site/-components/use-submit";

import { ExpectedFiles } from "./expected-files";

/** Long enough to see the last file land before the page says so in words. */
const LANDING_MS = 1000;

interface Failure {
  at: number;
  reason: string;
}

/** What is asked for, in words, over the surface that takes it. Files leave as soon as they land. */
export function AnswerRequest({
  password,
  request,
}: {
  password?: string;
  request: PublicFileRequest;
}) {
  const { data: capabilities } = useCapabilities();
  const { cancel, progress, reset, start, status } = useSubmit();
  const [name, setName] = useState(rememberedName);
  const [keepMetadata, setKeepMetadata] = useState(false);
  const [files, setFiles] = useState<FileEntry[]>([]);
  /** Chosen and not sent yet, where the request says what it expects. */
  const [chosen, setChosen] = useState<FileEntry[]>([]);
  const [failure, setFailure] = useState<Failure | null>(null);
  const landed = useLanded(status === "done");

  const offered = offersMetadata(capabilities, "file");
  const open = status === "idle" && !failure;
  const listed = request.items.length > 0;

  useEffect(() => reportMailedLink("opened"), []);
  useEffect(() => {
    if (status === "done") {
      reportMailedLink("done");
    }
  }, [status]);

  /** Named, they go to their own lines and wait there; otherwise they leave. */
  const take = (entries: FileEntry[]) => {
    if (isRefused(entries, request)) {
      return;
    }
    if (!listed) {
      send(entries);
      return;
    }
    setChosen((current) => {
      const taken = new Set(current.flatMap(({ item }) => item ?? []));
      return [...current, ...assignItems(entries, request.items, taken)];
    });
  };

  const send = (entries: FileEntry[]) => {
    const senderName = rememberName(name);
    setFiles(entries);
    setFailure(null);
    start(
      (onProgress, signal) =>
        uploader.upload(
          { files: entries, type: "file" },
          {
            onProgress,
            request: {
              code: request.code,
              password,
              senderName,
            },
            signal,
            stripMetadata: stripsMetadata(offered, keepMetadata),
            thumbnail: thumbnailOf,
          }
        ),
      (reason, at) => setFailure({ at, reason })
    );
  };

  const picker = useFilePicker(take, acceptAttribute(request.accepts));
  const held = useFileIntake({
    enabled: open,
    guarded: status === "uploading",
    onFiles: take,
  });

  if (landed) {
    return (
      <Sent
        files={files}
        onAgain={() => {
          setChosen([]);
          reset();
        }}
        request={request}
      />
    );
  }

  return (
    <div className="w-full max-w-[29rem]">
      {picker.input}
      <Asked request={request} />
      <Panel>
        <PanelTop>
          {listed && open ? (
            <ExpectedFiles
              accepts={request.accepts}
              files={chosen}
              held={held !== null}
              items={request.items}
              onAdd={(entries, item) => {
                if (!isRefused(entries, request)) {
                  setChosen((current) => [
                    ...current,
                    ...entries.map((entry) => ({ ...entry, item })),
                  ]);
                }
              }}
              onRemove={(gone) =>
                setChosen((current) =>
                  current.filter((entry) => entry !== gone)
                )
              }
            />
          ) : (
            <DropZone
              failed={failure !== null}
              held={held}
              maxBytes={request.max_file_bytes}
              onClick={() => picker.open()}
              progress={open ? null : (failure?.at ?? progress)}
            />
          )}
        </PanelTop>
        {open ? (
          <PanelBase key="who">
            <SenderName name={name} onChange={setName} />
            {offered && (
              <MetadataField keep={keepMetadata} onChange={setKeepMetadata} />
            )}
            {listed && (
              <PanelButton
                disabled={chosen.length === 0}
                label={
                  chosen.length > 1
                    ? m.request_send_count({ count: chosen.length })
                    : m.request_send_one()
                }
                onClick={() => send(chosen)}
              />
            )}
          </PanelBase>
        ) : (
          <PanelBase className="py-3 sm:py-3.5" key="sending" unfold>
            <SendingFiles
              failure={failure?.reason ?? null}
              files={files}
              onCancel={cancel}
              onDiscard={() => setFailure(null)}
              onRetry={() => send(files)}
              progress={failure?.at ?? progress}
            />
          </PanelBase>
        )}
      </Panel>
      {open && !listed && (
        <div className="mt-4 flex justify-center pointer-coarse:hidden">
          <Button
            className="h-8.5 rounded-[0.8125rem] px-3 text-muted-foreground"
            onClick={() => picker.open(true)}
            type="button"
            variant="outline"
          >
            <IconFolder />
            {m.upload_button_choose_folder()}
          </Button>
        </div>
      )}
    </div>
  );
}

/** Says why, when one of these is not something the request takes. */
function isRefused(entries: FileEntry[], request: PublicFileRequest): boolean {
  const wrong = entries.find(
    ({ file }) => !takesFile(request.accepts, file.name)
  );
  const offending =
    wrong ?? entries.find(({ file }) => file.size > request.max_file_bytes);
  if (!offending) {
    return false;
  }
  toast.add({
    description: wrong
      ? m.request_accepts({ types: typeNames(request.accepts) })
      : m.api_error_payload_too_large_limit({
          limit: formatBytes(request.max_file_bytes),
        }),
    title: offending.file.name,
    type: "error",
  });
  return true;
}

/** What is wanted, by whom and until when, over the surface that takes it. */
function Asked({ request }: { request: PublicFileRequest }) {
  return (
    <header
      className="flex flex-col items-center px-4 pb-6 text-center"
      data-calm-sea
    >
      <p className="text-muted-foreground text-sm">
        {m.request_from({ name: request.requester ?? "" })}
      </p>
      <h1 className="mt-1 text-balance text-2xl leading-tight tracking-tight wrap-anywhere">
        {request.title}
      </h1>
      <p className="mt-1.5 text-muted-foreground text-sm">
        {request.accepts.length > 0 && (
          <>
            {m.request_accepts({ types: typeNames(request.accepts) })}
            {" · "}
          </>
        )}
        {expiryLabel(request.expires_at)}
      </p>
      {request.message && (
        <p className="mt-2.5 whitespace-pre-line text-pretty text-sm leading-relaxed wrap-anywhere">
          {request.message}
        </p>
      )}
    </header>
  );
}

function Sent({
  files,
  onAgain,
  request,
}: {
  files: FileEntry[];
  onAgain: () => void;
  request: PublicFileRequest;
}) {
  const [first] = files;
  const bytes = files.reduce((sum, { file }) => sum + file.size, 0);
  const last = request.deposits_remaining === 1;
  return (
    <Panel>
      <PanelTop>
        <DropZone
          disabled
          failed={false}
          held={null}
          onClick={onAgain}
          progress={100}
        />
        <PanelHeading
          title={m.request_sent_title({ name: request.requester ?? "" })}
        >
          <p>
            {files.length > 1
              ? m.share_file_count({ count: files.length })
              : first?.file.name}
            {" · "}
            {formatBytes(bytes)}
          </p>
        </PanelHeading>
      </PanelTop>
      {!last && (
        <PanelBase>
          <PanelButton
            label={m.request_send_more()}
            onClick={onAgain}
            variant="secondary"
          />
        </PanelBase>
      )}
    </Panel>
  );
}

function useLanded(done: boolean): boolean {
  const reduced = useReducedMotion();
  const [landed, setLanded] = useState(false);
  useEffect(() => {
    if (!done) {
      return;
    }
    const timer = setTimeout(() => setLanded(true), reduced ? 0 : LANDING_MS);
    return () => {
      clearTimeout(timer);
      setLanded(false);
    };
  }, [done, reduced]);
  return landed;
}
