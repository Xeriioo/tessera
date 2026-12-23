import { detectLanguage, languageFromPath } from "@tessera/upload/languages";
import { useRef, useState } from "react";

import { pastedLanguage } from "@/lib/paste-source";

/**
 * The snippet being written: its text, its name, and the language they make it.
 * The name decides first, as it does for a file, then what the clipboard said,
 * then the text itself. Choosing one by hand settles it.
 */
export function useSnippetDraft(initialCode: string, initialTitle: string) {
  const [code, setCode] = useState(initialCode);
  const [title, setTitle] = useState(initialTitle);
  const [picked, setPicked] = useState<string | null>(null);
  const [found, setFound] = useState<Found | null>(() => read(initialCode));
  /** The file the text came from. Its name leaves with the text. */
  const [openedAs, setOpenedAs] = useState<string | null>(null);
  // A paste is seen before the change it makes
  const pasted = useRef<{ language: string; text: string } | null>(null);

  const type = (value: string) => {
    const paste = pasted.current;
    pasted.current = null;
    setCode(value);
    if (value === "") {
      setFound(null);
      if (title === openedAs) {
        setTitle("");
      }
      return;
    }
    if (paste && sameText(paste.text, value)) {
      setFound({ language: paste.language, stated: true });
    } else if (!found?.stated) {
      // Unsure is not a reason to drop the last guess
      setFound((last) => read(value) ?? last);
    }
  };

  return {
    code,
    language:
      picked ?? languageFromPath(title) ?? found?.language ?? "plaintext",
    /** Keeps what the clipboard says about the text it is about to insert. */
    notePaste: (data: DataTransfer) => {
      const language = pastedLanguage(data);
      pasted.current = language
        ? { language, text: data.getData("text/plain") }
        : null;
    },
    open: (name: string, text: string) => {
      setCode(text);
      setTitle(name);
      setOpenedAs(name);
      setPicked(null);
      setFound(read(text));
    },
    pick: setPicked,
    picked,
    setTitle,
    title,
    type,
  };
}

interface Found {
  language: string;
  /** Said by the clipboard rather than guessed, so typing does not undo it. */
  stated: boolean;
}

function read(code: string): Found | null {
  const language = detectLanguage(code);
  return language ? { language, stated: false } : null;
}

function sameText(one: string, other: string): boolean {
  return one.replaceAll("\r\n", "\n") === other;
}
