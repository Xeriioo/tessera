import { sealedSize } from "@tessera/crypto";
import { stripMetadata } from "@tessera/metadata";

import { request } from "./context";
import type { Context } from "./context";
import type { Sealing } from "./encryption";
import {
  prepareSealing,
  sealedBlob,
  sealedDetailsFor,
  sealedNameFor,
  sealedSource,
  sealedText,
} from "./encryption";
import { uploadResumable } from "./resumable";
import {
  createShare,
  deleteShare,
  putThumbnail,
  toResult,
  updateShare,
} from "./share-api";
import type {
  ShareAccess,
  ShareQuery,
  ShareResponse,
  UploadOptions,
  UploadResultData,
} from "./share-api";

export interface FileEntry {
  file: File;
  /** Relative path within the dropped/selected folder, `/`-separated, no leading slash. */
  path: string;
  /** Answering a request that lists what it expects: which of those this is. */
  item?: string;
}

export interface FileUploadPayload {
  type: "file";
  files: FileEntry[];
}

export interface PasteUploadPayload {
  type: "paste";
  content: string;
  /** Present when submitted from the code tab; absent for plain text. */
  language?: string;
  /** The file name of a pasted file, stored as the share title. */
  title?: string;
}

export interface LinkUploadPayload {
  type: "link";
  url: string;
}

export type UploadPayload =
  | FileUploadPayload
  | PasteUploadPayload
  | LinkUploadPayload;

export function upload(
  context: Context,
  payload: UploadPayload,
  options: UploadOptions = {}
): Promise<UploadResultData> {
  switch (payload.type) {
    case "file": {
      return uploadFile(context, payload, options);
    }
    case "paste": {
      return uploadPaste(context, payload, options);
    }
    case "link": {
      return uploadLink(context, payload, options);
    }
    default: {
      const exhaustiveCheck: never = payload;
      throw new Error(`Unsupported upload type: ${exhaustiveCheck}`);
    }
  }
}

async function uploadFile(
  context: Context,
  payload: FileUploadPayload,
  options: UploadOptions
): Promise<UploadResultData> {
  const { files } = payload;
  const total = files.length;
  // Files finished plus the current file's byte progress, as one overall percentage
  const reportProgress = (done: number, currentFilePercent: number) => {
    options.onProgress?.(((done + currentFilePercent / 100) / total) * 100);
  };

  const [first, ...rest] = files;
  if (!first) {
    throw new Error("No file selected");
  }

  // The folder name becomes the share title: the share page and the archive
  // download name both come from it, instead of one file inside the folder.
  const folderName = deriveFolderName(files);
  const title = folderName
    ? truncateChars(folderName, MAX_TITLE_CHARS)
    : undefined;
  const sealing =
    options.encryption && !options.request
      ? await prepareSealing(options.encryption)
      : undefined;
  // One file at a time, as it is sent: a folder of photos is not held in memory
  const firstFile = await cleaned(first.file, options);
  let share = await uploadOneFile(
    context,
    firstFile,
    sealing
      ? {
          ...sealing.query,
          sealed_details: title
            ? sealedDetailsFor(sealing.key, { title })
            : undefined,
          sealed_name: sealedNameFor(
            sealing.key,
            firstFile,
            first.path || first.file.name
          ),
        }
      : {
          filename: first.path || first.file.name,
          request: options.request?.code,
          item: options.request ? first.item : undefined,
          sender_name: options.request?.senderName,
          title,
        },
    {
      request: options.request,
      onProgress: (percent) => reportProgress(0, percent),
      signal: options.signal,
    },
    sealing
  );
  // Returned only on creation, never on later add_file responses, so keep it for reuse
  const managementToken = share.management_token ?? undefined;
  reportProgress(1, 0);
  // Made beside the transfers, one file at a time so a phone keeps its memory
  let thumbnails = Promise.resolve();
  const picture = (file: File, position: number) => {
    const make = options.thumbnail;
    if (sealing || !make || total < 2) {
      return;
    }
    const { code } = share;
    const previous = thumbnails;
    thumbnails = (async () => {
      await previous;
      const thumbnail = options.signal?.aborted ? null : await make(file);
      if (thumbnail) {
        await putThumbnail(context, code, position, thumbnail, {
          managementToken,
        });
      }
    })();
  };
  picture(first.file, 0);

  try {
    for (const [index, entry] of rest.entries()) {
      const done = index + 1;
      // Every file attaches to the same share, and progress must follow actual
      // completion order, so they cannot be sent in parallel.
      // oxlint-disable-next-line no-await-in-loop -- see the line above
      share = await addFileToShare(
        context,
        share.code,
        // oxlint-disable-next-line no-await-in-loop -- see the line above
        await cleaned(entry.file, options),
        { filename: entry.path || entry.file.name, item: entry.item },
        managementToken,
        {
          onProgress: (percent) => reportProgress(done, percent),
          signal: options.signal,
        },
        sealing
      );
      picture(entry.file, done);
      reportProgress(done + 1, 0);
    }
    await thumbnails;
    await presentAccessToken(context, share.code, sealing, managementToken);
  } catch (error) {
    await deleteShare(context, share.code, managementToken).catch(() => {
      // The original error is already being reported; a failed delete must not replace it
    });
    throw error;
  }

  const result = sealedResult(
    toResult(context, { ...share, management_token: managementToken ?? null }),
    sealing
  );
  return {
    ...result,
    fileName:
      folderName ?? (sealing ? first.path || first.file.name : result.fileName),
  };
}

