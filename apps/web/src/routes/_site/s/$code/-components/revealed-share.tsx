import type { components } from "@tessera/api/schema";
import { formatBytes } from "@tessera/ui/lib/format";
import { languageFromPath, languageLabel } from "@tessera/upload/languages";
import { Eye } from "lucide-react";
import { useEffect, useState } from "react";

import { useLineLink } from "@/components/code-view/use-line-link";
import { DotReveal } from "@/components/dots/dot-reveal";
import { Panel, PanelTop, PanelHeading, PanelBase } from "@/components/panel";
import type { PanelWidth } from "@/components/panel";
import { PanelButton } from "@/components/panel-button";
import { useJoinedDownload } from "@/hooks/use-joined-download";
import { useShareTicket } from "@/hooks/use-share";
import { buildThumbnailUrl, buildTransferUrl } from "@/lib/api/share";
import { linesIn } from "@/lib/line-link";
import * as m from "@/paraglide/messages";
import { splitPath } from "@/routes/_site/-components/file-kind";
import { FileHero, TileHero } from "@/routes/_site/-components/file-tile";

import { AddToShare } from "./add-to-share";
import { CopyButton } from "./copy-button";
import { DownloadButton } from "./download-button";
import type { DownloadState } from "./download-button";
import { EditFiles } from "./edit-files";
import { FileList } from "./file-list";
import { PreviewPlaceholder } from "./file-previews/preview-placeholder";
import { resolveFilePreview } from "./file-previews/registry";
import type { FilePreviewComponent } from "./file-previews/types";
import { FileViewer } from "./file-viewer";
import { Gallery } from "./gallery";
import { OneTimeNotice } from "./one-time-notice";
import { OwnerBar } from "./owner-bar";
import { ShareTerms } from "./share-terms";
import { TextPreview } from "./text-preview";
import { useAdding } from "./use-adding";
import type { Adding } from "./use-adding";
import { SHARES_PHOTOS } from "./use-picture";
import type { TextContent } from "./use-text-content";
import { useTextContent } from "./use-text-content";
import { viewedKindOf } from "./viewed-file";
import type { ViewedFile } from "./viewed-file";

type PublicShare = components["schemas"]["PublicShareResponse"];

/** How long the button says the download started before it can be pressed again as "Download". */
const STARTED_MS = 4000;
/** A photo without a thumbnail stands in for itself up to this size. */
const MAX_TILE_BYTES = 6 * 1024 * 1024;

/**
 * What the panel should render for this share. Resolved once,
 * synchronously, from metadata already on hand, so deciding whether to
 * auto-fetch a preview needs no network round trip.
 */
type PreviewPlan =
  | { type: "text" }
  /** One source file, read the way a note is. */
  | { type: "code" }
  | { type: "file"; Component: FilePreviewComponent }
  /** Several files, at least one of which the page can show. */
  | { type: "gallery" }
  | { type: "none" };

/**
 * This is the last retrieval left (burn after reading, or one remaining).
 *
 * A preview needs a ticket, and a ticket spends a retrieval: auto-previewing would use
 * it up as the page opens, and a previewed image can be saved with a right click, so
 * "download once" would mean nothing. These shares wait for an explicit click.
 */
function isLastRetrieval(data: PublicShare): boolean {
  return data.uses_remaining === 1;
}

function resolvePreviewPlan(data: PublicShare): PreviewPlan {
  if (data.kind === "text") {
    return { type: "text" };
  }
  if (isLastRetrieval(data)) {
    return { type: "none" };
  }
  if (data.files.length > 1) {
    const shows = data.files.some((file) =>
      viewedKindOf(file.filename ?? "", file.size_bytes)
    );
    return { type: shows ? "gallery" : "none" };
  }
  const [file] = data.files;
  const filename = file?.filename;
  const Component = filename ? resolveFilePreview(filename) : null;
  if (filename && viewedKindOf(filename, file.size_bytes) === "code") {
    return { type: "code" };
  }
  return Component ? { Component, type: "file" } : { type: "none" };
}

