import { describe, expect, it } from "vitest";
import type { AssistanceResult, GalleryRow, Photo } from "../types/photo";
import {
  applyPhotoChanges,
  indexPhotos,
  scanOrder,
  buildBurstGroups,
  buildLibraryItems,
  buildVisualGroupsFromClusters,
  collapseBurstItems,
  collapsePhotoStacks,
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
  it("keeps numeric and date order stable across review changes and rescans", () => {
    const photos = [
      photo("a/10.JPG", "JPG", "2026:10:11 10:00:00"),
      photo("a/2.JPG", "JPG", "2026:10:11 10:00:01"),
      photo("b/2.JPG"),
    ];
    const index = indexPhotos(photos);
    const order = scanOrder(index, "name-asc")!;
    expect(order.map((entry) => entry.position)).toEqual([1, 2, 0]);
    expect(scanOrder(index, "name-desc")!.map((entry) => entry.position)).toEqual([0, 1, 2]);
    expect(scanOrder(index, "captured-newest")!.map((entry) => entry.position)).toEqual([1, 0, 2]);
    expect(scanOrder(index, "captured-oldest")!.map((entry) => entry.position)).toEqual([2, 0, 1]);
    expect(scanOrder(index, "rating-desc")).toBeNull();
    expect(scanOrder(index, "quality-desc")).toBeNull();

    const edited = applyPhotoChanges(photos, index, [
      { paths: ["a/2.JPG", "removed.JPG"], patch: { decision: "keep" } },
      { paths: ["a/2.JPG"], patch: { rating: 4, note: "test" } },
    ]);
    expect(edited[order[0].position]).toMatchObject({ decision: "keep", rating: 4, note: "test" });
    expect(photos[1].decision).toBe("unreviewed");
    expect(edited[0]).toBe(photos[0]);
    expect(edited[2]).toBe(photos[2]);
    expect(indexPhotos(edited.slice(1)).get("a/2.JPG")?.position).toBe(0);
  });

  it("pairs only visible partners and keeps separate folders and unmatched formats in place", () => {
    const photos = [
      photo("day/a.RAF", "RAF"), photo("day/b.JPG"), photo("day/A.JPG"),
      photo("day/b.PNG", "PNG"), photo("other/a.JPG"),
    ];
    const index = indexPhotos(photos);
    const items = buildLibraryItems(photos, index);
    expect(items.map((item) => item.primary.relativePath)).toEqual(["day/A.JPG", "day/b.JPG", "day/b.PNG", "other/a.JPG"]);
    expect(items[0].photos).toEqual([photos[0], photos[2]]);
    expect(buildLibraryItems(photos.filter((p) => p !== photos[2]), index).every((item) => item.kind === "photo")).toBe(true);
  });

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

  it("builds visual similarity stacks from SigLIP 2 clusters and falls back to pHash when unindexed", () => {
    const photos = [
      photo("scene/a.JPG", "JPG"),
      photo("scene/a.RAF", "RAF"),
      photo("scene/b.JPG", "JPG"),
      photo("scene/c.JPG", "JPG"),
    ];
    const items = buildLibraryItems(photos);
    const aiMap = new Map<string, AssistanceResult>([
      ["scene/a.JPG", { relativePath: "scene/a.JPG", blurHint: false, sharpnessScore: 70, qualityScore: 72, faceCount: 0, recommendedBest: false, similarGroup: "相似：scene/b.JPG", engine: "local-vision" }],
      ["scene/b.JPG", { relativePath: "scene/b.JPG", blurHint: false, sharpnessScore: 88, qualityScore: 91, faceCount: 0, recommendedBest: true, similarGroup: "相似：scene/a.JPG", engine: "local-vision" }],
    ]);

    // SigLIP 2 clusters take precedence and deduplicate RAW+JPEG pairs cleanly.
    const semanticResult = buildVisualGroupsFromClusters(
      items,
      [{ id: "visual:scene/a.JPG", paths: ["scene/a.JPG", "scene/a.RAF", "scene/b.JPG"] }],
      aiMap,
    );
    expect(semanticResult.usedFallback).toBe(false);
    expect(semanticResult.groups).toHaveLength(1);
    expect(semanticResult.groups[0].photos.map((p) => p.relativePath)).toEqual(["scene/a.JPG", "scene/b.JPG"]);

    const stacked = collapsePhotoStacks(items, semanticResult.groups, new Map(), aiMap, new Set(), "visual");
    expect(stacked).toHaveLength(2);
    expect(stacked[0].stackKind).toBe("visual");
    expect(stacked[0].stackCount).toBe(2);
    expect(stacked[0].primary.relativePath).toBe("scene/b.JPG");

    // When no semantic clusters exist, fallback groups via pHash similarGroup hints.
    const fallbackResult = buildVisualGroupsFromClusters(items, [], aiMap);
    expect(fallbackResult.usedFallback).toBe(true);
    expect(fallbackResult.groups).toHaveLength(1);
    expect(fallbackResult.groups[0].photos.map((p) => p.relativePath)).toEqual(["scene/a.JPG", "scene/b.JPG"]);
  });

  it("pairs same-stem HEIC and MOV files as an Apple Live Photo while keeping standalone MP4 separate", () => {
    const photos = [
      photo("trip/IMG_001.HEIC", "HEIC"),
      photo("trip/IMG_001.MOV", "MOV"),
      photo("trip/CLIP_002.MP4", "MP4"),
    ];
    const items = buildLibraryItems(photos, indexPhotos(photos));
    expect(items).toHaveLength(2);
    expect(items[0].kind).toBe("pair");
    expect(items[0].primary.relativePath).toBe("trip/IMG_001.HEIC");
    expect(items[0].livePhotoVideo?.relativePath).toBe("trip/IMG_001.MOV");
    expect(items[1].kind).toBe("photo");
    expect(items[1].primary.relativePath).toBe("trip/CLIP_002.MP4");
  });
});
