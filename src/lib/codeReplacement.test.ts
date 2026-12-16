import { describe, expect, it } from "vitest";
import {
  expandCodeReplacements,
  parseCodeReplacementTable,
  serializeCodeReplacementTable,
} from "./codeReplacement";

describe("codeReplacement", () => {
  it("parses tab-separated Photo Mechanic tables and ignores comments/blank lines", () => {
    const raw = [
      "# Wedding VIPs",
      "",
      "br\t新娘林小姐",
      "gr\t新郎陳先生",
      "23\tMichael Jordan",
      "malformed line without tab",
    ].join("\n");
    const table = parseCodeReplacementTable(raw);
    expect(table).toEqual({
      br: "新娘林小姐",
      gr: "新郎陳先生",
      "23": "Michael Jordan",
    });
    expect(serializeCodeReplacementTable(table)).toContain("br\t新娘林小姐");
  });

  it("expands \\code\\ tokens cleanly without touching unknown codes", () => {
    const table = { br: "新娘林小姐", "23": "Michael Jordan" };
    const res = expandCodeReplacements("入場 \\br\\ 與 \\23\\ 合照 \\unknown\\", table);
    expect(res.replaced).toBe(true);
    expect(res.text).toBe("入場 新娘林小姐 與 Michael Jordan 合照 \\unknown\\");
  });

  it("supports custom single-char delimiters", () => {
    const table = { s1: "台北 101" };
    const res = expandCodeReplacements("夜景 =s1= 煙火", table, "=");
    expect(res.replaced).toBe(true);
    expect(res.text).toBe("夜景 台北 101 煙火");
  });
});
