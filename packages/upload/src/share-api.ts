import type { components } from "@tessera/api/schema";

import { accepted, apiError, request, send } from "./context";
import type { Context, ErrorBody } from "./context";
import type { EncryptionChoice } from "./encryption";

export type ShareResponse = components["schemas"]["ShareResponse"];
type PatchShareRequest = components["schemas"]["PatchShareRequest"];

export interface UploadResultData {
  code: string;
  fileName: string;
  /** 0 for text and links. */
  fileCount: number;
  shortUrl: string;
  /** What the recipient reads above the files; the file's name stands in for a missing title. */
  title?: string;
  message?: string;
  /** Text and files have a page to read them on; a link only passes through. */
  kind: ShareResponse["kind"];
  /** Minutes left from now; `undefined` never expires. */
  expiresInMinutes?: number;
  maxUses?: number;
  hasPassword: boolean;
  /** Only present for an anonymous upload; lets the uploader delete it back. */
  managementToken?: string;
  /** No scan verdict yet; the recipient cannot open it until there is one. */
  scanning: boolean;
  /** The scanner's verdict at creation; `null` when scanning is off. See `ShareResponse.scan_state`. */
  scanState: string | null;
  /**
   * End-to-end encrypted with a key from a password: the share's password is
   * that key's token, so it cannot be changed or removed.
   */
  passwordIsKey?: boolean;
  /** Sealed before it was sent. */
  encrypted?: boolean;
}

export interface ShareSettings {
  /** Minutes from now. `undefined` or `0` never expires. */
  expiresInMinutes?: number;
  /** Retrievals allowed from now on; `1` is burn-after-reading. Omit for unlimited. */
  maxUses?: number;
  password?: string;
  /** `null` clears it. Neither can be set on an end-to-end encrypted share. */
  title?: string | null;
  message?: string | null;
  /** The readable end of the link, `null` for the code again. Needs a password. */
  alias?: string | null;
  /** Opens something received through a request link to anybody with its link. */
  publish?: true;
  /** No end date and no use limit, for a file share of the signed-in account. */
  space?: boolean;
  /** Whether whoever can open the share may add files to it. */
  contributions?: boolean;
}

export interface UploadOptions {
  onProgress?: (percent: number) => void;
  signal?: AbortSignal;
  /** Seal the share before it leaves this device. Not for a link share. */
  encryption?: EncryptionChoice;
  /**
   * Remove a photo's metadata (where it was taken, the camera, the time) from
   * JPEG, PNG and WebP files before they leave the device, and before they are
   * sealed. Only files; text and links have none. A photo whose structure is
   * broken rejects the upload with a `MalformedImageError`, since its metadata
   * cannot be found reliably.
   */
  stripMetadata?: boolean;
  /**
   * Makes the small picture shown for a file among several, or `null` for a file
   * without one. Never asked for a sealed share: the server could look at it.
   */
  thumbnail?: (file: File) => Promise<Blob | null>;
  /**
   * Answers somebody's request link instead of making a share of one's own: what
   * is sent belongs to whoever asked. Only for files, and never sealed, since
   * they would have no key.
   */
  request?: RequestAnswer;
}

export interface RequestAnswer {
  code: string;
  password?: string;
  /** How the sender calls themselves. Nobody checks it. */
  senderName?: string;
}

export interface ShareQuery {
  /** Only for a link share; files and text are told apart by other parameters. */
  kind?: "link";
  filename?: string;
  title?: string;
  /** The request link being answered. */
  request?: string;
  sender_name?: string;
  /** The file an added one takes the place of, by its id. */
  replaces?: string;
  /** Which of the things the request expects this file is. */
  item?: string;
  language?: string;
  expires_in_hours?: number;
  max_uses?: number;
  /** `link` or `password` for an end-to-end encrypted share. */
  encryption?: "link" | "password";
  /** For `encryption=password`: the salt the key was derived with. */
  key_salt?: string;
  /** For an encrypted file: its name and type, sealed. Replaces `filename`. */
  sealed_name?: string;
  /** For an encrypted share: its title and language, sealed. */
  sealed_details?: string;
}

export function toResult(
  context: Context,
  share: ShareResponse
): UploadResultData {
  return {
    code: share.code,
    expiresInMinutes: minutesUntil(share.expires_at),
    fileCount: share.files.length,
    fileName: share.files[0]?.filename ?? share.title ?? share.code,
    hasPassword: share.has_password,
    kind: share.kind,
    managementToken: share.management_token ?? undefined,
    maxUses:
      share.uses_remaining === null || share.uses_remaining === undefined
        ? undefined
        : share.use_count + share.uses_remaining,
    message: share.message ?? undefined,
    scanState: share.scan_state ?? null,
    scanning: share.scanning,
    shortUrl: new URL(share.path, context.baseUrl).toString(),
    title: share.title ?? undefined,
  };
}

export function minutesUntil(
  expiresAt: string | null | undefined
): number | undefined {
  if (!expiresAt) {
    return;
  }
  const ms = new Date(expiresAt).getTime() - Date.now();
  return Math.max(0, Math.round(ms / (60 * 1000)));
}

/**
 * `DELETE /api/v1/shares/{code}` needs a signed-in caller or the
 * `management_token` from an anonymous upload (sent in the
 * `X-Share-Management-Token` header).
 */
