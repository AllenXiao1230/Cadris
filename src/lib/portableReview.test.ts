import { expect, it } from "vitest";
import { emptyAdvancedFilter } from "./constants";
import { indexPhotos, scanOrder } from "./library";
import { nextUnreviewed, readPortableView, type PortableView } from "./portableReview";
import type { Photo } from "../types/photo";

const saved: PortableView = {
  version: 1, search: "IMG", advancedFilter: { ...emptyAdvancedFilter, camera: "A", minRating: "3" },
  sortBy: "name-asc", stackMode: "burst", expanded: ["seq-1"], gridMode: "photo", gridSize: 180,
  view: "loupe", burstGapMs: 1500, threshold: 0.86, semantic: false, personId: null,
};

it("restores the allowlisted workspace while rejecting invalid filter, size or format", () => {
  expect(readPortableView(JSON.parse(JSON.stringify(saved)))).toEqual(saved);
  for (const patch of [{ gridSize: 0 }, { version: 2 }, { search: [] }, { expanded: [4] },
    { advancedFilter: { camera: 42 } }, { advancedFilter: { colorLabel: "bogus" } }]) {
    expect(readPortableView({ ...saved, ...patch })).toBeNull();
  }
});

const photos = ["a", "b", "c"].map((name, index) => ({
  name, relativePath: name, photoId: String(index), extension: "JPG",
  rating: 5 - index, decision: name === "b" ? "keep" : "unreviewed",
} as Photo));

it("finds the next eligible unreviewed photo even when the anchor was reviewed and filtered out", () => {
  const eligible = new Set(["a", "c"]);
  expect(nextUnreviewed(photos, eligible, "b", "rating-desc", new Map())?.name).toBe("c");
  expect(nextUnreviewed(photos, eligible, "b", "name-desc", new Map())?.name).toBe("a");
  expect(nextUnreviewed(photos, eligible, "c", "name-asc", new Map())).toBeUndefined();
  expect(nextUnreviewed(photos, eligible, "missing", "name-asc", new Map())).toBeUndefined();
});

it("uses the persistent ID for equal names across different scan orders", () => {
  for (const sequence of [photos, [...photos].reverse()]) {
    const index = indexPhotos(sequence.map(p => ({ ...p, name: "frame.jpg" })));
    expect(scanOrder(index, "name-asc")?.map(p => p.stableId)).toEqual(["0", "1", "2"]);
  }
});
