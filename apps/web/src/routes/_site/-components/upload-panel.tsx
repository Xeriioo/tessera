import { IconFolder } from "@tabler/icons-react";
import { Link } from "@tanstack/react-router";
import { Button } from "@tessera/ui/components/button";
import { Skeleton } from "@tessera/ui/components/skeleton";
import {
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@tessera/ui/components/tabs";
import { MotionConfig, useReducedMotion } from "motion/react";
import { Suspense, lazy, useEffect, useState } from "react";

import { Panel, PanelBase, PanelTop } from "@/components/panel";
import { PanelButton } from "@/components/panel-button";
import type { SharedDraft } from "@/lib/pwa/shared-payload";
import * as m from "@/paraglide/messages";

import { DropZone } from "./drop-zone";
import { EncryptionField } from "./encryption-field";
import { useFilePicker } from "./file-picker";
import { LinkUploadForm } from "./link-upload-form";
import { MetadataField } from "./metadata-field";
import { RecentShares } from "./recent-shares";
import { RequestBase, RequestFields } from "./request-form";
import { RequestResult } from "./request-result";
import { SendingFiles } from "./sending-files";
import { SharedFiles } from "./shared-files";
import { UploadProgress } from "./upload-progress";
import { UploadResult } from "./upload-result";
import { useFileIntake } from "./use-file-intake";
import { useRequestDraft } from "./use-request-draft";
import type { RequestDraft } from "./use-request-draft";
import { useUploadFlow } from "./use-upload-flow";
import type { UploadFlow } from "./use-upload-flow";

// The code tab carries CodeMirror (~200KB gzip), but the home page opens on
// "files" and most people never switch, so it is a separate chunk fetched on
// hover or focus of the tab label, usually done before the click.
const loadCodeUploadForm = () => import("./code-upload-form");

const CodeUploadForm = lazy(async () => {
  const { CodeUploadForm: component } = await loadCodeUploadForm();
  return { default: component };
});

const CODE_FORM = "upload-code";
const LINK_FORM = "upload-link";

interface UploadPanelProps {
  /** The tab to open on, files otherwise. */
  initialTab?: "file" | "request";
  /** What the system share sheet sent, to prefill the matching tab with. */
  shared?: SharedDraft | null;
  /** The shared files were uploaded or discarded. */
  onSharedDone?: () => void;
}

export function UploadPanel({
  initialTab,
  shared,
  onSharedDone,
}: UploadPanelProps) {
  const flow = useUploadFlow(shared, initialTab);
  const request = useRequestDraft();
  const picker = useFilePicker(flow.sendFiles);
  const sharedFiles = shared?.kind === "file" ? shared.files : null;
  /** Nothing is on its way, so there is still something to choose. */
  const open = !(flow.busy || flow.mustSignIn || flow.failure);
  const picking = open && flow.tab === "file" && !sharedFiles;
  const landed = useLanded(flow.result !== null, flow.held.length > 0);
  const held = useFileIntake({
    enabled: picking,
    guarded: flow.busy,
    onFiles: flow.sendFiles,
  });

  if (flow.result && landed) {
    return (
      <MotionConfig reducedMotion="user">
        <div className="m-auto w-full max-w-[29rem]">
          <UploadResult
            onReset={() => {
              if (sharedFiles) {
                onSharedDone?.();
              }
              flow.reset();
            }}
            result={flow.result}
          />
        </div>
      </MotionConfig>
    );
  }

  if (request.created) {
    return (
      <MotionConfig reducedMotion="user">
        <div className="m-auto w-full max-w-[29rem]">
          <RequestResult onReset={request.reset} request={request.created} />
        </div>
      </MotionConfig>
    );
  }

  return (
    <MotionConfig reducedMotion="user">
      <div className="m-auto w-full max-w-[29rem]">
        {picker.input}
        <h1 className="sr-only">{m.upload_share_something()}</h1>
        <Tabs
          className="gap-4"
          key={flow.sharedKey}
          onValueChange={(value) => flow.setTab(String(value))}
          value={flow.tab}
        >
          <UploadTabsList
            busy={flow.busy || request.pending}
            canRequest={request.allowed}
          />
          <Panel>
            <PanelTop>
              <TabsContent tabIndex={-1} value="file">
                {sharedFiles && flow.held.length === 0 ? (
                  <SharedFiles files={sharedFiles} />
                ) : (
                  <DropZone
                    disabled={flow.mustSignIn}
                    failed={flow.failure !== null}
                    held={held}
                    maxBytes={flow.maxBytes}
                    onClick={() => picker.open()}
                    progress={flow.held.length > 0 ? flow.progress : null}
                  />
                )}
              </TabsContent>
              <FormTabs flow={flow} request={request} shared={shared} />
            </PanelTop>
            {flow.tab === "request" ? (
              <PanelBase key="request">
                <RequestBase request={request} />
              </PanelBase>
            ) : (
              <UploadBase
                flow={flow}
                onSharedDone={onSharedDone}
                open={open}
                sharedFiles={sharedFiles}
              />
            )}
          </Panel>
        </Tabs>
        {picking && (
          <div className="mt-4 flex justify-center">
            <Button
              className="h-8.5 rounded-[0.8125rem] px-3 text-muted-foreground pointer-coarse:h-10"
              onClick={() => picker.open(true)}
              type="button"
              variant="outline"
            >
              <IconFolder />
              {m.upload_button_choose_folder()}
            </Button>
          </div>
        )}
        <RecentShares />
      </div>
    </MotionConfig>
  );
}

function UploadTabsList({
  busy,
  canRequest,
}: {
  busy: boolean;
  canRequest: boolean;
}) {
  return (
    <TabsList
      className="mx-auto group-data-horizontal/tabs:h-10 *:min-w-18 sm:*:min-w-20"
      inert={busy}
    >
      <TabsTrigger value="file">{m.upload_tab_file()}</TabsTrigger>
      <TabsTrigger
        onFocus={loadCodeUploadForm}
        onPointerEnter={loadCodeUploadForm}
        value="code"
      >
        {m.upload_tab_code()}
      </TabsTrigger>
      <TabsTrigger value="link">{m.upload_tab_link()}</TabsTrigger>
      {canRequest && (
        <TabsTrigger value="request">{m.upload_tab_request()}</TabsTrigger>
      )}
    </TabsList>
  );
}

/** The two things one types rather than drops. Still readable while they are sent. */
function FormTabs({
  flow,
  request,
  shared,
}: {
  flow: UploadFlow;
  request: RequestDraft;
  shared?: SharedDraft | null;
}) {
  return (
    <>
      <TabsContent
        className="min-w-0 p-4"
        inert={flow.busy}
        tabIndex={-1}
        value="code"
      >
        <Suspense fallback={<CodeUploadFormSkeleton />}>
          <CodeUploadForm
            id={CODE_FORM}
            initialContent={
              shared?.kind === "code" ? shared.content : undefined
            }
            initialTitle={shared?.kind === "code" ? shared.title : undefined}
            onSubmit={flow.sendCode}
            open={!flow.busy}
          />
        </Suspense>
      </TabsContent>
      <TabsContent className="p-4" inert={flow.busy} tabIndex={-1} value="link">
        <LinkUploadForm
          id={LINK_FORM}
          initialUrl={shared?.kind === "link" ? shared.url : undefined}
          onSubmit={flow.sendLink}
        />
      </TabsContent>
      <TabsContent
        className="p-2.5"
        inert={request.pending}
        tabIndex={-1}
        value="request"
      >
        <RequestFields request={request} />
      </TabsContent>
    </>
  );
}

/**
 * What goes with the thing being shared: its options and the button that sends
 * it, then the files on their way. Files are sent as soon as they are picked,
 * so without options there is nothing to put here until then.
 */
function UploadBase({
  flow,
  onSharedDone,
  open,
  sharedFiles,
}: {
  flow: UploadFlow;
  onSharedDone?: () => void;
  open: boolean;
  sharedFiles: File[] | null;
}) {
  if (flow.held.length > 0) {
    return (
      <PanelBase className="py-3 sm:py-3.5" key="sending" unfold>
        <SendingFiles
          failure={flow.failure?.reason ?? null}
          files={flow.held}
          onCancel={flow.cancel}
          onDiscard={flow.discard}
          onRetry={() => flow.sendFiles(flow.held)}
          progress={flow.progress}
        />
      </PanelBase>
    );
  }
  const hasOptions = open && (flow.offerMetadata || flow.offerEncryption);
  const picking = open && flow.tab === "file" && !sharedFiles;
  if (picking && !hasOptions) {
    return null;
  }
  return (
    <PanelBase key="options">
      {open && flow.offerMetadata && (
        <MetadataField
          keep={flow.keepMetadata}
          onChange={flow.setKeepMetadata}
        />
      )}
      {open && flow.offerEncryption && (
        <EncryptionField
          onChange={flow.changeEncryption}
          showError={flow.showEncryptionError}
          state={flow.encryption}
        />
      )}
      {!picking && (
        <UploadAction
          flow={flow}
          onSharedDone={onSharedDone}
          sharedFiles={sharedFiles}
        />
      )}
    </PanelBase>
  );
}

function UploadAction({
  flow,
  onSharedDone,
  sharedFiles,
}: {
  flow: UploadFlow;
  onSharedDone?: () => void;
  sharedFiles: File[] | null;
}) {
  if (flow.busy) {
    return <UploadProgress progress={flow.progress} />;
  }
  if (flow.mustSignIn) {
    return (
      <PanelButton
        label={m.upload_sign_in()}
        nativeButton={false}
        render={<Link to="/login" />}
        type={undefined}
      />
    );
  }
  if (flow.tab === "code") {
    return (
      <PanelButton
        form={CODE_FORM}
        label={m.upload_send_snippet()}
        type="submit"
      />
    );
  }
  if (flow.tab === "link") {
    return (
      <PanelButton
        form={LINK_FORM}
        label={m.upload_shorten_link()}
        type="submit"
      />
    );
  }
  return (
    <div className="flex flex-col gap-1.5">
      <PanelButton
        label={m.upload_shared_files_upload()}
        onClick={() =>
          flow.sendFiles(
            (sharedFiles ?? []).map((file) => ({ file, path: file.name }))
          )
        }
      />
      <Button
        className="h-10 text-muted-foreground"
        onClick={() => onSharedDone?.()}
        type="button"
        variant="ghost"
      >
        {m.upload_shared_files_discard()}
      </Button>
    </div>
  );
}

/** Long enough to see the last file arrive before the result takes its place. */
const LANDING_MS = 1000;

/** Whether the result can be shown: right away, or once the files have visibly landed. */
function useLanded(done: boolean, files: boolean): boolean {
  const reduced = useReducedMotion();
  const waits = done && files && !reduced;
  const [landed, setLanded] = useState(false);

  useEffect(() => {
    if (!waits) {
      return;
    }
    const timer = setTimeout(() => setLanded(true), LANDING_MS);
    return () => {
      clearTimeout(timer);
      setLanded(false);
    };
  }, [waits]);

  return waits ? landed : done;
}

/** Same height as CodeUploadForm, so the panel does not jump when it loads. */
function CodeUploadFormSkeleton() {
  return (
    <div className="flex flex-col gap-3">
      <div className="flex gap-1.5">
        <Skeleton className="h-8 flex-1" />
        <Skeleton className="h-8 w-36" />
        <Skeleton className="size-8" />
      </div>
      <Skeleton className="h-[300px] w-full" />
    </div>
  );
}
