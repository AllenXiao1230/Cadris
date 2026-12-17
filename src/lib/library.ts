import type {
  AssistanceResult,
  BurstGroup,
  GalleryRow,
  GridMode,
  LibraryItem,
  Photo,
  PreviewProfile,
  SelectionModifiers,
  SortOption,
  ThumbnailVariant,
  VisualSimilarityCluster,
} from "../types/photo";
import { RAW_EXTENSIONS, RENDERED_EXTENSIONS, VIDEO_EXTENSIONS } from "./constants";
import { captureTime, comparePhotoNames, comparePhotoNamesNumeric } from "./format";

export function thumbnailCacheKeys(
  root: string,
  photo: Pick<Photo, "relativePath" | "size" | "modifiedAt">,
  variant: ThumbnailVariant,
  selectedProfile: PreviewProfile,
  rawCacheOnly: boolean,
) {
  const profile: PreviewProfile = variant === "original" ? "balanced" : selectedProfile;
  const cacheOnly = variant === "original" && rawCacheOnly;
  const cacheKey = `${root}\u0000${photo.relativePath}\u0000${photo.size}\u0000${photo.modifiedAt}\u0000${profile}\u0000${cacheOnly}`;
  const requestKey = `${variant}\u0000${profile}\u0000${cacheOnly}\u0000${cacheKey}`;
  return { profile, cacheOnly, cacheKey, requestKey };
}

export function rowAt(rows: GalleryRow[], position: number) {
  let low = 0;
  let high = rows.length - 1;
  let answer = 0;
  while (low <= high) {
    const middle = Math.floor((low + high) / 2);
    if (rows[middle].top <= position) {
      answer = middle;
      low = middle + 1;
    } else {
      high = middle - 1;
    }
  }
  return answer;
}

const folderOf = (relativePath: string) => {
  const slash = Math.max(relativePath.lastIndexOf("/"), relativePath.lastIndexOf("\\"));
  return slash >= 0 ? relativePath.slice(0, slash).replace(/\\/g, "/") : "";
};

const photoPairKey = (photo: Photo) => {
  const folder = folderOf(photo.relativePath);
  const stem = photo.name.replace(/\.[^.]+$/, "").toLocaleLowerCase();
  return `${folder}/${stem}`;
};

type PhotoIndex = Map<string, { position: number; stableId: string; name: string; timestamp: number; pairKey?: string }>;

const LIVE_PHOTO_STILL_EXTENSIONS = new Set(["HEIC", "HEIF", "JPG", "JPEG"]);

// Only a scan changes paths, EXIF or positions. Review edits reuse the same index.
export function indexPhotos(photos: Photo[]): PhotoIndex {
  const index: PhotoIndex = new Map();
  const hasRawPair = photos.some((photo) => RAW_EXTENSIONS.has(photo.extension))
    && photos.some((photo) => RENDERED_EXTENSIONS.has(photo.extension));
  const hasLivePhotoPair = photos.some((photo) => photo.extension === "MOV")
    && photos.some((photo) => LIVE_PHOTO_STILL_EXTENSIONS.has(photo.extension));
  const mixed = hasRawPair || hasLivePhotoPair;
  photos.forEach((photo, position) => {
    index.set(photo.relativePath, {
      position,
      stableId: photo.photoId || photo.relativePath,
      name: photo.name,
      timestamp: captureTime(photo.capturedAt),
      pairKey: mixed ? photoPairKey(photo) : undefined,
    });
  });
  return index;
}

export type PhotoChange = {
  paths: string[];
  patch: Partial<Pick<Photo, "decision" | "rating" | "colorLabel" | "note">>;
};

export function applyPhotoChanges(photos: Photo[], index: PhotoIndex, changes: PhotoChange[]) {
  const next = photos.slice();
  for (const { paths, patch } of changes) {
    for (const path of paths) {
      const entry = index.get(path);
      if (entry) next[entry.position] = { ...next[entry.position], ...patch };
    }
  }
  return next;
}

