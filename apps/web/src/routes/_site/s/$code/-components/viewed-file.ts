import { extensionOf } from "@/routes/_site/-components/file-kind";

export type ViewedKind = "audio" | "image" | "pdf" | "svg" | "video";

/** A file of a share the page can show, not only hand over. */
export interface ViewedFile {
  /** Who added it, on a share its visitors add to. */
  addedBy?: string;
  id: string;
  kind: ViewedKind;
  name: string;
  /** Its thumbnail, when the sender's browser made one. */
  thumb?: string;
  url: string;
}

const KINDS: Record<ViewedKind, readonly string[]> = {
  audio: ["mp3", "m4a", "aac", "wav", "flac", "ogg", "oga", "opus", "weba"],
  image: ["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp"],
  pdf: ["pdf"],
  svg: ["svg"],
  video: ["mp4", "m4v", "webm", "mov", "mkv", "ogv"],
};

export function viewedKindOf(filename: string): ViewedKind | null {
  const extension = extensionOf(filename).toLowerCase();
  const found = Object.entries(KINDS).find(([, extensions]) =>
    extensions.includes(extension)
  );
  return (found?.[0] as ViewedKind | undefined) ?? null;
}