export interface AddFilesOptions extends Omit<
  UploadOptions,
  "encryption" | "request"
> {
  /** The share's password, for a visitor adding to a share that has one. */
  password?: string;
  /** How a visitor calls themselves. Nobody checks it. */
  senderName?: string;
  /** Whose place the file takes, by its id. For one file, by the share's owner. */
  replaces?: string;
  /** Called as each file lands, so that a retry sends only the others. */
  onAdded?: (index: number) => void;
}

/**
 * Adds files to a share that exists, one after the other. What has arrived
 * stays when a later one fails: the share was whole before.
 */
export async function addFiles(
  context: Context,
  code: string,
  files: FileEntry[],
  options: AddFilesOptions = {}
): Promise<void> {
  const { password, replaces, senderName, thumbnail } = options;
  const total = files.length;
  for (const [index, entry] of files.entries()) {
    // oxlint-disable-next-line no-await-in-loop -- in the order they were chosen, one file in memory at a time
    const file = await cleaned(entry.file, options);
    // oxlint-disable-next-line no-await-in-loop -- see the line above
    const share = await uploadOneFile(
      context,
      file,
      {
        filename: entry.path || entry.file.name,
        replaces,
        sender_name: senderName,
      },
      {
        onProgress: (percent) =>
          options.onProgress?.(((index + percent / 100) / total) * 100),
        signal: options.signal,
      },
      undefined,
      `/api/v1/shares/${encodeURIComponent(code)}/files`,
      code,
      { password }
    );
    options.onAdded?.(index);
    // oxlint-disable-next-line no-await-in-loop -- see the line above
    const picture = share.added ? await thumbnail?.(file) : null;
    if (share.added && picture) {
      // oxlint-disable-next-line no-await-in-loop -- see the line above
      await putThumbnail(context, code, share.added, picture, { password });
    }
  }
  options.onProgress?.(100);
}

/** The file as it is to be sent: without its metadata when asked to be. */
function cleaned(file: File, options: UploadOptions): Promise<File> {
  return options.stripMetadata ? stripMetadata(file) : Promise.resolve(file);
}

/**
 * For a key from a password, sets the share's password to that key's access
 * token. `POST /shares` has nowhere to put it, so it follows creation; until
 * it lands the share is sealed but unlocked, which opens nothing without the
 * key, and a failure here deletes the share.
 */
async function presentAccessToken(
  context: Context,
  code: string,
  sealing: Sealing | undefined,
  managementToken: string | undefined
) {
  if (sealing?.accessToken) {
    await updateShare(
      context,
      code,
      { password: sealing.accessToken },
      managementToken
    );
  }
}

/** The link with its key, and whether the password can still change. */
function sealedResult(
  result: UploadResultData,
  sealing: Sealing | undefined
): UploadResultData {
  if (!sealing) {
    return result;
  }
  return {
    ...result,
    encrypted: true,
    hasPassword: sealing.accessToken !== undefined || result.hasPassword,
    passwordIsKey: sealing.accessToken !== undefined,
    shortUrl: sealing.fragment
      ? `${result.shortUrl}#${sealing.fragment}`
      : result.shortUrl,
  };
}

/** For a folder upload, show the folder's own name instead of one file inside it. */
function deriveFolderName(files: FileEntry[]): string | undefined {
  if (files.length < 2) {
    return;
  }
  const withRoot = files.find((entry) => entry.path.includes("/"));
  return withRoot?.path.split("/")[0];
}

function addFileToShare(
  context: Context,
  code: string,
  file: File,
  { filename, item }: { filename: string; item?: string },
  managementToken: string | undefined,
  options: UploadOptions,
  sealing: Sealing | undefined
): Promise<ShareResponse> {
  // An added file is sealed the way its share is; `encryption` is not repeated
  return uploadOneFile(
    context,
    file,
    sealing
      ? { sealed_name: sealedNameFor(sealing.key, file, filename) }
      : { filename, item },
    options,
    sealing,
    `/api/v1/shares/${encodeURIComponent(code)}/files`,
    code,
    { managementToken }
  );
}

/**
 * Where a single file is routed. Over this instance's single-request limit
 * (`max_upload_bytes` from `GET /capabilities`, the same value the server uses
 * as its body size limit) it cannot go in one `POST`, so it uses a resumable
 * session instead (`POST /uploads`, then `PATCH` or direct parts to the store).
 *
 * Both paths return the same `ShareResponse`, so callers need not know which
 * one ran.
 *
 * `existingCode` attaches to an existing share via `POST /uploads?code=`;
 * leave it `undefined` for a new share. `basePath` is used only by the
 * single-`POST` path.
 */
