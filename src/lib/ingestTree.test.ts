import { expect, it } from "vitest";
import { excludedFileKeys, destinationLevel, fileKey, localDate, pairId, selection, sourceLevel, sourceScope, togglePairs } from "./ingestTree";
import type { IngestBrowseFile } from "../types/ingest";

const cards = ["a", "b"].map(id => ({ id, path: "/" + id, label: id, removable: true, offsetSeconds: 2 }));
const config = { includeVideos: true, includeSidecars: true };
const jpg: IngestBrowseFile = {
  sourceId: "a", relativePath: "DCIM/100/one.JPG", fileName: "one.JPG", extension: "jpg", mediaKind: "photo",
  isRaw: false, size: 20, modifiedAt: 0, capturedDate: "2026-12-16", capturedDisplay: "2026-12-16 23:59:59",
  cameraKey: "A", pairKey: "one",
};
const raw = { ...jpg, isRaw: true, relativePath: "DCIM/100/one.ARW", fileName: "one.ARW" };
const sidecar = { ...jpg, mediaKind: "sidecar" as const, relativePath: "DCIM/100/one.XMP", fileName: "one.XMP" };
const old = { ...jpg, pairKey: "old", relativePath: "DCIM/101/old.JPG", capturedDisplay: "2026-12-15 10:00:00" };
const files = [jpg, raw, sidecar, old, { ...jpg, sourceId: "b" }];

it("uses corrected wall time and falls back to the nearest visible parent", () => {
  const scope = sourceScope(files, cards, {}, config, "2026-12-17");
  expect(scope.otherDates).toBe(1);
  expect(scope.dates[0]).toEqual({ date: "2026-12-17", fileCount: 4, totalBytes: 80 });
  const tree = sourceLevel(scope.visible, "a", "DCIM/101");
  expect(tree.dir).toBe("DCIM");
  expect(tree.folders.map(([name]) => name)).toEqual(["100"]);
  expect(sourceScope(files, cards, { A: -5 }, config, "2026-12-17").visible).toHaveLength(0);
  expect(sourceScope(files, cards, {}, { ...config, includeSidecars: false }, "").mediaExcluded).toBe(1);
});

it("links only siblings on the same card and checks a mixed folder in one click", () => {
  const scope = sourceScope(files, cards, {}, config, "");
  const pair = scope.pairs.get(pairId(raw))!;
  const decisions = togglePairs(pair, new Set());
  const excluded = excludedFileKeys(files, decisions);
  expect(excluded).toEqual(new Set([fileKey(jpg), fileKey(raw), fileKey(sidecar)]));
  expect(selection(pair, excluded).count).toBe(0);
  expect(selection(files, excluded).mixed).toBe(true);
  expect(selection(files, excludedFileKeys(files, togglePairs(files, decisions))).checked).toBe(true);
});

it("merges existing and pending folders, filters by name or local mtime, and keeps roles separate", () => {
  const date = "2026-12-17";
  const timestamp = new Date(2026, 11, 17, 0, 1).getTime() / 1000;
  expect(localDate(new Date(timestamp * 1000))).toBe(date);
  const disk = ["old","hidden","20261217a","x2026-12-17","recent"].map(name => ({
    name, isDir: true, isPhoto: false, size: 0, modifiedAt: name === "recent" ? timestamp : 0,
  }));
  const folders = ["old/deep","new"].map(relativeDir => ({ relativeDir, role: "primary" as const, fileCount: 310, totalBytes: 90 }));
  const result = destinationLevel(disk, folders, [], "primary", "", date, false);
  expect(result.items.find(f => f.name === "old")).toMatchObject({ pending: 310, disk: disk[0] });
  expect(result.items).toHaveLength(5);
  expect(result.hidden).toBe(1);
  expect(destinationLevel(disk, folders, [], "secondary", "", date, false).hidden).toBe(2);
  expect(destinationLevel(disk, folders, [], "primary", "", date, true).items).toHaveLength(6);
});

it("keeps hidden siblings in sync when changing media rules", () => {
  const noXmp = sourceScope(files, cards, {}, { ...config, includeSidecars: false }, "");
  const filtered = noXmp.pairs.get(pairId(jpg))!;
  const excluded = togglePairs(filtered, new Set());
  expect(excludedFileKeys(files, excluded)).toEqual(new Set([fileKey(jpg), fileKey(raw), fileKey(sidecar)]));
  expect(excludedFileKeys(noXmp.visible, excluded).size).toBe(2);
  expect(excludedFileKeys(files, togglePairs(filtered, excluded)).size).toBe(0);
});
