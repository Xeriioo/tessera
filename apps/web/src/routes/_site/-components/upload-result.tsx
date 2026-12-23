import { IconCheck } from "@tabler/icons-react";
import { Button } from "@tessera/ui/components/button";
import {
  ResponsiveDialog,
  ResponsiveDialogContent,
  ResponsiveDialogDescription,
  ResponsiveDialogFooter,
  ResponsiveDialogHeader,
  ResponsiveDialogTitle,
} from "@tessera/ui/components/responsive-dialog";
import { toast } from "@tessera/ui/components/toast";
import type { UploadResultData } from "@tessera/upload";
import { LockKeyhole, RotateCcw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";

import { AnimatedQRCode } from "@/components/animated-qr-code";
import { MailLink } from "@/components/mail-link";
import { Panel, PanelTop, PanelHeading, PanelBase } from "@/components/panel";
import { ScanStatus } from "@/components/scan/scan-status";
import { useManagedShare } from "@/hooks/use-managed-share";
import { apiErrorMessage } from "@/lib/api-error";
import { uploader } from "@/lib/uploader";
import * as m from "@/paraglide/messages";
import { useRecentSharesStore } from "@/stores/recent-shares";
import { useShareKeysStore } from "@/stores/share-keys";

import { HandOver } from "./hand-over";
import {
  ShareSettingsPanel,
  expiresAtFrom,
  linkEndingIn,
} from "./share-settings-panel";
import type { ShareSettingsSnapshot } from "./share-settings-panel";
import { ShareWords } from "./share-words";

interface UploadResultProps {
  onReset: () => void;
  result: UploadResultData;
}

/** The finished panel, in place of the one that was filled in: the link to hand over, then its settings. */
export function UploadResult({ onReset, result }: UploadResultProps) {
  const [link, setLink] = useState(result.shortUrl);
  const [title, setTitle] = useState(result.title || nameOf(result));
  const [deleting, setDeleting] = useState(false);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const remember = useRecentSharesStore((state) => state.remember);
  const updateRecent = useRecentSharesStore((state) => state.update);
  const forgetRecent = useRecentSharesStore((state) => state.forget);
  // The verdict at creation, then the server's as it changes: a pending scan
  // turns clean, or infected, while this screen is still up.
  const live = useManagedShare(
    result.code,
    result.managementToken,
    result.scanState !== null
  );
  const scan =
    result.scanState === null
      ? null
      : (live.data ?? { scan_detail: null, scan_state: result.scanState });

  const rememberKey = useShareKeysStore((state) => state.remember);
  // An anonymous upload's management token exists only on this screen and is
  // lost when it closes, so it goes into this browser's "recent uploads" to
  // come back to from the home page. A signed-in user's shares have no token
  // and belong to the account.
  // A signed-in upload is not kept above, but its key must be: My shares lists
  // it from the server, which never had the key.
  useEffect(() => {
    const [, fragment] = result.shortUrl.split("#");
    if (!result.managementToken && fragment) {
      rememberKey(result.code, fragment);
    }
  }, [result, rememberKey]);

  useEffect(() => {
    if (!result.managementToken) {
      return;
    }
    remember({
      code: result.code,
      createdAt: new Date().toISOString(),
      expiresAt: expiresAtFrom(result.expiresInMinutes),
      fileName: result.fileName,
      hasPassword: result.hasPassword,
      managementToken: result.managementToken,
      passwordIsKey: result.passwordIsKey,
      shortUrl: result.shortUrl,
      usesRemaining: result.maxUses ?? null,
    });
  }, [result, remember]);

  const handleSettingsChange = (snapshot: ShareSettingsSnapshot) => {
    const shortUrl = linkEndingIn(link, snapshot.alias ?? result.code);
    setLink(shortUrl);
    updateRecent(result.code, {
      expiresAt: expiresAtFrom(snapshot.expiresInMinutes),
      hasPassword: snapshot.hasPassword,
      shortUrl,
      usesRemaining: snapshot.burnAfterReading ? 1 : null,
    });
  };

  const handleDelete = async () => {
    setDeleting(true);
    try {
      await uploader.deleteShare(result.code, result.managementToken);
      forgetRecent(result.code);
      onReset();
    } catch (error) {
      toast.add({
        description: apiErrorMessage(error, m.common_try_again()),
        title: m.upload_result_delete_failed(),
        type: "error",
      });
    } finally {
      setDeleting(false);
    }
  };

  // A link share has no page to read them on, and a sealed one is sealed
  const hasWords = result.kind !== "link" && !result.encrypted;

  return (
    <Panel>
      <PanelTop>
        <div className="flex justify-center pt-8" data-tile-hero>
          {/*
            The QR code stays dark on white: some scanners cannot read an
            inverted one, so in dark mode it keeps its own white square.
          */}
          <div className="overflow-hidden rounded-2xl bg-white ring-1 ring-foreground/8">
            <AnimatedQRCode size={168} value={link} />
          </div>
        </div>
        {hasWords && (
          <div className="px-3 pt-3 sm:px-4">
            <ShareWords
              align="center"
              code={result.code}
              initial={{
                message: result.message ?? "",
                title: result.title ?? "",
              }}
              managementToken={result.managementToken}
              onSaved={(words) => {
                setTitle(words.title || nameOf(result));
                updateRecent(result.code, {
                  fileName: words.title || nameOf(result),
                });
              }}
              placeholder={nameOf(result)}
            />
          </div>
        )}
        <PanelHeading title={hasWords ? undefined : result.fileName}>
          {result.encrypted && (
            <p className="flex items-center gap-1.5">
              <LockKeyhole aria-hidden="true" className="size-3.5" />
              {m.share_encrypted_badge()}
            </p>
          )}
          {!scan && (
            <p className="flex items-center gap-1 text-success">
              <IconCheck aria-hidden="true" size={15} stroke={2} />
              {m.upload_result_ready()}
            </p>
          )}
        </PanelHeading>
        {scan && (
          <div className="px-4 pb-5 sm:px-5">
            <ScanStatus share={scan} />
          </div>
        )}
      </PanelTop>
      <PanelBase>
        <div className="flex min-w-0 flex-col items-center gap-1.5 pt-1 pb-1.5 text-center">
          {/* The code alone cannot open a link that carries its key */}
          {!link.includes("#") && <ShareCode code={result.code} />}
          {/* Copying takes the whole link, even where the end of it is cut off */}
          <p
            className="max-w-full truncate font-mono text-muted-foreground text-xs"
            title={link}
          >
            {link}
          </p>
        </div>
        <HandOver title={title} url={link} />
        {/* The server never had the key that is in such a link */}
        {!link.includes("#") && (
          <MailLink link={{ code: result.code, kind: "share" }} />
        )}
        <div className="mt-1.5 border-t pt-5">
          <ShareSettingsPanel
            code={result.code}
            initial={{
              burnAfterReading: result.maxUses === 1,
              expiresInMinutes: result.expiresInMinutes,
              hasPassword: result.hasPassword,
              // Only an account keeps a share open, and only one of files
              open:
                result.managementToken || result.kind !== "file"
                  ? undefined
                  : {
                      contributions: result.encrypted ? undefined : false,
                      space: false,
                    },
              passwordIsKey: result.passwordIsKey,
            }}
            managementToken={result.managementToken}
            onChange={handleSettingsChange}
          />
        </div>
      </PanelBase>

      <div
        className="mt-3 flex items-center justify-between gap-2"
        data-calm-sea
      >
        <Button
          className="h-10"
          onClick={onReset}
          type="button"
          variant="ghost"
        >
          <RotateCcw />
          {m.upload_result_upload_another()}
        </Button>
        <Button
          className="h-10 text-muted-foreground hover:text-destructive"
          onClick={() => setConfirmingDelete(true)}
          type="button"
          variant="ghost"
        >
          <Trash2 />
          {m.upload_result_delete()}
        </Button>
        <ResponsiveDialog
          alert
          onOpenChange={setConfirmingDelete}
          open={confirmingDelete}
        >
          <ResponsiveDialogContent>
            <ResponsiveDialogHeader>
              <ResponsiveDialogTitle>
                {m.upload_result_delete_confirm_title()}
              </ResponsiveDialogTitle>
              <ResponsiveDialogDescription>
                {m.upload_result_delete_confirm_description()}
              </ResponsiveDialogDescription>
            </ResponsiveDialogHeader>
            <ResponsiveDialogFooter>
              <Button
                onClick={() => setConfirmingDelete(false)}
                type="button"
                variant="outline"
              >
                {m.upload_result_cancel()}
              </Button>
              <Button
                disabled={deleting}
                onClick={() => {
                  setConfirmingDelete(false);
                  handleDelete();
                }}
                type="button"
                variant="destructive"
              >
                {m.upload_result_delete()}
              </Button>
            </ResponsiveDialogFooter>
          </ResponsiveDialogContent>
        </ResponsiveDialog>
      </div>
    </Panel>
  );
}

/** What the share page calls it without a title. */
function nameOf({ fileCount, fileName }: UploadResultData): string {
  return fileCount > 1 ? m.share_file_count({ count: fileCount }) : fileName;
}

/** The code in groups of four, to read aloud or type on another device. */
function ShareCode({ code }: { code: string }) {
  return (
    <p className="flex gap-[0.45em] slashed-zero font-medium font-mono text-3xl leading-tight tracking-wide">
      {(code.match(/.{1,4}/gu) ?? [code]).map((group, index) => (
        // Groups of one code can repeat, and never move
        // oxlint-disable-next-line react/no-array-index-key
        <span key={index}>{group}</span>
      ))}
    </p>
  );
}
