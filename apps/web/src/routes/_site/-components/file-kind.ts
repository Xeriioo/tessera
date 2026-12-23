import { languageFromPath } from "@tessera/upload/languages";

export type FileKind =
  | "archive"
  | "audio"
  | "code"
  | "document"
  | "image"
  | "other"
  | "table"
  | "video";

const EXTENSIONS: Record<
  Exclude<FileKind, "code" | "other">,
  readonly string[]
> = {
  archive: ["zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst"],
  audio: [
    "mp3",
    "m4a",
    "aac",
    "wav",
    "flac",
    "ogg",
    "oga",
    "opus",
    "weba",
    "aiff",
    "mid",
  ],
  document: [
    "pdf",
    "doc",
    "docx",
    "odt",
    "rtf",
    "txt",
    "md",
    "pages",
    "epub",
    "ppt",
    "pptx",
    "odp",
    "key",
  ],
  image: [
    "png",
    "jpg",
    "jpeg",
    "gif",
    "webp",
    "avif",
    "bmp",
    "svg",
    "heic",
    "heif",
    "tif",
    "tiff",
    "psd",
    "raw",
    "dng",
  ],
  table: ["xls", "xlsx", "csv", "tsv", "ods", "numbers"],
  video: ["mp4", "m4v", "webm", "mov", "mkv", "ogv", "avi"],
};

const KIND_BY_EXTENSION = new Map(
  Object.entries(EXTENSIONS).flatMap(([kind, extensions]) =>
    extensions.map((extension) => [extension, kind as FileKind] as const)
  )
);

/** Past this it is part of the name, not an extension anyone would recognise. */
const MAX_EXTENSION_LENGTH = 5;

/** The extension without its dot, or an empty string. `.env` and `README` have none. */
export function extensionOf(filename: string): string {
  const dot = filename.lastIndexOf(".");
  const extension = dot > 0 ? filename.slice(dot + 1) : "";
  return extension.length <= MAX_EXTENSION_LENGTH ? extension : "";
}

export function fileKindOf(filename: string): FileKind {
  const kind = KIND_BY_EXTENSION.get(extensionOf(filename).toLowerCase());
  if (kind) {
    return kind;
  }
  return languageFromPath(filename) ? "code" : "other";
}

/** Splits `folder/sub/name.ext` into its folder and its name. */
export function splitPath(path: string): { folder: string; name: string } {
  const slash = path.lastIndexOf("/");
  return {
    folder: path.slice(0, Math.max(slash, 0)),
    name: path.slice(slash + 1),
  };
}
