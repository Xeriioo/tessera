import { Label } from "@tessera/ui/components/label";
import { Switch } from "@tessera/ui/components/switch";
import { toast } from "@tessera/ui/components/toast";
import type { ShareSettings } from "@tessera/upload";
import { minutesUntil } from "@tessera/upload";
import { useState } from "react";

import { useCapabilities } from "@/hooks/use-capabilities";
import { apiErrorMessage } from "@/lib/api-error";
import { uploader } from "@/lib/uploader";
import * as m from "@/paraglide/messages";

import { ShareAliasField } from "./share-alias-field";
import { ShareExpiryField } from "./share-expiry-field";
import { SharePasswordField } from "./share-password-field";

/**
 * The settings after a change, for callers that keep them (the recent uploads list,
 * my shares).
 */
export interface ShareSettingsSnapshot {
  /** Minutes from now; `undefined` never expires. */
  expiresInMinutes?: number;
  burnAfterReading: boolean;
  hasPassword: boolean;
  /**
   * End-to-end encrypted with a key from a password. The share's password is
   * that key's token, so it can be neither changed nor removed.
   */
  passwordIsKey?: boolean;
  /** The readable end of the link, when it has one. */
  alias?: string;
  /** Absent where neither can be had: an anonymous upload, a note, a link. */
  open?: Openness;
}

/** What makes a share one that lives on. */
export interface Openness {
  /** No end date and no limit, for as long as its owner wants. */
  space: boolean;
  /** Whether visitors add files too. Absent on an encrypted share, which they cannot seal for. */
  contributions?: boolean;
}

/**
 * What can change after a share is created: expiry, burn-after-reading,
 * password, and the end of the link.
 *
 * Shared by the post-upload result screen and the later "manage share"
 * dialog, so the caller decides authorisation: an anonymous upload passes
 * `managementToken`, a signed-in user's own share passes none and uses the
 * session.
 *
 * The switches and the expiry update optimistically: the screen changes
 * first and reverts with an error on failure. The password needs typing and
 * a save, so `SharePasswordField` handles it.
 */
export function ShareSettingsPanel({
  code,
  managementToken,
  initial,
  onChange,
}: {
  code: string;
  managementToken?: string;
  initial: ShareSettingsSnapshot;
  onChange?: (snapshot: ShareSettingsSnapshot) => void;
}) {
  const capabilities = useCapabilities();
  const [now, setNow] = useState(initial);
  const { alias, burnAfterReading, expiresInMinutes, hasPassword, open } = now;
  const spaces = open?.space === true || capabilities.data?.spaces === true;

  const changed = (change: Partial<ShareSettingsSnapshot>) => {
    const next = { ...now, ...change };
    setNow(next);
    return next;
  };

  const applySettings = async (
    settings: ShareSettings,
    change: Partial<ShareSettingsSnapshot>
  ) => {
    const next = changed(change);
    try {
      const share = await uploader.updateShare(code, settings, managementToken);
      // Closing a space gives it the instance's end date
      const ended =
        settings.space === false
          ? { ...next, expiresInMinutes: minutesUntil(share.expires_at) }
          : next;
      setNow(ended);
      onChange?.(ended);
    } catch (error) {
      setNow(now);
      toast.add({
        description: apiErrorMessage(error, m.common_try_again()),
        title: m.upload_result_update_failed(),
        type: "error",
      });
    }
  };

  const handleSpaceChange = (space: boolean) =>
    applySettings(
      { space },
      {
        open: { ...open, space },
        ...(space && { burnAfterReading: false, expiresInMinutes: undefined }),
      }
    );

  // `max_uses` counts retrievals from now, so turning it on after the share was opened
  // still allows one more.
  const handleBurnAfterReadingChange = (checked: boolean) =>
    applySettings(
      { maxUses: checked ? 1 : undefined },
      { burnAfterReading: checked }
    );

  return (
    <div className="flex flex-col gap-3">
      {open && spaces && (
        <OpenField
          checked={open.space}
          hint={m.share_space_hint()}
          id="share-result-space"
          label={m.share_space_label()}
          onChange={handleSpaceChange}
        />
      )}
      {!open?.space && (
        <>
          <ShareExpiryField
            maxHours={capabilities.data?.max_expiry_hours}
            minutes={expiresInMinutes}
            onChange={(next) =>
              applySettings(
                { expiresInMinutes: next },
                { expiresInMinutes: next }
              )
            }
          />

          <div className="flex items-center justify-between gap-2">
            <Label
              className="font-normal text-sm"
              htmlFor="share-result-burn-after-reading"
            >
              {m.upload_settings_burn_after_reading()}
            </Label>
            <Switch
              checked={burnAfterReading}
              id="share-result-burn-after-reading"
              onCheckedChange={handleBurnAfterReadingChange}
            />
          </div>
        </>
      )}
      {open?.contributions !== undefined && (
        <OpenField
          checked={open.contributions}
          hint={m.share_contributions_hint()}
          id="share-result-contributions"
          label={m.share_contributions_label()}
          onChange={(contributions) =>
            applySettings(
              { contributions },
              { open: { ...open, contributions } }
            )
          }
        />
      )}

      {initial.passwordIsKey ? (
        <p className="text-sm">{m.upload_result_password_is_key()}</p>
      ) : (
        <SharePasswordField
          code={code}
          hasAlias={alias !== undefined}
          initialHasPassword={initial.hasPassword}
          managementToken={managementToken}
          onChange={(next) =>
            onChange?.(
              changed({ alias: next ? alias : undefined, hasPassword: next })
            )
          }
        />
      )}

      <ShareAliasField
        alias={alias}
        code={code}
        hasPassword={hasPassword}
        managementToken={managementToken}
        onChange={(next) => onChange?.(changed({ alias: next }))}
      />
    </div>
  );
}

function OpenField({
  checked,
  hint,
  id,
  label,
  onChange,
}: {
  checked: boolean;
  hint: string;
  id: string;
  label: string;
  onChange: (checked: boolean) => void;
}) {
  return (
    <div className="flex items-start justify-between gap-4">
      <div className="flex flex-col gap-0.5">
        <Label className="font-normal text-sm" htmlFor={id}>
          {label}
        </Label>
        <p
          className="text-pretty text-muted-foreground text-xs"
          id={`${id}-hint`}
        >
          {hint}
        </p>
      </div>
      <Switch
        aria-describedby={`${id}-hint`}
        checked={checked}
        id={id}
        onCheckedChange={onChange}
      />
    </div>
  );
}

/** The same link with another end. The key after `#`, if there is one, stays. */
export function linkEndingIn(shortUrl: string, end: string): string {
  const url = new URL(shortUrl);
  url.pathname = `/s/${end}`;
  return url.toString();
}

/**
 * Stores "minutes from now" as an absolute time: by the time the list is opened the next
 * day, a relative time is wrong.
 */
export function expiresAtFrom(minutes: number | undefined): string | null {
  if (minutes === undefined || minutes === 0) {
    return null;
  }
  return new Date(Date.now() + minutes * 60 * 1000).toISOString();
}