export function scanOrder(index: PhotoIndex, sortBy: SortOption) {
  if (sortBy === "rating-desc" || sortBy === "quality-desc") return null;
  const direction = sortBy === "name-desc" || sortBy === "captured-newest" ? -1 : 1;
  const byName = sortBy === "name-asc" || sortBy === "name-desc";
  return [...index.values()].sort((left, right) => (byName
    ? direction * comparePhotoNamesNumeric(left.name, right.name)
    : direction * (left.timestamp - right.timestamp) || comparePhotoNames(left.name, right.name)) ||
    (left.stableId < right.stableId ? -1 : left.stableId > right.stableId ? 1 : 0));
}

export function buildLibraryItems(photos: Photo[], index?: PhotoIndex): LibraryItem[] {
  const single = (photo: Photo): LibraryItem => ({
    key: photo.relativePath, kind: "photo", primary: photo, photos: [photo],
  });
  const hasRawPair = photos.some((photo) => RAW_EXTENSIONS.has(photo.extension))
    && photos.some((photo) => RENDERED_EXTENSIONS.has(photo.extension));
  const hasLivePhotoPair = photos.some((photo) => VIDEO_EXTENSIONS.has(photo.extension) && photo.extension === "MOV")
    && photos.some((photo) => LIVE_PHOTO_STILL_EXTENSIONS.has(photo.extension));
  if (!hasRawPair && !hasLivePhotoPair) return photos.map(single);

  const candidates = new Map<string, Photo[]>();
  const keys = photos.map((photo) => {
    const key = index?.get(photo.relativePath)?.pairKey ?? photoPairKey(photo);
    const members = candidates.get(key);
    if (members) members.push(photo);
    else candidates.set(key, [photo]);
    return key;
  });
  const items: LibraryItem[] = [];
  photos.forEach((photo, position) => {
    const key = keys[position];
    const members = candidates.get(key);
    if (!members) return;
    if (members.length > 1) {
      const hasRaw = members.some((member) => RAW_EXTENSIONS.has(member.extension));
      const liveVideo = members.find((member) => member.extension === "MOV");
      const stillPrimary = members.find((member) => RENDERED_EXTENSIONS.has(member.extension));
      if (stillPrimary && (hasRaw || (liveVideo && LIVE_PHOTO_STILL_EXTENSIONS.has(stillPrimary.extension)))) {
        items.push({
          key: `pair:${key}`,
          kind: "pair",
          primary: stillPrimary,
          photos: members,
          livePhotoVideo: liveVideo && LIVE_PHOTO_STILL_EXTENSIONS.has(stillPrimary.extension) ? liveVideo : undefined,
        });
        candidates.delete(key);
        return;
      }
    }
    items.push(single(photo));
  });
  return items;
}

export function buildBurstGroups(items: LibraryItem[], gapMs = 1500, index?: PhotoIndex): BurstGroup[] {
  const byFolder = new Map<string, { photo: Photo; timestamp: number }[]>();
  for (const item of items) {
    const timestamp = index?.get(item.primary.relativePath)?.timestamp ?? captureTime(item.primary.capturedAt);
    if (!timestamp) continue;
    const folder = folderOf(item.primary.relativePath);
    const list = byFolder.get(folder);
    const entry = { photo: item.primary, timestamp };
    if (list) list.push(entry);
    else byFolder.set(folder, [entry]);
  }
  const groups: BurstGroup[] = [];
  byFolder.forEach((photos, folder) => {
    const ordered = photos.sort((left, right) => left.timestamp - right.timestamp);
    let sequence: { photo: Photo; timestamp: number }[] = [];
    const finish = () => {
      if (sequence.length >= 3) {
        groups.push({ id: `burst:${folder}:${sequence[0].timestamp}`, photos: sequence.map((entry) => entry.photo) });
      }
      sequence = [];
    };
    for (const entry of ordered) {
      const previous = sequence[sequence.length - 1];
      if (previous && entry.timestamp - previous.timestamp > gapMs) finish();
      sequence.push(entry);
    }
    finish();
  });
  return groups;
}

/**
 * Converts backend SigLIP 2 visual similarity clusters into visible stack groups.
 * When no semantic clusters exist yet, falls back to pHash `similarGroup` links from AI assistance.
 */
