import { uploader } from "@/lib/uploader";
import { useShareKeysStore } from "@/stores/share-keys";

import type { ManagedShare } from "../../-components/manage-share-dialog";
import { shareName } from "./share-fields";
import type { Share } from "./share-fields";

/** List data is fresh from the server, so no refetch. Authorised by the session, so no token. */
export function toManaged(share: Share): ManagedShare {
  const result = uploader.toResult(share);
  // A link-encrypted share opens only with the key after `#`, which the
  // server never had: it comes from this browser, if it uploaded the share.
  const key =
    share.encryption === "link"
      ? useShareKeysStore.getState().keys[share.code]
      : undefined;
  return {
    code: share.code,
    initial: {
      alias: share.alias ?? undefined,
      burnAfterReading: share.uses_remaining === 1,
      expiresInMinutes: result.expiresInMinutes,
      hasPassword: share.has_password,
      open:
        share.kind === "file" && !share.private
          ? {
              contributions: share.encryption ? undefined : share.contributions,
              space: share.space,
            }
          : undefined,
      passwordIsKey: share.encryption === "password",
    },
    keyMissing: share.encryption === "link" && !key,
    private: share.private,
    shortUrl: key ? `${result.shortUrl}#${key}` : result.shortUrl,
    title: shareName(share) ?? result.fileName,
    words:
      share.kind === "link" || share.encryption
        ? undefined
        : { message: share.message ?? "", title: share.title ?? "" },
  };
}
