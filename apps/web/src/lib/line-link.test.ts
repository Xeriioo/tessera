import { describe, expect, it } from "vite-plus/test";

import { linesIn, parseLineFragment, withLines } from "./line-link";

const SHARE = "https://tessera.test/s/ABC";
/** What a link-keyed share's fragment looks like. */
const KEY = "q1Zr0m8Yw3TfXb7LkP5dVnC2hJ9sGa4eRuKiOx6WyLE";

describe("parseLineFragment", () => {
  it("reads a line, a range, and either in one file of several", () => {
    expect(parseLineFragment("L10")).toEqual({ lines: { from: 10, to: 10 } });
    expect(parseLineFragment("L10-L20")).toEqual({
      lines: { from: 10, to: 20 },
    });
    expect(parseLineFragment("L20-10")).toEqual({
      lines: { from: 10, to: 20 },
    });
    expect(parseLineFragment("F2-L10-L20")).toEqual({
      file: 2,
      lines: { from: 10, to: 20 },
    });
  });

  it("reads nothing in anything else", () => {
    for (const fragment of ["", "L0", "L", "10", "L1-", "F0-L1", "l1", KEY]) {
      expect(parseLineFragment(fragment)).toBeNull();
    }
  });
});

describe("a link to lines", () => {
  const lines = { from: 10, to: 20 };

  it("goes in the fragment of a share the server can read", () => {
    const link = withLines(SHARE, { lines }, false);
    expect(link).toBe(`${SHARE}#L10-L20`);
    expect(linesIn(link, false)).toEqual({ lines });
    expect(withLines(link, null, false)).toBe(SHARE);
    expect(
      withLines(SHARE, { file: 3, lines: { from: 1, to: 1 } }, false)
    ).toBe(`${SHARE}#F3-L1`);
  });

  it("never touches a key in the fragment, nor copies it elsewhere", () => {
    const link = withLines(`${SHARE}#${KEY}`, { lines }, true);
    expect(link).toBe(`${SHARE}?lines=10-20#${KEY}`);
    expect(linesIn(link, true)).toEqual({ lines });
    expect(withLines(link, null, true)).toBe(`${SHARE}#${KEY}`);
    expect(new URL(link).search).not.toContain(KEY);
  });

  it("is not looked for where it cannot be", () => {
    expect(linesIn(`${SHARE}?lines=3`, false)).toBeNull();
    expect(linesIn(`${SHARE}?lines=x#${KEY}`, true)).toBeNull();
    expect(linesIn(`${SHARE}#L3`, true)).toBeNull();
  });
});
