import { useQuery } from "@tanstack/react-query";
import type { components } from "@tessera/api/schema";
import { ShareKey, openBytes, ready } from "@tessera/crypto";
import { toast } from "@tessera/ui/components/toast";
import { formatBytes } from "@tessera/ui/lib/format";
import { languageExtension, languageLabel } from "@tessera/upload/languages";
import { Eye } from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { useLineLink } from "@/components/code-view/use-line-link";
import { DotReveal } from "@/components/dots/dot-reveal";
import {
  Panel,
  PanelTop,
  PanelHeading,
  PanelSkeleton,
  PanelBase,
} from "@/components/panel";
import type { PanelWidth } from "@/components/panel";
import { PanelButton } from "@/components/panel-button";
import { useShareTicket } from "@/hooks/use-share";
import { buildTransferUrl } from "@/lib/api/share";
import type { OpenedFile, OpenedShare } from "@/lib/download/encrypted";
import {
  baseName,
  openShare,
  openedFileBlob,
  openedFileStream,
} from "@/lib/download/encrypted";
import { canSaveStreams, openSaveTarget } from "@/lib/download/save-stream";
import { zipLength, zipStream } from "@/lib/download/zip";
import { parseLineFragment } from "@/lib/line-link";
import * as m from "@/paraglide/messages";
import { FileHero, TileHero } from "@/routes/_site/-components/file-tile";

import { CopyButton } from "./copy-button";
import { DownloadButton } from "./download-button";
import { FileList } from "./file-list";
import { PreviewPlaceholder } from "./file-previews/preview-placeholder";
import { resolveFilePreview } from "./file-previews/registry";
import type { FilePreviewComponent } from "./file-previews/types";
import { OneTimeNotice } from "./one-time-notice";
import { ShareTerms } from "./share-terms";
import { StatusCard } from "./status-card";
import { TextPreview } from "./text-preview";
import type { TextContent } from "./use-text-content";
import { useTextContent } from "./use-text-content";
import { viewedKindOf } from "./viewed-file";

type PublicShare = components["schemas"]["PublicShareResponse"];

/**
 * Past this a preview would hold too much in memory: the whole file is opened
 * before it can be shown, unlike a download, which streams.
 */
const MAX_PREVIEW_BYTES = 20 * 1024 * 1024;

/**
 * An end-to-end encrypted share. Everything the server cannot read is
 * opened here: the title, file names, a note, and each file as it downloads.
 * Several files are packed into a zip here too, since the server will not
 * archive sealed files.
 *
 * `passwordKey` is the key a password derived, for `encryption=password`.
 * Otherwise the key is the link's fragment, which never reached the server.
 */
export function EncryptedShare({
  code,
  data,
  password,
  passwordKey,
}: {
  code: string;
  data: PublicShare;
  password?: string;
  passwordKey?: ShareKey;
}) {
  const wasm = useQuery({
    queryFn: async () => {
      await ready();
      return true;
    },
    queryKey: ["crypto-ready"],
    staleTime: Number.POSITIVE_INFINITY,
  });

  const opened = useMemo(() => {
    if (!wasm.data) {
      return;
    }
    return openWithKey(data, passwordKey);
  }, [wasm.data, data, passwordKey]);

  if (wasm.isError) {
    return (
      <StatusCard
        description={m.share_decrypt_failed()}
        mark="key"
        title={m.share_bad_key_title()}
      />
    );
  }
  if (!opened) {
    return <PanelSkeleton />;
  }
  if (opened.status === "missing") {
    return (
      <StatusCard
        description={m.share_needs_full_link_description()}
        mark="link"
        title={m.share_needs_full_link_title()}
      />
    );
  }
  if (opened.status === "wrong") {
    return (
      <StatusCard
        description={m.share_bad_key_description()}
        mark="key"
        title={m.share_bad_key_title()}
      />
    );
  }

  const Opened = data.kind === "text" ? SealedText : SealedFiles;
  return (
    <Opened
      code={code}
      data={data}
      opened={opened.share}
      password={password}
      shareKey={opened.key}
      keyInFragment={!passwordKey}
    />
  );
}

type Opening =
  | { status: "missing" }
  | { status: "wrong" }
  | { status: "open"; key: ShareKey; share: OpenedShare };

/** The key and what it opens, or why there is nothing to open. */
function openWithKey(data: PublicShare, passwordKey?: ShareKey): Opening {
  let key = passwordKey;
  if (!key) {
    const fragment = window.location.hash.slice(1);
    // Lines alone: the key was cut off, by someone used to other shares
    if (!fragment || parseLineFragment(fragment)) {
      return { status: "missing" };
    }
    try {
      key = ShareKey.parse(fragment);
    } catch {
      return { status: "wrong" };
    }
  }
  try {
    return { key, share: openShare(key, data), status: "open" };
  } catch {
    return { status: "wrong" };
  }
}

