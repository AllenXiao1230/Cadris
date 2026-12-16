import { describe, expect, it } from "vitest";
import { findLibraryItemIndexForPath, pickLatestIngestedPhoto } from "./liveIngest";
import type { LibraryItem, Photo } from "../types/photo";

function makePhoto(overrides: Partial<Photo> & { relativePath: string }): Photo {
  const { relativePath, ...rest } = overrides;
  return {
    path: `/studio/${relativePath}`,
    relativePath,
    name: relativePath.split("/").pop() ?? relativePath,
    extension: "arw",
    size: 24_000_000,
    modifiedAt: 1000,
    decision: "unreviewed",
    rating: 0,
    ...rest,
  };
}

describe("liveIngest helpers", () => {
  it("prefers brand-new photos matching watcher changedPaths", () => {
    const oldPhoto = makePhoto({ relativePath: "DSC0001.ARW", modifiedAt: 1000 });
    const incomingA = makePhoto({ relativePath: "DSC0002.ARW", modifiedAt: 1005 });
    const incomingB = makePhoto({ relativePath: "DSC0003.ARW", modifiedAt: 1009 });
    const previous = new Set([oldPhoto.relativePath]);

    const latest = pickLatestIngestedPhoto(
      [oldPhoto, incomingA, incomingB],
      ["DSC0002.ARW", "DSC0003.ARW"],
      previous,
    );
    expect(latest?.relativePath).toBe("DSC0003.ARW");
  });

  it("falls back to most recently modified photo when changedPaths is empty", () => {
    const a = makePhoto({ relativePath: "IMG_01.JPG", modifiedAt: 2000 });
    const b = makePhoto({ relativePath: "IMG_02.JPG", modifiedAt: 2500 });
    const latest = pickLatestIngestedPhoto([a, b], [], new Set([a.relativePath, b.relativePath]));
    expect(latest?.relativePath).toBe("IMG_02.JPG");
  });

  it("finds paired RAW+JPG item index by secondary relative path", () => {
    const raw = makePhoto({ relativePath: "SHOT_10.RAF", extension: "raf" });
    const jpg = makePhoto({ relativePath: "SHOT_10.JPG", extension: "jpg" });
    const items: LibraryItem[] = [
      { key: "pair:SHOT_10", kind: "pair", primary: jpg, photos: [jpg, raw] },
    ];
    expect(findLibraryItemIndexForPath(items, "SHOT_10.RAF")).toBe(0);
    expect(findLibraryItemIndexForPath(items, "MISSING.RAF")).toBe(-1);
  });
});
