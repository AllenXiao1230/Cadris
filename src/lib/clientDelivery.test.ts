import { describe, expect, it } from "vitest";
import { changesReply, matchesReply, type ComparisonRow } from "./clientDelivery";

const row: ComparisonRow = {
  id: "a", item: "1", path: "a.jpg",
  mine: { decision: "keep", rating: 4, note: "原備註" },
  client: { decision: "unreviewed", rating: 0, note: "精修" },
};
const all = { flags: true, stars: true, notes: true };
describe("client feedback filters", () => {
  it("separates unreturned photos from explicit decisions", () => {
    const empty = { ...row, client: null };
    expect(matchesReply(empty, "mine")).toBe(true);
    expect(matchesReply(empty, "different")).toBe(false);
    expect(changesReply(empty, all)).toBe(false);
    expect(changesReply(row, { ...all, notes: false })).toBe(false);
  });
  it("compares disagreement only for fields the client supplied", () => {
    expect(matchesReply(row, "notes")).toBe(true);
    expect(matchesReply(row, "different")).toBe(true);
    expect(matchesReply({ ...row, client: row.mine }, "chosen")).toBe(true);
    expect(matchesReply({ ...row, client: row.mine }, "different")).toBe(false);
    expect(changesReply({ ...row, client: { ...row.mine, decision: "reject" } }, all)).toBe(true);
  });
  it("keeps multiline comments and does not append identical feedback twice", () => {
    expect(changesReply(row, all)).toBe(true);
    expect(changesReply({ ...row, mine: { ...row.mine, note: "原備註\n客戶：精修" } }, all)).toBe(false);
  });
});