export function buildVisualGroupsFromClusters(
  items: LibraryItem[],
  clusters: VisualSimilarityCluster[],
  assistanceByPath: Map<string, AssistanceResult>,
): { groups: BurstGroup[]; usedFallback: boolean } {
  const itemByPath = new Map<string, LibraryItem>();
  for (const item of items) {
    for (const photo of item.photos) {
      itemByPath.set(photo.relativePath, item);
    }
  }

  if (clusters.length > 0) {
    const groups: BurstGroup[] = [];
    for (const cluster of clusters) {
      const seenKeys = new Set<string>();
      const members: Photo[] = [];
      for (const path of cluster.paths) {
        const item = itemByPath.get(path);
        if (!item || seenKeys.has(item.key)) continue;
        seenKeys.add(item.key);
        members.push(item.primary);
      }
      if (members.length >= 2) {
        groups.push({ id: cluster.id, photos: members });
      }
    }
    return { groups, usedFallback: false };
  }

  // Fallback: connect visible items via pHash `similarGroup: "相似：<otherPath>"` hints.
  const parent = new Map<string, string>();
  const find = (key: string): string => {
    let curr = key;
    while (parent.get(curr) !== curr) {
      const next = parent.get(curr) ?? curr;
      parent.set(curr, parent.get(next) ?? next);
      curr = next;
    }
    return curr;
  };
  const union = (a: string, b: string) => {
    const ra = find(a);
    const rb = find(b);
    if (ra !== rb) parent.set(rb, ra);
  };
  for (const item of items) parent.set(item.key, item.key);
  for (const item of items) {
    const assist =
      assistanceByPath.get(item.primary.relativePath)
      ?? item.photos.map((photo) => assistanceByPath.get(photo.relativePath)).find(Boolean);
    const label = assist?.similarGroup;
    if (!label?.startsWith("相似：")) continue;
    const otherPath = label.slice("相似：".length);
    const otherItem = itemByPath.get(otherPath);
    if (otherItem && otherItem.key !== item.key) {
      union(item.key, otherItem.key);
    }
  }
  const buckets = new Map<string, Photo[]>();
  for (const item of items) {
    const rootKey = find(item.key);
    const list = buckets.get(rootKey);
    if (list) list.push(item.primary);
    else buckets.set(rootKey, [item.primary]);
  }
  const fallbackGroups: BurstGroup[] = [];
  for (const members of buckets.values()) {
    if (members.length >= 2) {
      fallbackGroups.push({ id: `visual-phash:${members[0].relativePath}`, photos: members });
    }
  }
  return { groups: fallbackGroups, usedFallback: true };
}

/**
 * Collapses each non-expanded stack group (time burst or visual similarity cluster) into a single cover
 * LibraryItem (manual best > AI recommendedBest > highest AI qualityScore > first frame). The collapsed item
 * preserves only the cover's `photos` array so Keep/Reject/Rating actions affect ONLY the cover frame.
 */
export function collapsePhotoStacks(
  items: LibraryItem[],
  groups: BurstGroup[],
  bestFrames: Map<string, string>,
  assistanceByPath: Map<string, AssistanceResult>,
  expandedGroups: Set<string>,
  stackKind: "burst" | "visual" = "burst",
): LibraryItem[] {
  if (!groups.length) return items;
  const groupByPath = new Map<string, BurstGroup>();
  for (const group of groups) {
    if (expandedGroups.has(group.id)) continue;
    for (const photo of group.photos) {
      groupByPath.set(photo.relativePath, group);
    }
  }
  if (!groupByPath.size) return items;

  const itemsByGroup = new Map<string, LibraryItem[]>();
  for (const item of items) {
    const group = groupByPath.get(item.primary.relativePath);
    if (!group) continue;
    const list = itemsByGroup.get(group.id);
    if (list) list.push(item);
    else itemsByGroup.set(group.id, [item]);
  }

  const coverByGroup = new Map<string, LibraryItem>();
  itemsByGroup.forEach((members, groupId) => {
    const manualBest = bestFrames.get(groupId);
    let cover = manualBest ? members.find((item) => item.primary.relativePath === manualBest) : undefined;
    if (!cover) {
      cover = members.find((item) => assistanceByPath.get(item.primary.relativePath)?.recommendedBest);
    }
    if (!cover) {
      let bestScore = -1;
      for (const member of members) {
        const score = assistanceByPath.get(member.primary.relativePath)?.qualityScore ?? -1;
        if (score > bestScore) {
          bestScore = score;
          cover = member;
        }
      }
    }
    coverByGroup.set(groupId, cover ?? members[0]);
  });

  const emittedGroups = new Set<string>();
  const collapsed: LibraryItem[] = [];
  for (const item of items) {
    const group = groupByPath.get(item.primary.relativePath);
    if (!group) {
      collapsed.push(item);
      continue;
    }
    if (emittedGroups.has(group.id)) continue;
    emittedGroups.add(group.id);
    const cover = coverByGroup.get(group.id) ?? item;
    const members = itemsByGroup.get(group.id) ?? [cover];
    collapsed.push({
      ...cover,
      stackGroupId: group.id,
      stackKind,
      stackCount: members.length,
      stackMembers: members.map((member) => member.primary),
    });
  }
  return collapsed;
}

