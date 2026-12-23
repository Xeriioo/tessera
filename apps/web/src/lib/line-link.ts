/** Lines counted from 1, both ends included. */
export interface LineRange {
  from: number;
  to: number;
}

/** Lines of one file of a share. */
export interface LineLink {
  /** Which file, counted from 1, in a share of several. */
  file?: number;
  lines: LineRange;
}

/** `L10`, `L10-L20`, and `F2-L10-L20` for the second file of several. */
const FRAGMENT =
  /^(?:F(?<file>[1-9]\d{0,5})-)?L(?<from>[1-9]\d{0,6})(?:-L?(?<to>[1-9]\d{0,6}))?$/u;
const QUERY = /^(?<from>[1-9]\d{0,6})(?:-(?<to>[1-9]\d{0,6}))?$/u;
const QUERY_NAME = "lines";

/** The lines a fragment, without its `#`, points at. */
export function parseLineFragment(fragment: string): LineLink | null {
  const groups = FRAGMENT.exec(fragment)?.groups;
  if (!groups) {
    return null;
  }
  const lines = rangeOf(groups.from, groups.to);
  return groups.file ? { file: Number(groups.file), lines } : { lines };
}

/**
 * The lines an address points at.
 *
 * On an end-to-end encrypted share the fragment is the key, which stays as it
 * was sent, and the lines are in the query instead: `?lines=10-20#key`. The
 * server then learns which lines, and nothing of the key or the text.
 */
export function linesIn(
  address: string,
  keyInFragment: boolean
): LineLink | null {
  const url = new URL(address);
  if (!keyInFragment) {
    return parseLineFragment(url.hash.slice(1));
  }
  const groups = QUERY.exec(url.searchParams.get(QUERY_NAME) ?? "")?.groups;
  return groups ? { lines: rangeOf(groups.from, groups.to) } : null;
}

/** The same address, pointing at `link`, or at the whole text. */
export function withLines(
  address: string,
  link: LineLink | null,
  keyInFragment: boolean
): string {
  const url = new URL(address);
  if (!keyInFragment) {
    url.hash = link ? fragmentOf(link) : "";
    return url.href;
  }
  if (link) {
    url.searchParams.set(QUERY_NAME, rangeText(link.lines, ""));
  } else {
    url.searchParams.delete(QUERY_NAME);
  }
  return url.href;
}

function fragmentOf({ file, lines }: LineLink): string {
  return `${file ? `F${file}-` : ""}${rangeText(lines, "L")}`;
}

function rangeText({ from, to }: LineRange, prefix: string): string {
  return from === to ? `${prefix}${from}` : `${prefix}${from}-${prefix}${to}`;
}

function rangeOf(from: string | undefined, to: string | undefined): LineRange {
  return spanning(Number(from), Number(to ?? from));
}

/** From one line to another, whichever comes first. */
export function spanning(one: number, other: number): LineRange {
  return { from: Math.min(one, other), to: Math.max(one, other) };
}