async function uploadOneFile(
  context: Context,
  file: File,
  query: ShareQuery,
  options: UploadOptions,
  sealing?: Sealing,
  basePath = "/api/v1/shares",
  existingCode?: string,
  access: ShareAccess = {}
): Promise<ShareResponse> {
  const maxUploadBytes = await fetchMaxUploadBytes(context, options.signal);
  // Sealed, a file is slightly larger, and that is what the limit counts
  const size = sealing ? sealedSize(file.size) : file.size;
  if (maxUploadBytes === undefined || size <= maxUploadBytes) {
    const body = sealing ? await sealedBlob(sealing.key, file) : file;
    return createShare(context, body, query, options, basePath, access);
  }
  // `/uploads` takes no title, so a sealed one would be lost there
  const { sealed_details: _, ...sessionQuery } = query;
  return uploadResumable(
    context,
    sealing ? sealedSource(sealing.key, file) : file,
    sessionQuery,
    options,
    existingCode,
    access
  );
}

/**
 * The limit, cached per instance for the life of the page so a folder of
 * hundreds of files does not ask `/capabilities` for each. `undefined` means the lookup failed
 * (offline, or the instance has capabilities off); callers then use a single
 * `POST` as before. The server still refuses oversized requests by
 * `max_body_bytes`; only the routing to resumable before upload is lost.
 */
const cachedMaxUploadBytes = new WeakMap<
  Context,
  Promise<number | undefined>
>();

async function requestMaxUploadBytes(
  context: Context,
  signal: AbortSignal | undefined
): Promise<number | undefined> {
  try {
    const response = await request(context, "/api/v1/capabilities", {
      signal,
    });
    if (!response.ok) {
      return;
    }
    const body = (await response.json()) as { max_upload_bytes?: number };
    return body.max_upload_bytes;
  } catch {
    // Offline, or capabilities off: callers use a single POST as before
  }
}

function fetchMaxUploadBytes(
  context: Context,
  signal: AbortSignal | undefined
): Promise<number | undefined> {
  let cached = cachedMaxUploadBytes.get(context);
  if (!cached) {
    cached = requestMaxUploadBytes(context, signal);
    cachedMaxUploadBytes.set(context, cached);
  }
  return cached;
}

function uploadPaste(
  context: Context,
  payload: PasteUploadPayload,
  options: UploadOptions
): Promise<UploadResultData> {
  if (options.encryption) {
    return uploadSealedPaste(context, payload, options);
  }
  return createShare(
    context,
    payload.content,
    {
      language: payload.language,
      title: payload.title
        ? truncateChars(payload.title, MAX_TITLE_CHARS)
        : undefined,
    },
    options
  ).then((share) => toResult(context, share));
}

/**
 * A note sealed whole. Its title and language travel sealed too, so the share
 * page cannot even say which language it is until it has the key.
 */
async function uploadSealedPaste(
  context: Context,
  payload: PasteUploadPayload,
  options: UploadOptions
): Promise<UploadResultData> {
  const sealing = await prepareSealing(
    options.encryption as NonNullable<UploadOptions["encryption"]>
  );
  const title = payload.title
    ? truncateChars(payload.title, MAX_TITLE_CHARS)
    : undefined;
  const share = await createShare(
    context,
    sealedText(sealing.key, payload.content),
    {
      ...sealing.query,
      sealed_details:
        title || payload.language
          ? sealedDetailsFor(sealing.key, {
              language: payload.language,
              title,
            })
          : undefined,
    },
    options
  );
  const managementToken = share.management_token ?? undefined;
  try {
    await presentAccessToken(context, share.code, sealing, managementToken);
  } catch (error) {
    await deleteShare(context, share.code, managementToken).catch(() => {
      // The original error is already being reported
    });
    throw error;
  }
  const result = sealedResult(toResult(context, share), sealing);
  return title ? { ...result, fileName: title } : result;
}

function uploadLink(
  context: Context,
  payload: LinkUploadPayload,
  options: UploadOptions
): Promise<UploadResultData> {
  // No title: titles are capped at 191 characters and a URL can be up to 2048,
  // so a long one would be refused. The result screen already has the URL.
  return createShare(context, payload.url, { kind: "link" }, options).then(
    (share) => ({
      ...toResult(context, share),
      fileName: payload.url,
    })
  );
}

/**
 * The server caps titles at 191 characters (MAX_TEXT_FIELD in apps/server);
 * over that the request is refused.
 */
const MAX_TITLE_CHARS = 191;

/** Truncates by code point, so a surrogate pair such as an emoji is never split. */
function truncateChars(text: string, max: number): string {
  return [...text].slice(0, max).join("");
}