export function RevealedShare({
  code,
  data,
  password,
}: {
  code: string;
  data: PublicShare;
  password?: string;
}) {
  const plan = resolvePreviewPlan(data);
  const oneTime = isLastRetrieval(data);
  const {
    failed,
    onDownload,
    onDownloadOne,
    onReveal,
    requested,
    state,
    ticket,
  } = useDownload({ code, data, password, plan });
  // One-time text fetches its ticket only on "View text", with no download button
  // before that: downloading would spend the one retrieval and show nothing.
  const files = viewedFiles(code, data, ticket.data?.ticket);
  const photos = files.filter(isPhoto);
  const [viewing, setViewing] = useState(() => linkedFile(data));
  const textHidden = plan.type === "text" && oneTime && !requested;
  const listed = listedFiles(data, photos);
  const adding = useAdding(code, password);
  const [editing, setEditing] = useState(false);
  const handleSave = async (file: ViewedFile, held: File | null) => {
    if (!(await sharedPhoto(held))) {
      onDownloadOne(file.id);
    }
  };
  const text = useShownText({
    code,
    data,
    failed: ticket.isError,
    plan: textHidden ? { type: "none" } : plan,
    ticket: ticket.data?.ticket,
  });

  return (
    <Panel width={widthOf(data, plan, textHidden)}>
      <PanelTop>
        {textHidden && <TileHero mark="note" />}
        {data.kind !== "text" && !text && (
          <FileFront
            code={code}
            failed={ticket.isError}
            files={data.files}
            onOpen={setViewing}
            photos={photos}
            launched={state === "started"}
            plan={plan}
            ticket={ticket.data?.ticket}
          />
        )}
        <PanelHeading message={data.message} title={titleOf(data)}>
          <p>{detailsOf(data)}</p>
        </PanelHeading>
        {text && <SharedText content={text} />}
      </PanelTop>

      <PanelBase>
        {editing ? (
          <EditFiles adding={adding} code={code} files={data.files} />
        ) : (
          <FileList
            files={listed}
            onDownload={ticket.data ? onDownloadOne : undefined}
            onOpen={files.length > 0 ? setViewing : undefined}
          />
        )}
        <Notices
          failed={failed}
          file={!textHidden}
          oneTime={oneTime && !text}
        />
        {textHidden ? (
          <PanelButton
            icon={<Eye />}
            label={m.share_view_text()}
            onClick={onReveal}
          />
        ) : (
          <SaveButtons
            onDownload={onDownload}
            several={data.files.length > 1}
            state={state}
            text={text ?? undefined}
          />
        )}
        <Upkeep
          adding={adding}
          data={data}
          editing={editing}
          onEdit={setEditing}
        />
        <ShareTerms
          expiresAt={data.expires_at}
          usesRemaining={data.uses_remaining}
        />
      </PanelBase>
      {viewing !== null && files.length > 0 && (
        <FileViewer
          files={files}
          onClosed={() => setViewing(null)}
          onSave={handleSave}
          originOf={(id) =>
            document.querySelector<HTMLElement>(`[data-photo="${id}"]`)
          }
          startId={viewing}
        />
      )}
    </Panel>
  );
}

/** What a share that lives on takes besides being downloaded: more files, and its owner's care. */
function Upkeep({
  adding,
  data,
  editing,
  onEdit,
}: {
  adding: Adding;
  data: PublicShare;
  editing: boolean;
  onEdit: (editing: boolean) => void;
}) {
  const owned = data.yours && (data.space || data.contributions);
  if (!(owned || data.contributions)) {
    return null;
  }
  return (
    <>
      <AddToShare adding={adding} yours={data.yours} />
      {owned && <OwnerBar code={data.code} editing={editing} onEdit={onEdit} />}
    </>
  );
}

/** The file the address points at the lines of, in a share of several. */
function linkedFile({ files }: PublicShare): string | null {
  const place = linesIn(window.location.href, false)?.file;
  return (place && files[place - 1]?.id) || null;
}

/**
 * The text on the page, a note's or a source file's. `null` when there is
 * none, or when a file named like source code has something else inside.
 */
function useShownText({
  code,
  data,
  failed,
  plan,
  ticket,
}: {
  code: string;
  data: PublicShare;
  /** The ticket was refused. */
  failed: boolean;
  plan: PreviewPlan;
  ticket?: string;
}): TextContent | null {
  const isCode = plan.type === "code";
  const shown = isCode || plan.type === "text";
  const source = isCode ? "download" : "raw";
  const read = useTextContent({
    language: data.language,
    name: data.files[0]?.filename ?? data.title,
    sizeBytes: data.size_bytes,
    url: shown && ticket ? buildTransferUrl(code, source, ticket) : undefined,
  });
  if (!shown) {
    return null;
  }
  const text: TextContent = failed ? { status: "error" } : read;
  const unreadable = text.status === "binary" || text.status === "error";
  return isCode && unreadable ? null : text;
}

