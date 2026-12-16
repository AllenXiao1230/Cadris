import { captureTime, comparePhotoNamesNumeric } from "./format";
import type { LibraryItem, Photo } from "../types/photo";

function comparePhotoRecencyDesc(left: Photo, right: Photo): number {
  if (right.modifiedAt !== left.modifiedAt) {
    return right.modifiedAt - left.modifiedAt;
  }
  const timeDelta = captureTime(right.capturedAt) - captureTime(left.capturedAt);
  if (timeDelta !== 0) {
    return timeDelta;
  }
  return comparePhotoNamesNumeric(right.name, left.name);
}

/**
 * Picks the newest ingested photo after a live watcher refresh.
 * Prefers newly arrived paths not present in `previousPaths`, falling back to
 * `changedPaths` and finally the most recently modified/captured photo in the library.
 */
export function pickLatestIngestedPhoto(
  photos: Photo[],
  changedPaths: readonly string[],
  previousPaths: ReadonlySet<string>,
): Photo | null {
  if (photos.length === 0) return null;

  const changedSet = new Set(changedPaths);
  const brandNew = photos.filter((photo) => !previousPaths.has(photo.relativePath));
  if (brandNew.length > 0) {
    const newAndChanged = brandNew.filter((photo) => changedSet.has(photo.relativePath));
    const pool = newAndChanged.length > 0 ? newAndChanged : brandNew;
    return [...pool].sort(comparePhotoRecencyDesc)[0] ?? null;
  }

  if (changedSet.size > 0) {
    const modified = photos.filter((photo) => changedSet.has(photo.relativePath));
    if (modified.length > 0) {
      return [...modified].sort(comparePhotoRecencyDesc)[0] ?? null;
    }
  }

  return [...photos].sort(comparePhotoRecencyDesc)[0] ?? null;
}

export function findLibraryItemIndexForPath(items: LibraryItem[], relativePath: string): number {
  return items.findIndex(
    (item) =>
      item.primary.relativePath === relativePath ||
      item.photos.some((photo) => photo.relativePath === relativePath) ||
      item.stackMembers?.some((photo) => photo.relativePath === relativePath),
  );
}
