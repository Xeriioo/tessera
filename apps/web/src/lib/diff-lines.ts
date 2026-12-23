export type DiffMark = "added" | "file" | "hunk" | "removed" | null;

/**
 * What each line of a diff is. A file's `---` and `+++` come as a pair, which
 * tells them from a removed line that starts with two dashes.
 */
export function diffMarks(lines: readonly string[]): DiffMark[] {
  let isNewName = false;
  return lines.map((line, index) => {
    if (isNewName) {
      isNewName = false;
      return "file";
    }
    if (line.startsWith("--- ") && lines[index + 1]?.startsWith("+++ ")) {
      isNewName = true;
      return "file";
    }
    if (line.startsWith("@@")) {
      return "hunk";
    }
    if (line.startsWith("+")) {
      return "added";
    }
    return line.startsWith("-") ? "removed" : null;
  });
}
