/** Where a ticket actually fetches the bytes: inline text or an attachment. */
export function buildTransferUrl(
  code: string,
  endpoint: "download" | "raw",
  ticket: string,
  /** One file of several, by its id or its place in the share. */
  file?: number | string
) {
  const one = file === undefined ? "" : `&file=${file}`;
  return `/s/${code}/${endpoint}?t=${encodeURIComponent(ticket)}${one}`;
}

/** The small picture of a file. Reading it spends nothing. */
export function buildThumbnailUrl(
  code: string,
  file: number | string,
  ticket?: string
) {
  const held = ticket ? `&t=${encodeURIComponent(ticket)}` : "";
  return `/s/${code}/preview?file=${file}${held}`;
}