interface OpenedProps {
  code: string;
  data: PublicShare;
  /** The link holds the key, so the address is not free to point at lines. */
  keyInFragment: boolean;
  opened: OpenedShare;
  password?: string;
  shareKey: ShareKey;
}

/**
 * A note. A one-time one waits for a click: fetching it spends the only
 * retrieval, the same as a plain share's.
 */
function SealedText({
  code,
  data,
  keyInFragment,
  opened,
  password,
  shareKey,
}: OpenedProps) {
  const oneTime = data.uses_remaining === 1;
  const [requested, setRequested] = useState(false);
  const hidden = oneTime && !requested;
  const ticket = useShareTicket(code, password, !hidden);
  const link = useLineLink({ keyInFragment });
  const { blob, content, failed } = useSealedText({
    code,
    opened,
    shareKey,
    ticket: ticket.data?.ticket,
  });
  const spoken =
    content.status === "ready" ? content.language : opened.language;
  const language =
    spoken && spoken !== "plaintext" ? languageLabel(spoken) : null;
  const copyable =
    !ticket.isError &&
    (content.status === "loading" || content.status === "ready");

  return (
    <Panel width={sealedTextWidth(hidden, language !== null)}>
      <PanelTop>
        {hidden && <TileHero mark="note" />}
        <PanelHeading title={opened.title || m.share_untitled_text()}>
          {language && <p>{language}</p>}
        </PanelHeading>
        {!hidden && (
          <TextPreview
            content={ticket.isError ? { status: "error" } : content}
            errorMessage={failed ? m.share_decrypt_failed() : undefined}
            link={link}
          />
        )}
      </PanelTop>
      <PanelBase>
        {hidden && (
          <>
            <OneTimeNotice>{m.share_one_time_text()}</OneTimeNotice>
            <PanelButton
              icon={<Eye />}
              label={m.share_view_text()}
              onClick={() => setRequested(true)}
            />
          </>
        )}
        {!hidden && copyable && (
          <div className="grid grid-cols-2 gap-2">
            <CopyButton
              text={content.status === "ready" ? content.code : null}
            />
            <DownloadButton
              onClick={() =>
                blob && downloadBlob(noteName(opened, code, spoken), blob)
              }
              secondary
              state={blob ? "idle" : "preparing"}
            />
          </div>
        )}
        <ShareTerms
          encrypted
          expiresAt={data.expires_at}
          usesRemaining={data.uses_remaining}
        />
      </PanelBase>
    </Panel>
  );
}

function sealedTextWidth(hidden: boolean, isCode: boolean): PanelWidth {
  if (hidden) {
    return "narrow";
  }
  return isCode ? "code" : "text";
}

/** What a note is saved as, the way the server names one it can read. */
function noteName(
  { title }: OpenedShare,
  code: string,
  language = "plaintext"
): string {
  const stem = baseName(title?.trim() ?? "") || code;
  return /[^.]\.[^.]+$/u.test(stem)
    ? stem
    : `${stem}.${languageExtension(language)}`;
}

/** A sealed note, fetched whole and opened here: `/raw` will not serve it. */
function useSealedText({
  code,
  opened,
  shareKey,
  ticket,
}: {
  code: string;
  opened: OpenedShare;
  shareKey: ShareKey;
  ticket?: string;
}): { blob?: Blob; content: TextContent; failed: boolean } {
  const text = useQuery({
    enabled: ticket !== undefined,
    queryFn: async () => {
      const response = await fetch(
        buildTransferUrl(code, "download", ticket as string)
      );
      if (!response.ok) {
        throw new Error(`download failed: ${response.status}`);
      }
      const sealed = new Uint8Array(await response.arrayBuffer());
      return new Blob([openBytes(shareKey, sealed) as BlobPart], {
        type: "text/plain;charset=utf-8",
      });
    },
    queryKey: ["sealed-text", code],
    staleTime: Number.POSITIVE_INFINITY,
  });
  const url = useObjectUrl(text.data);
  const content = useTextContent({
    language: opened.language,
    name: opened.title,
    sizeBytes: text.data?.size,
    url,
  });
  return {
    blob: text.data,
    content: text.isError ? { status: "error" } : content,
    failed: text.isError,
  };
}

