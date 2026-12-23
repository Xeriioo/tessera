import { expect, it } from "vite-plus/test";

import { diffMarks } from "./diff-lines";

it("tells added and removed lines from a diff's own", () => {
  const diff = `diff --git a/q.sql b/q.sql
--- a/q.sql
+++ b/q.sql
@@ -1,3 +1,3 @@
 SELECT 1;
--- an old comment
+-- a new one`;
  expect(diffMarks(diff.split("\n"))).toEqual([
    null,
    "file",
    "file",
    "hunk",
    null,
    "removed",
    "added",
  ]);
});