export async function deleteShare(
  context: Context,
  code: string,
  managementToken?: string
): Promise<void> {
  const headers: Record<string, string> = {};
  if (managementToken) {
    headers["X-Share-Management-Token"] = managementToken;
  }
  await accepted(
    await request(context, `/api/v1/shares/${encodeURIComponent(code)}`, {
      headers,
      method: "DELETE",
    }),
    "Delete failed"
  );
}

/**
 * A share password as `X-Share-Password` carries it: its UTF-8 bytes, one
 * character each. A header value only takes characters up to U+00FF, so the
 * raw text of a password with `€` or `œ` in it would make `fetch` throw.
 */
export function passwordHeader(password: string): string {
  return Array.from(new TextEncoder().encode(password), (byte) =>
    String.fromCodePoint(byte)
  ).join("");
}

/**
 * `PATCH /api/v1/shares/{code}` is authorised like DELETE: a signed-in
 * caller, or the `management_token` from an anonymous upload.
 *
 * Every field means "leave unchanged" when omitted, unlike "clear it" when
 * sent as null, so only the fields the caller actually set go into the body.
 *
 * The password is the exception: setting it uses the `X-Share-Password`
 * header (kept out of the query string, access logs and Referer), and only
 * removing it uses `remove_password` in the body. The server refuses both
 * together, so this sends one or the other.
 */
export async function updateShare(
  context: Context,
  code: string,
  settings: ShareSettings,
  managementToken?: string
): Promise<ShareResponse> {
  const body: PatchShareRequest = {};
  if ("expiresInMinutes" in settings) {
    // On creation 0 means "never expires"; PATCH says that with null.
    body.expires_in_minutes =
      settings.expiresInMinutes === undefined || settings.expiresInMinutes === 0
        ? null
        : settings.expiresInMinutes;
  }
  for (const key of ["contributions", "publish", "space"] as const) {
    if (settings[key] !== undefined) {
      body[key] = settings[key];
    }
  }
  if ("maxUses" in settings) {
    body.max_uses = settings.maxUses ?? null;
  }
  for (const key of ["alias", "message", "title"] as const) {
    if (settings[key] !== undefined) {
      body[key] = settings[key];
    }
  }

  const headers: Record<string, string> = {
    "Content-Type": "application/json",
  };
  if (managementToken) {
    headers["X-Share-Management-Token"] = managementToken;
  }
  if ("password" in settings) {
    if (settings.password === undefined) {
      body.remove_password = true;
    } else {
      headers["X-Share-Password"] = passwordHeader(settings.password);
    }
  }

  const response = await accepted(
    await request(context, `/api/v1/shares/${encodeURIComponent(code)}`, {
      body: JSON.stringify(body),
      headers,
      method: "PATCH",
    }),
    "Update failed"
  );
  return (await response.json()) as ShareResponse;
}

/**
 * `PUT /api/v1/shares/{code}/files/{file}/preview`. A share is whole without
 * it, so nothing here fails the upload it goes with.
 */
export async function putThumbnail(
  context: Context,
  code: string,
  /** Its id, or its position in the share. */
  file: number | string,
  thumbnail: Blob,
  access: ShareAccess
): Promise<void> {
  const headers = {
    "Content-Type": thumbnail.type,
    ...accessHeaders(access),
  };
  try {
    await request(
      context,
      `/api/v1/shares/${encodeURIComponent(code)}/files/${file}/preview`,
      { body: thumbnail, headers, method: "PUT" }
    );
  } catch {
    // Offline for a moment: the tile shows the file itself, or an icon
  }
}

/** How a caller without a session shows it may add to a share. */
export interface ShareAccess {
  managementToken?: string;
  /** For a visitor adding to a share that lets them. */
  password?: string;
}

export function accessHeaders({
  managementToken,
  password,
}: ShareAccess): Record<string, string> {
  return {
    ...(managementToken && { "X-Share-Management-Token": managementToken }),
    ...(password && { "X-Share-Password": passwordHeader(password) }),
  };
}

/** The password of a request link, for the call that creates the share. */
export function answerHeaders(
  answer: RequestAnswer | undefined
): Record<string, string> {
  return answer?.password
    ? { "X-Request-Password": passwordHeader(answer.password) }
    : {};
}

function buildSharePath(query: ShareQuery, basePath: string): string {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value !== undefined) {
      params.set(key, String(value));
    }
  }
  const search = params.toString();
  return `${basePath}${search ? `?${search}` : ""}`;
}

/** `POST /shares` (or `/shares/{code}/files`) in one request, with progress. */
export async function createShare(
  context: Context,
  body: Blob | string,
  query: ShareQuery,
  options: UploadOptions,
  basePath = "/api/v1/shares",
  access: ShareAccess = {}
): Promise<ShareResponse> {
  const headers = {
    "Content-Type": "application/octet-stream",
    ...accessHeaders(access),
    ...answerHeaders(options.request),
  };
  const response = await send(context, {
    body,
    headers,
    method: "POST",
    onProgress: options.onProgress,
    path: buildSharePath(query, basePath),
    signal: options.signal,
  });
  if (response.status >= 200 && response.status < 300) {
    return response.body as ShareResponse;
  }
  throw apiError(
    response.body as ErrorBody | null,
    `Upload failed: ${response.status}`,
    response.status
  );
}
