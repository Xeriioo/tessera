import { IconArrowsMaximize } from "@tabler/icons-react";
import { Button } from "@tessera/ui/components/button";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@tessera/ui/components/dialog";
import { Input } from "@tessera/ui/components/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@tessera/ui/components/select";
import {
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@tessera/ui/components/tabs";
import { toast } from "@tessera/ui/components/toast";
import { cn } from "@tessera/ui/lib/utils";
import type { FileEntry } from "@tessera/upload";
import { LANGUAGE_LABELS, languageLabel } from "@tessera/upload/languages";
import { ExternalChange } from "@uiw/react-codemirror";
import type { Extension, ViewUpdate } from "@uiw/react-codemirror";
import { useEffect, useReducer, useState } from "react";

import { CodeEditor } from "@/components/code-editor";
import {
  EDITOR_DEBOUNCE_MS,
  MermaidDiagram,
} from "@/components/mermaid/mermaid-diagram";
import { PanelButton } from "@/components/panel-button";
import { SvgImage } from "@/components/svg-image";
import { decodeText } from "@/lib/decode-text";
import { editorGrammar, loadEditorGrammar } from "@/lib/editor-grammars";
import * as m from "@/paraglide/messages";

import { splitPath } from "./file-kind";
import { pastedEntries } from "./held-files";
import { TITLE_MAX } from "./share-words";
import { useFileIntake } from "./use-file-intake";
import { useSnippetDraft } from "./use-snippet-draft";

/** Languages that can be drawn get a preview beside the editor. */
const RENDERABLE = new Set(["mermaid", "svg"]);
const EXPANDED_EDITOR_HEIGHT = "65vh";
/** CodeMirror stalls on more, and nobody edits it here. */
const MAX_OPENED_BYTES = 1_000_000;
/** The select's own value for "whatever it looks like". */
const AUTO = "auto";

interface CodeUploadFormProps {
  /** The submit button sits on the lower layer of the panel and points here by id. */
  id: string;
  /** False while a snippet is on its way: a file dropped then is left alone. */
  open: boolean;
  onSubmit: (payload: {
    content: string;
    language: string;
    title?: string;
  }) => void;
  /** Prefill, from a share sheet. Read on mount only. */
  initialContent?: string;
  initialTitle?: string;
}

export function CodeUploadForm({
  id,
  open,
  onSubmit,
  initialContent = "",
  initialTitle = "",
}: CodeUploadFormProps) {
  const draft = useSnippetDraft(initialContent, initialTitle);
  const { code, language } = draft;
  const [expanded, setExpanded] = useState(false);
  const [pane, setPane] = useState<"edit" | "preview">("edit");

  const handleFiles = async (entries: FileEntry[]) => {
    const [entry] = entries;
    const text =
      entries.length === 1 && entry && entry.file.size <= MAX_OPENED_BYTES
        ? decodeText(new Uint8Array(await entry.file.arrayBuffer()))
        : null;
    if (entry && text !== null) {
      draft.open(splitPath(entry.path).name, text);
      return;
    }
    toast.add({
      description: m.code_file_refused_description(),
      title: m.code_file_refused(),
      type: "error",
    });
  };
  const held = useFileIntake({
    enabled: open,
    guarded: false,
    onFiles: handleFiles,
  });

  const handleCodeChange = (value: string, { transactions }: ViewUpdate) => {
    // Text put there from here, not typed
    if (!transactions.some((change) => change.annotation(ExternalChange))) {
      draft.type(value);
    }
  };

  // Capture, to be there before CodeMirror, which leaves alone an event already
  // dealt with.
  const handlePaste = (event: React.ClipboardEvent) => {
    const { clipboardData } = event;
    const [file] = clipboardData.files;
    // Spreadsheets add a picture of the cells to their text
    const picture =
      file?.type.startsWith("image/") && clipboardData.getData("text/plain");
    if (!file || picture) {
      draft.notePaste(clipboardData);
      return;
    }
    event.preventDefault();
    void handleFiles(pastedEntries(clipboardData, new Date()));
  };

  const mode = useEditorGrammar(language);
  const isRenderable = RENDERABLE.has(language);

  const renderEditor = (height: string) => (
    <CodeEditor
      className={cn(
        "h-full transition-colors",
        held && "border-ring ring-2 ring-ring/30"
      )}
      extensions={mode}
      height={height}
      onChange={handleCodeChange}
      onDropCapture={keepFromEditor}
      onPasteCapture={handlePaste}
      placeholder={m.upload_code_placeholder()}
      value={code}
    />
  );

  const renderPreview = () =>
    language === "svg" ? (
      // Always SvgImage (a blob in an <img>), never inline in the DOM: scripts in the SVG
      // would run.
      <SvgImage
        alt={m.code_tab_preview()}
        className="h-full min-h-0"
        source={code}
      />
    ) : (
      <MermaidDiagram
        className="h-full min-h-0"
        code={code}
        debounceMs={EDITOR_DEBOUNCE_MS}
        title={m.mermaid_diagram()}
      />
    );

  const handlePaneChange = (value: unknown) =>
    setPane(value === "preview" ? "preview" : "edit");

  const submit = () => {
    if (code.trim().length > 0) {
      onSubmit({
        content: code,
        language,
        title: draft.title.trim() || undefined,
      });
      setExpanded(false);
    }
  };

  const handleSubmit = (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (code.trim().length === 0) {
      event.currentTarget.querySelector<HTMLElement>(".cm-content")?.focus();
    }
    submit();
  };

  const nameAndLanguage = (
    <>
      <Input
        aria-label={m.code_name_label()}
        autoCapitalize="off"
        autoComplete="off"
        className="flex-1 font-mono placeholder:font-sans"
        maxLength={TITLE_MAX}
        onChange={(event) => draft.setTitle(event.target.value)}
        placeholder={m.code_name_placeholder()}
        spellCheck={false}
        value={draft.title}
      />
      <LanguageSelect
        language={language}
        onPick={draft.pick}
        picked={draft.picked}
      />
    </>
  );

  return (
    <form className="flex flex-col gap-3" id={id} onSubmit={handleSubmit}>
      <div className="flex items-center gap-1.5">
        {nameAndLanguage}
        <Button
          aria-label={m.code_editor_expand()}
          className="size-8 text-muted-foreground"
          onClick={() => setExpanded(true)}
          size="icon"
          type="button"
          variant="ghost"
        >
          <IconArrowsMaximize />
        </Button>
      </div>
      {isRenderable ? (
        <Tabs onValueChange={handlePaneChange} value={pane}>
          <TabsList>
            <TabsTrigger value="edit">{m.code_tab_edit()}</TabsTrigger>
            <TabsTrigger value="preview">{m.code_tab_preview()}</TabsTrigger>
          </TabsList>
          <TabsContent className="min-w-0" keepMounted value="edit">
            {renderEditor("300px")}
          </TabsContent>
          {/* flex-none: same reason as the dialog's preview tab below. */}
          <TabsContent
            className="h-[300px] min-w-0 flex-none"
            keepMounted
            value="preview"
          >
            {renderPreview()}
          </TabsContent>
        </Tabs>
      ) : (
        renderEditor("300px")
      )}

      <Dialog onOpenChange={setExpanded} open={expanded}>
        {/* Wider side by side, or the editor and the diagram are both too narrow. */}
        <DialogContent
          className={
            isRenderable
              ? "w-[95vw] max-w-6xl sm:max-w-6xl"
              : "w-[92vw] max-w-4xl sm:max-w-4xl"
          }
        >
          <DialogHeader>
            <DialogTitle>{m.upload_tab_code()}</DialogTitle>
          </DialogHeader>
          <div className="flex items-center gap-1.5">{nameAndLanguage}</div>
          {isRenderable ? (
            <>
              {/* Wide screens: editor and diagram side by side. */}
              <div className="hidden min-w-0 gap-3 sm:grid sm:grid-cols-2">
                {renderEditor(EXPANDED_EDITOR_HEIGHT)}
                <div className="h-[65vh] min-w-0">{renderPreview()}</div>
              </div>
              {/* Narrow screens cannot fit two columns, so fall back to tabs. */}
              <Tabs
                className="min-w-0 sm:hidden"
                onValueChange={handlePaneChange}
                value={pane}
              >
                <TabsList>
                  <TabsTrigger value="edit">{m.code_tab_edit()}</TabsTrigger>
                  <TabsTrigger value="preview">
                    {m.code_tab_preview()}
                  </TabsTrigger>
                </TabsList>
                <TabsContent className="min-w-0" keepMounted value="edit">
                  {renderEditor(EXPANDED_EDITOR_HEIGHT)}
                </TabsContent>
                {/* flex-none: TabsContent defaults to flex-1 (basis 0), which
                    overrides h-[65vh]; the preview inside is absolute and adds
                    no height, so the box would collapse to 0. */}
                <TabsContent
                  className="h-[65vh] min-w-0 flex-none"
                  keepMounted
                  value="preview"
                >
                  {renderPreview()}
                </TabsContent>
              </Tabs>
            </>
          ) : (
            renderEditor(EXPANDED_EDITOR_HEIGHT)
          )}
          <PanelButton label={m.upload_send_snippet()} onClick={submit} />
        </DialogContent>
      </Dialog>
    </form>
  );
}

/** Follows the snippet until a language is chosen, and says that it does. */
function LanguageSelect({
  language,
  onPick,
  picked,
}: {
  language: string;
  onPick: (language: string | null) => void;
  /** Chosen by hand. `null` follows the name and the text. */
  picked: string | null;
}) {
  return (
    <Select
      onValueChange={(value) => onPick(value === AUTO ? null : value)}
      value={picked ?? AUTO}
    >
      <SelectTrigger aria-label={m.common_language()} className="shrink-0">
        <SelectValue>
          {languageLabel(language) ?? language}
          {picked === null && (
            <span className="text-muted-foreground">
              {m.code_language_auto()}
            </span>
          )}
        </SelectValue>
      </SelectTrigger>
      <SelectContent align="end" className="max-h-80">
        <SelectItem value={AUTO}>{m.code_language_automatic()}</SelectItem>
        {[...LANGUAGE_LABELS].map(([value, label]) => (
          <SelectItem key={value} value={value}>
            {label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

/** A dropped file is for `useFileIntake`, once the event reaches the window. */
function keepFromEditor(event: React.DragEvent) {
  if (event.dataTransfer.files.length > 0) {
    event.preventDefault();
  }
}

const NO_GRAMMAR: Extension[] = [];

/** The editor's colours for a language. None while they load, or without a grammar. */
function useEditorGrammar(language: string): Extension[] {
  const [, notifyLoaded] = useReducer((count: number) => count + 1, 0);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      if ((await loadEditorGrammar(language)) && !cancelled) {
        notifyLoaded();
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [language]);

  const grammar = editorGrammar(language);
  return grammar ? [grammar] : NO_GRAMMAR;
}