function SharedText({ content }: { content: TextContent }) {
  return <TextPreview content={content} link={useLineLink()} />;
}

/** What to know before pressing the button, or after it did nothing. */
function Notices({
  failed,
  file,
  oneTime,
}: {
  failed: boolean;
  file: boolean;
  oneTime: boolean;
}) {
  return (
    <>
      {oneTime && (
        <OneTimeNotice>
          {file ? m.share_one_time_file() : m.share_one_time_text()}
        </OneTimeNotice>
      )}
      {failed && (
        <p className="text-destructive text-sm" role="alert">
          {m.share_join_failed_title()}
        </p>
      )}
    </>
  );
}

/**
 * Hands a photo to the phone's own sheet, the only way for a page to put one in
 * the photo library. False when that is not possible and it has to be downloaded.
 */
async function sharedPhoto(held: File | null): Promise<boolean> {
  if (!(SHARES_PHOTOS && held && navigator.canShare({ files: [held] }))) {
    return false;
  }
  try {
    await navigator.share({ files: [held] });
    return true;
  } catch (error) {
    // Closed without choosing: not a reason to download it instead
    return error instanceof DOMException && error.name === "AbortError";
  }
}

/** The photos are on show above, so the list is for what is not. */
function listedFiles(data: PublicShare, photos: ViewedFile[]) {
  if (data.files.length < 2) {
    return [];
  }
  return data.files
    .map((file) => ({
      addedBy: file.added_by ?? undefined,
      id: file.id,
      path: file.filename ?? "",
      sizeBytes: file.size_bytes,
    }))
    .filter(({ id }) => !photos.some((photo) => photo.id === id));
}

function isPhoto({ kind }: ViewedFile): boolean {
  return kind === "image" || kind === "svg" || kind === "video";
}

/** The files the page can show. None before the ticket that lets it fetch them. */
function viewedFiles(
  code: string,
  data: PublicShare,
  ticket: string | undefined
): ViewedFile[] {
  if (!ticket || data.kind !== "file") {
    return [];
  }
  return data.files.flatMap((file, index) => {
    const { name } = splitPath(file.filename ?? "");
    const kind = viewedKindOf(name, file.size_bytes);
    if (!kind) {
      return [];
    }
    const url = buildTransferUrl(code, "download", ticket, file.id);
    const itself =
      kind === "image" && file.size_bytes <= MAX_TILE_BYTES ? url : undefined;
    return {
      addedBy: file.added_by ?? undefined,
      id: file.id,
      kind,
      name,
      place: index + 1,
      thumb: file.has_preview
        ? buildThumbnailUrl(code, file.id, ticket)
        : itself,
      url,
    };
  });
}

/** Copy leads when there is text to copy, or some on its way; Download steps back beside it. */
function SaveButtons({
  onDownload,
  several,
  state,
  text,
}: {
  onDownload: () => void;
  several: boolean;
  state: DownloadState;
  text?: TextContent;
}) {
  const copyable = text?.status === "loading" || text?.status === "ready";
  return (
    <div className="grid auto-cols-fr gap-2 has-[>button~button]:grid-cols-2">
      {copyable && (
        <CopyButton text={text.status === "ready" ? text.code : null} />
      )}
      <DownloadButton
        all={several}
        onClick={onDownload}
        secondary={copyable}
        state={state}
      />
    </div>
  );
}

/** The ticket this share is fetched with, and what the download button does and says. */
function useDownload({
  code,
  data,
  password,
  plan,
}: {
  code: string;
  data: PublicShare;
  password?: string;
  plan: PreviewPlan;
}) {
  const [manualRequested, setManualRequested] = useState(false);
  const [started, setStarted] = useState(false);
  const ticket = useShareTicket(
    code,
    password,
    (plan.type !== "none" && !isLastRetrieval(data)) || manualRequested
  );
  const joined = useJoinedDownload(code, data);

  useEffect(() => {
    if (plan.type === "none" && manualRequested && ticket.data) {
      window.location.href = buildTransferUrl(
        code,
        "download",
        ticket.data.ticket
      );
      // oxlint-disable-next-line react/set-state-in-effect -- reports the navigation above, which has no event of its own
      setStarted(true);
    }
  }, [plan.type, manualRequested, ticket.data, code]);

  useEffect(() => {
    if (!started) {
      return;
    }
    const timer = setTimeout(() => setStarted(false), STARTED_MS);
    return () => clearTimeout(timer);
  }, [started]);

  const download = (value: string) => {
    window.location.href = buildTransferUrl(code, "download", value);
    setStarted(true);
  };

  const handleDownload = async () => {
    if (joined.available && (await joined.start())) {
      return;
    }
    if (ticket.data) {
      download(ticket.data.ticket);
      return;
    }
    setManualRequested(true);
    // After a failure the query is already enabled, so only a refetch tries again.
    if (ticket.isError) {
      const retried = await ticket.refetch();
      // With nothing to preview, the effect above starts the download
      if (retried.data && plan.type !== "none") {
        download(retried.data.ticket);
      }
    }
  };

  return {
    failed: manualRequested && ticket.isError && !ticket.isFetching,
    onDownload: handleDownload,
    onDownloadOne: (id: string) => {
      if (ticket.data) {
        window.location.href = buildTransferUrl(
          code,
          "download",
          ticket.data.ticket,
          id
        );
      }
    },
    onReveal: () => setManualRequested(true),
    requested: manualRequested,
    state: downloadState(ticket.isFetching, joined.joining, started),
    ticket,
  };
}