export function collapseBurstItems(
  items: LibraryItem[],
  burstGroups: BurstGroup[],
  burstBestFrames: Map<string, string>,
  assistanceByPath: Map<string, AssistanceResult>,
  expandedBursts: Set<string>,
): LibraryItem[] {
  return collapsePhotoStacks(items, burstGroups, burstBestFrames, assistanceByPath, expandedBursts, "burst");
}

export function selectionForItem(
  items: LibraryItem[],
  index: number,
  selection: string[],
  anchor: number | null,
  modifiers: SelectionModifiers,
) {
  const item = items[index];
  if (!item) return { selection, anchor };
  const paths = item.photos.map((photo) => photo.relativePath);
  if (modifiers.shiftKey && anchor !== null) {
    const start = Math.min(anchor, index);
    const end = Math.max(anchor, index);
    const range = items.slice(start, end + 1).flatMap((entry) => entry.photos.map((photo) => photo.relativePath));
    return {
      selection: modifiers.metaKey || modifiers.ctrlKey ? Array.from(new Set([...selection, ...range])) : range,
      anchor,
    };
  }
  if (modifiers.metaKey || modifiers.ctrlKey) {
    const selected = new Set(selection);
    const allSelected = paths.every((path) => selected.has(path));
    paths.forEach((path) => (allSelected ? selected.delete(path) : selected.add(path)));
    return { selection: [...selected], anchor: index };
  }
  return { selection: paths, anchor: index };
}

/** Rows contain contiguous, increasing item indices. */
export function galleryRowForIndex(rows: GalleryRow[], index: number) {
  let low = 0;
  let high = rows.length - 1;
  while (low <= high) {
    const middle = Math.floor((low + high) / 2);
    const items = rows[middle].items;
    if (index < items[0].index) high = middle - 1;
    else if (index > items[items.length - 1].index) low = middle + 1;
    else return middle;
  }
  return -1;
}

export function verticalGridTarget(
  active: number,
  rowsDelta: number,
  totalItems: number,
  gridMode: GridMode,
  columnCount: number,
  galleryRows: GalleryRow[],
): number {
  if (totalItems <= 0) return 0;
  if (gridMode === "square") {
    return Math.max(0, Math.min(totalItems - 1, active + rowsDelta * Math.max(1, columnCount)));
  }
  const currentRowIndex = galleryRowForIndex(galleryRows, active);
  if (currentRowIndex < 0) return Math.max(0, Math.min(totalItems - 1, active));
  const targetRowIndex = Math.max(0, Math.min(galleryRows.length - 1, currentRowIndex + rowsDelta));
  const currentRow = galleryRows[currentRowIndex];
  const targetRow = galleryRows[targetRowIndex];
  const positionInRow = currentRow.items.findIndex((entry) => entry.index === active);
  const clampedPosition = Math.max(0, Math.min(targetRow.items.length - 1, positionInRow));
  return targetRow.items[clampedPosition]?.index ?? active;
}
