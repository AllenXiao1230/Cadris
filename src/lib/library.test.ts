import { describe, expect, it } from "vitest";
import type { AssistanceResult, GalleryRow, Photo } from "../types/photo";
import {
  buildBurstGroups,
  buildLibraryItems,
  collapseBurstItems,
  galleryRowForIndex,
  selectionForItem,
  thumbnailCacheKeys,
  verticalGridTarget,
} from "./library";

const photo = (relativePath: string, extension = "JPG", capturedAt?: string): Photo => ({
  path: `/library/${relativePath}`,
  relativePath,
  name: relativePath.split("/").at(-1)!,
  extension,
  size: 1000,
  modifiedAt: 1,
  capturedAt,
  decision: "unreviewed",
  rating: 0,
});

describe("photo library model", () => {
  it("keeps RAW and rendered partners in one selection item", () => {
    const items = buildLibraryItems([photo("set/frame.RAF", "RAF"), photo("set/frame.JPG")]);
    expect(items).toHaveLength(1);
    expect(items[0]).toMatchObject({ kind: "pair", primary: { extension: "JPG" } });
  });

  it("supports single, Command and Shift selection without splitting a pair", () => {
    const items = buildLibraryItems([photo("a.JPG"), photo("b.RAF", "RAF"), photo("b.JPG"), photo("c.JPG")]);
    const first = selectionForItem(items, 0, [], null, {});
    const command = selectionForItem(items, 1, first.selection, first.anchor, { metaKey: true });
    const range = selectionForItem(items, 2, command.selection, command.anchor, { shiftKey: true, metaKey: true });
    expect(first.selection).toEqual(["a.JPG"]);
    expect(command.selection).toEqual(expect.arrayContaining(["a.JPG", "b.RAF", "b.JPG"]));
    expect(range.selection).toEqual(expect.arrayContaining(["a.JPG", "b.RAF", "b.JPG", "c.JPG"]));
  });

  it("groups adjacent timestamped frames as a burst with configurable gap", () => {
    const items = buildLibraryItems([
      photo("burst/01.JPG", "JPG", "2026:09:09 12:00:00"),
      photo("burst/02.JPG", "JPG", "2026:09:09 12:00:02"),
      photo("burst/03.JPG", "JPG", "2026:09:09 12:00:04"),
    ]);
    expect(buildBurstGroups(items, 1500)).toHaveLength(0);
    expect(buildBurstGroups(items, 2500)[0].photos).toHaveLength(3);
  });

  it("derives consistent thumbnail cache keys across grid and original variants", () => {
    const sample = photo("set/frame.RAF", "RAF");
    const grid = thumbnailCacheKeys("/lib", sample, "grid", "quality", true);
    const original = thumbnailCacheKeys("/lib", sample, "original", "quality", true);
    expect(grid.profile).toBe("quality");
    expect(grid.cacheOnly).toBe(false);
    expect(original.profile).toBe("balanced");
    expect(original.cacheOnly).toBe(true);
    expect(grid.requestKey).not.toBe(original.requestKey);
  });

  it("navigates vertically across square and justified gallery rows", () => {
    expect(verticalGridTarget(1, 1, 10, "square", 4, [])).toBe(5);
    expect(verticalGridTarget(1, -1, 10, "square", 4, [])).toBe(0);
    const items = buildLibraryItems([photo("a.JPG"), photo("b.JPG"), photo("c.JPG"), photo("d.JPG")]);
    const rows: GalleryRow[] = [
      { top: 0, height: 100, items: [{ item: items[0], index: 0, ratio: 1, width: 100 }, { item: items[1], index: 1, ratio: 1, width: 100 }] },
      { top: 114, height: 100, items: [{ item: items[2], index: 2, ratio: 1, width: 100 }, { item: items[3], index: 3, ratio: 1, width: 100 }] },
    ];
    expect(galleryRowForIndex(rows, 0)).toBe(0);
    expect(galleryRowForIndex(rows, 3)).toBe(1);
    expect(galleryRowForIndex(rows, 4)).toBe(-1);
    expect(galleryRowForIndex([], 0)).toBe(-1);
    expect(verticalGridTarget(1, 1, 4, "photo", 2, rows)).toBe(3);
    expect(verticalGridTarget(2, -1, 4, "photo", 2, rows)).toBe(0);
  });

  it("collapses burst groups to the preferred cover and preserves cover-only photos", () => {
    const items = buildLibraryItems([
      photo("burst/01.JPG", "JPG", "2026:09:09 12:00:00"),
      photo("burst/02.RAF", "RAF", "2026:09:09 12:00:01"),
      photo("burst/02.JPG", "JPG", "2026:09:09 12:00:01"),
      photo("burst/03.JPG", "JPG", "2026:09:09 12:00:02"),
      photo("solo.JPG", "JPG", "2026:09:09 12:05:00"),
    ]);
    const groups = buildBurstGroups(items, 1500);
    expect(groups).toHaveLength(1);
    const groupId = groups[0].id;

    const aiMap = new Map<string, AssistanceResult>([
      ["burst/02.JPG", { relativePath: "burst/02.JPG", qualityScore: 91, blurHint: false, exposureHint: null, recommendedBest: true }],
      ["burst/03.JPG", { relativePath: "burst/03.JPG", qualityScore: 70, blurHint: false, exposureHint: null, recommendedBest: false }],
    ]);

    // AI recommendedBest becomes cover, and its photos only include the cover's RAW+JPEG pair (Decision #2).
    const collapsedAi = collapseBurstItems(items, groups, new Map(), aiMap, new Set());
    expect(collapsedAi).toHaveLength(2);
    expect(collapsedAi[0].primary.relativePath).toBe("burst/02.JPG");
    expect(collapsedAi[0].stackGroupId).toBe(groupId);
    expect(collapsedAi[0].stackCount).toBe(3);
    expect(collapsedAi[0].photos.map((member) => member.relativePath)).toEqual(["burst/02.RAF", "burst/02.JPG"]);

    // Manual burstBestFrames overrides AI recommendedBest.
    const collapsedManual = collapseBurstItems(items, groups, new Map([[groupId, "burst/03.JPG"]]), aiMap, new Set());
    expect(collapsedManual[0].primary.relativePath).toBe("burst/03.JPG");
    expect(collapsedManual[0].photos.map((member) => member.relativePath)).toEqual(["burst/03.JPG"]);

    // Expanding the group restores all 3 burst frames inline.
    const expanded = collapseBurstItems(items, groups, new Map(), aiMap, new Set([groupId]));
    expect(expanded).toHaveLength(4);
    expect(expanded.every((item) => item.stackGroupId === undefined)).toBe(true);
  });
});