/** What is above the name: a file's preview, or an icon when there is none. */
function FileFront({
  code,
  failed,
  files,
  launched,
  onOpen,
  photos,
  plan,
  ticket,
}: {
  code: string;
  failed: boolean;
  files: PublicShare["files"];
  /** The download just started. */
  launched: boolean;
  onOpen: (id: string) => void;
  photos: ViewedFile[];
  plan: PreviewPlan;
  ticket?: string;
}) {
  const [file] = files;
  if (!file) {
    return null;
  }
  if (photos.length > 0 && files.length > 1) {
    return (
      <DotReveal launched={launched}>
        <Gallery files={photos} onOpen={onOpen} />
      </DotReveal>
    );
  }
  if (files.length > 1) {
    return <TileHero launched={launched} mark="archive" />;
  }
  const filename = file.filename ?? "";
  if (plan.type !== "file" || failed) {
    return <FileHero filename={filename} launched={launched} />;
  }
  return ticket ? (
    <DotReveal launched={launched}>
      <plan.Component
        filename={filename}
        url={buildTransferUrl(code, "download", ticket)}
      />
    </DotReveal>
  ) : (
    <PreviewPlaceholder />
  );
}

function widthOf(
  data: PublicShare,
  plan: PreviewPlan,
  textHidden: boolean
): PanelWidth {
  if (plan.type === "code") {
    return "code";
  }
  if (plan.type === "text" && !textHidden) {
    return codeLanguage(data) ? "code" : "text";
  }
  if (plan.type === "gallery") {
    const photos = data.files.filter(({ filename, size_bytes: size }) =>
      ["image", "svg", "video"].includes(
        viewedKindOf(filename ?? "", size) ?? ""
      )
    );
    return photos.length > 4 ? "gallery" : "media";
  }
  return plan.type === "file" || data.files.length > 1 ? "media" : "narrow";
}

function downloadState(
  preparing: boolean,
  joining: boolean,
  started: boolean
): DownloadState {
  if (joining) {
    return "joining";
  }
  if (preparing) {
    return "preparing";
  }
  return started ? "started" : "idle";
}

/**
 * With no title or file name (most pasted code), build a name from the language,
 * which says more than "Untitled share". Several files go by their number: the
 * first one's name would suggest it is the only one.
 */
function titleOf(data: PublicShare): string {
  if (!data.title && data.files.length > 1) {
    return m.share_file_count({ count: data.files.length });
  }
  const named = data.title || data.files[0]?.filename;
  if (named) {
    return named;
  }
  if (data.kind !== "text") {
    return m.share_untitled();
  }
  const language = codeLanguage(data);
  return language
    ? m.share_untitled_code({ language })
    : m.share_untitled_text();
}

/** What the title leaves out: how many files, which one, what language, how big. */
function detailsOf(data: PublicShare): string {
  const [first] = data.files;
  const parts: (string | null | undefined)[] = [];
  if (data.title) {
    parts.push(
      data.files.length > 1
        ? m.share_file_count({ count: data.files.length })
        : (first?.filename ?? codeLanguage(data))
    );
  } else if (data.files.length === 1) {
    parts.push(codeLanguage(data));
  }
  if (typeof data.size_bytes === "number") {
    parts.push(formatBytes(data.size_bytes));
  }
  return parts.filter(Boolean).join(" · ");
}

function codeLanguage(data: PublicShare): string | null {
  const language =
    data.language ?? languageFromPath(data.files[0]?.filename ?? "");
  return language && language !== "plaintext" ? languageLabel(language) : null;
}
