/** Read to tell text from anything else, which has a NUL byte early on. */
const SNIFFED_BYTES = 8192;

/**
 * The text in a file, or `null` when it is not text: the extension alone does
 * not tell, `.ts` being a video as well. Most files are UTF-8; an older one
 * that is not is read as Windows-1252, where every byte means something.
 */
export function decodeText(bytes: Uint8Array): string | null {
  const utf16 = bytes[0] === 0xff && bytes[1] === 0xfe;
  if (utf16) {
    return new TextDecoder("utf-16le").decode(bytes);
  }
  if (bytes.subarray(0, SNIFFED_BYTES).includes(0)) {
    return null;
  }
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return new TextDecoder("windows-1252").decode(bytes);
  }
}
