import type {
  AssistanceResult,
  BurstGroup,
  GalleryRow,
  GridMode,
  LibraryItem,
  Photo,
  PreviewProfile,
  SelectionModifiers,
  ThumbnailVariant,
} from "../types/photo";
import { RAW_EXTENSIONS, RENDERED_EXTENSIONS } from "./constants";
import { captureTime } from "./format";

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

export function buildLibraryItems(photos: Photo[]): LibraryItem[] {
  const candidates = new Map<string, Photo[]>();
  for (const photo of photos) {
    const key = photoPairKey(photo);
    const list = candidates.get(key);
    if (list) list.push(photo);
    else candidates.set(key, [photo]);
  }
  const pairs = new Map<string, Photo[]>();
  candidates.forEach((members, key) => {
    if (members.some((photo) => RAW_EXTENSIONS.has(photo.extension)) && members.some((photo) => RENDERED_EXTENSIONS.has(photo.extension))) {
      pairs.set(key, members);
    }
  });
  const seen = new Set<string>();
  const items: LibraryItem[] = [];
  for (const photo of photos) {
    if (seen.has(photo.relativePath)) continue;
    const key = photoPairKey(photo);
    const pair = pairs.get(key);
    if (!pair) {
      seen.add(photo.relativePath);
      items.push({ key: photo.relativePath, kind: "photo", primary: photo, photos: [photo] });
      continue;
    }
    pair.forEach((member) => seen.add(member.relativePath));
    const primary = pair.find((member) => RENDERED_EXTENSIONS.has(member.extension)) ?? pair[0];
    items.push({ key: `pair:${key}`, kind: "pair", primary, photos: pair });
  }
  return items;
}

export function buildBurstGroups(items: LibraryItem[], gapMs = 1500): BurstGroup[] {
  const byFolder = new Map<string, { photo: Photo; timestamp: number }[]>();
  for (const item of items) {
    const timestamp = captureTime(item.primary.capturedAt);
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
 * Collapses each non-expanded burst group into a single cover LibraryItem (manual best > AI recommendedBest >
 * highest AI qualityScore > first frame). The collapsed item preserves only the cover's `photos` array so
 * Keep/Reject/Rating actions on a collapsed stack affect ONLY the cover frame (Decision #2).
 */
export function collapseBurstItems(
  items: LibraryItem[],
  burstGroups: BurstGroup[],
  burstBestFrames: Map<string, string>,
  assistanceByPath: Map<string, AssistanceResult>,
  expandedBursts: Set<string>,
): LibraryItem[] {
  if (!burstGroups.length) return items;
  const groupByPath = new Map<string, BurstGroup>();
  for (const group of burstGroups) {
    if (expandedBursts.has(group.id)) continue;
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
    const manualBest = burstBestFrames.get(groupId);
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
      stackCount: members.length,
      stackMembers: members.map((member) => member.primary),
    });
  }
  return collapsed;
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
  const selected = new Set(selection);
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
