import { describe, expect, it } from "vite-plus/test";

import { decodeText } from "./decode-text";

const utf8 = (text: string) => new TextEncoder().encode(text);

describe("decodeText", () => {
  it("reads UTF-8 and leaves a byte order mark out", () => {
    expect(decodeText(utf8("let é = 1;"))).toBe("let é = 1;");
    expect(decodeText(Uint8Array.of(0xef, 0xbb, 0xbf, 0x61))).toBe("a");
    expect(decodeText(new Uint8Array())).toBe("");
  });

  it("reads what older tools on Windows save", () => {
    expect(decodeText(Uint8Array.of(0x63, 0x61, 0x66, 0xe9))).toBe("café");
    expect(decodeText(Uint8Array.of(0xff, 0xfe, 0x61, 0, 0x62, 0))).toBe("ab");
  });

  it("refuses a file that is not text", () => {
    // How an MPEG transport stream starts, which also ends in .ts
    expect(decodeText(Uint8Array.of(0x47, 0x40, 0, 0x10, 0))).toBeNull();
  });
});