/** Which preview a file gets, if any. Kept in an object so the component is not made during render. */
function previewFor(
  file: OpenedFile | undefined,
  several: boolean,
  oneTime: boolean
) {
  if (!file || several || oneTime || file.plainBytes > MAX_PREVIEW_BYTES) {
    return null;
  }
  const name = baseName(file.path);
  if (viewedKindOf(name, file.plainBytes) === "code") {
    return { Component: null, file };
  }
  const Component = resolveFilePreview(name);
  return Component ? { Component, file } : null;
}

function SealedFiles({
  code,
  data,
  keyInFragment,
  opened,
  password,
  shareKey,
}: OpenedProps) {
  const oneTime = data.uses_remaining === 1;
  const [single] = opened.files;
  const several = opened.files.length > 1;
  const preview = previewFor(single, several, oneTime);
  const ticket = useShareTicket(code, password, preview !== null);
  const [busy, setBusy] = useState(false);
  const shown = useOpenedFile({
    code,
    file: preview?.file,
    shareKey,
    ticket: ticket.data?.ticket,
  });
  const text = useShownText(preview, shown, ticket.isError);
  const link = useLineLink({ keyInFragment });

  // Spends the retrieval on the first download, not on page load
  const getTicket = async () => {
    const held = ticket.data?.ticket;
    if (held) {
      return held;
    }
    const fetched = await ticket.refetch();
    if (!fetched.data) {
      throw new Error("no ticket");
    }
    return fetched.data.ticket;
  };

  const handleDownloadFile = (file: OpenedFile) =>
    saveFile(
      baseName(file.path),
      file.plainBytes,
      () => openedFileStream(code, shareKey, file, getTicket),
      () => openedFileBlob(code, shareKey, file, getTicket),
      setBusy
    );

  const handleDownloadAll = () => {
    const entries = opened.files.map((file) => ({
      name: file.path,
      open: () => openedFileStream(code, shareKey, file, getTicket),
      size: file.plainBytes,
    }));
    const stream = () => Promise.resolve(zipStream(entries));
    return saveFile(
      `${opened.title || code}.zip`,
      zipLength(entries),
      stream,
      async () => {
        const zipped = await stream();
        return new Blob([await new Response(zipped).arrayBuffer()]);
      },
      setBusy
    );
  };

  const handleDownloadListed = (id: string) => {
    const file = opened.files.find((entry) => String(entry.index) === id);
    if (file) {
      handleDownloadFile(file);
    }
  };

  return (
    <Panel width={sealedFilesWidth(preview, several)}>
      <PanelTop>
        {!text && (
          <SealedFront
            failed={ticket.isError}
            launched={busy}
            opened={shown}
            preview={preview}
            single={several ? undefined : single}
          />
        )}
        <PanelHeading title={filesTitle(opened)}>
          <p>{filesDetails(opened)}</p>
        </PanelHeading>
        {text && <TextPreview content={text} link={link} />}
      </PanelTop>
      <PanelBase>
        {several && (
          <FileList
            disabled={busy}
            files={opened.files.map((file) => ({
              id: String(file.index),
              path: file.path,
              sizeBytes: file.plainBytes,
            }))}
            onDownload={handleDownloadListed}
          />
        )}
        {oneTime && <OneTimeNotice>{m.share_one_time_file()}</OneTimeNotice>}
        {single && (
          <div className="grid auto-cols-fr gap-2 has-[>button~button]:grid-cols-2">
            {text && (
              <CopyButton text={text.status === "ready" ? text.code : null} />
            )}
            <DownloadButton
              all={several}
              onClick={() =>
                several ? handleDownloadAll() : handleDownloadFile(single)
              }
              secondary={text !== null}
              state={busy ? "decrypting" : "idle"}
            />
          </div>
        )}
        <ShareTerms
          encrypted
          expiresAt={data.expires_at}
          usesRemaining={data.uses_remaining}
        />
      </PanelBase>
    </Panel>
  );
}

function filesTitle(opened: OpenedShare): string {
  const [single] = opened.files;
  if (opened.title) {
    return opened.title;
  }
  return opened.files.length === 1 && single
    ? baseName(single.path)
    : m.share_file_count({ count: opened.files.length });
}

/** What the title leaves out: how many files or which one, and how big. */
function filesDetails(opened: OpenedShare): string {
  const [first] = opened.files;
  const total = opened.files.reduce((sum, file) => sum + file.plainBytes, 0);
  const parts = [formatBytes(total)];
  if (opened.title && first) {
    parts.unshift(
      opened.files.length > 1
        ? m.share_file_count({ count: opened.files.length })
        : baseName(first.path)
    );
  }
  return parts.join(" · ");
}

function sealedFilesWidth(
  preview: ReturnType<typeof previewFor>,
  several: boolean
): PanelWidth {
  if (preview && !preview.Component) {
    return "code";
  }
  return preview || several ? "media" : "narrow";
}

/**
 * The source file on the page. `null` when the share is something else, or
 * when a file named like source code has something else inside.
 */
function useShownText(
  preview: ReturnType<typeof previewFor>,
  opened: { failed: boolean; url?: string },
  failed: boolean
): TextContent | null {
  const isCode = preview !== null && preview.Component === null;
  const text = useTextContent({
    name: preview && baseName(preview.file.path),
    url: isCode ? opened.url : undefined,
  });
  const unreadable = failed || opened.failed || text.status === "binary";
  return isCode && !unreadable ? text : null;
}

/** What is above the name: a preview, or an icon when there is none. */
function SealedFront({
  failed,
  launched,
  opened,
  preview,
  single,
}: {
  /** The ticket was refused. */
  failed: boolean;
  /** The download is under way. */
  launched: boolean;
  opened: { failed: boolean; url?: string };
  preview: ReturnType<typeof previewFor>;
  /** Unset when there are several. */
  single?: OpenedFile;
}) {
  if (!single) {
    return <TileHero launched={launched} mark="archive" />;
  }
  const name = baseName(single.path);
  return preview?.Component && !failed ? (
    <SealedPreview
      Component={preview.Component}
      launched={launched}
      name={name}
      opened={opened}
    />
  ) : (
    <FileHero filename={name} launched={launched} />
  );
}

/** One file opened into memory, for the page to show. */
function useOpenedFile({
  code,
  file,
  shareKey,
  ticket,
}: {
  code: string;
  file?: OpenedFile;
  shareKey: ShareKey;
  ticket?: string;
}): { failed: boolean; url?: string } {
  const blob = useQuery({
    enabled: ticket !== undefined && file !== undefined,
    queryFn: () =>
      openedFileBlob(code, shareKey, file as OpenedFile, () =>
        Promise.resolve(ticket as string)
      ),
    queryKey: ["sealed-preview", code, file?.index],
    staleTime: Number.POSITIVE_INFINITY,
  });
  return { failed: blob.isError, url: useObjectUrl(blob.data) };
}

/** An opened file, shown the way a plain share's preview is. */
function SealedPreview({
  Component,
  launched,
  name,
  opened,
}: {
  Component: FilePreviewComponent;
  /** The download is under way. */
  launched: boolean;
  name: string;
  opened: { failed: boolean; url?: string };
}) {
  if (opened.failed) {
    return (
      <>
        <FileHero filename={name} />
        <p className="px-4 pt-4 text-destructive text-sm sm:px-5">
          {m.share_decrypt_failed()}
        </p>
      </>
    );
  }
  if (!opened.url) {
    return <PreviewPlaceholder />;
  }
  return (
    <DotReveal launched={launched}>
      <Component filename={name} url={opened.url} />
    </DotReveal>
  );
}

function useObjectUrl(blob: Blob | undefined) {
  const [url, setUrl] = useState<string>();
  useEffect(() => {
    if (!blob) {
      return;
    }
    const next = URL.createObjectURL(blob);
    // The URL has to be revoked by the effect that made it, so it lives in
    // state rather than a memo that Strict Mode's second run would outlive.
    // oxlint-disable-next-line react/set-state-in-effect -- see the line above
    setUrl(next);
    return () => URL.revokeObjectURL(next);
  }, [blob]);
  return url;
}

/**
 * Streams to a file the visitor picks when the browser can, and otherwise
 * opens the whole thing in memory and hands it over as a blob. Called straight
 * from the click, before any other `await`, for the save picker's sake.
 */
async function saveFile(
  name: string,
  size: number,
  stream: () => Promise<ReadableStream<Uint8Array>>,
  blob: () => Promise<Blob>,
  setBusy: (busy: boolean) => void
) {
  try {
    if (canSaveStreams()) {
      const target = await openSaveTarget(name, size);
      if (!target) {
        return;
      }
      setBusy(true);
      let source: ReadableStream<Uint8Array>;
      try {
        source = await stream();
      } catch (error) {
        await target.cancel();
        throw error;
      }
      await target.write(source);
      return;
    }
    setBusy(true);
    downloadBlob(name, await blob());
  } catch (error) {
    if (!(error instanceof DOMException && error.name === "AbortError")) {
      toast.add({
        description: m.share_decrypt_failed(),
        title: m.share_join_failed_title(),
        type: "error",
      });
    }
  } finally {
    setBusy(false);
  }
}

function downloadBlob(name: string, blob: Blob) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}
