import type { DestinationRole, IngestBrowseFile, IngestConfig, IngestDateBucket, IngestDirEntry, IngestPlannedFile, IngestPlannedFolderSummary, IngestSourceInput } from "../types/ingest";

export const fileKey = (f: IngestBrowseFile) => f.sourceId + "::" + f.relativePath;
export const joinDir = (dir: string, entry: string) => dir ? dir + "/" + entry : entry;
export const localDate = (d = new Date()) =>
  [d.getFullYear(), String(d.getMonth() + 1).padStart(2, "0"), String(d.getDate()).padStart(2, "0")].join("-");

export function sourceScope(files: IngestBrowseFile[], sources: IngestSourceInput[], offsets: Record<string, number>,
  config: Pick<IngestConfig, "includeVideos" | "includeSidecars">, date: string) {
  const cards = new Map(sources.map(src => [src.id, src.offsetSeconds]));
  const dates = new Map<string, IngestDateBucket>();
  const pairs = new Map<string, IngestBrowseFile[]>();
  const visible: IngestBrowseFile[] = [];
  let otherDates = 0;
  let mediaExcluded = 0;
  for (const f of files) {
    if (!cards.has(f.sourceId)) continue;
    if ((f.mediaKind === "video" && !config.includeVideos) || (f.mediaKind === "sidecar" && !config.includeSidecars)) {
      mediaExcluded++;
      continue;
    }
    // EXIF is a civil time. Do arithmetic without applying browser DST rules twice.
    const delta = offsets[f.cameraKey] ?? cards.get(f.sourceId) ?? 0;
    const display = delta ? new Date(Date.parse(f.capturedDisplay.replace(" ", "T") + "Z") + delta * 1000)
      .toISOString().slice(0, 19).replace("T", " ") : f.capturedDisplay;
    const day = display.slice(0, 10);
    const bucket = dates.get(day) ?? { date: day, fileCount: 0, totalBytes: 0 };
    bucket.fileCount++;
    bucket.totalBytes += f.size;
    dates.set(day, bucket);
    if (date && day !== date) { otherDates++; continue; }
    const item = { ...f, capturedDisplay: display, capturedDate: day };
    visible.push(item);
    const key = pairId(f);
    const pair = pairs.get(key) ?? [];
    pair.push(item);
    pairs.set(key, pair);
  }
  return { visible, pairs, otherDates, mediaExcluded, dates: [...dates.values()].sort((a, b) => b.date.localeCompare(a.date)) };
}

export const pairId = (f: IngestBrowseFile) => JSON.stringify([f.sourceId, f.pairKey]);
export function selection(files: IngestBrowseFile[], excluded: Set<string>) {
  let count = 0, size = 0;
  for (const f of files) if (!excluded.has(fileKey(f))) { count++; size += f.size; }
  return { count, size, checked: count > 0 && count === files.length, mixed: count > 0 && count < files.length };
}

// A rule may hide members of an excluded pair. Keep the decision on the pair
// and expand to file keys only for the current preview and IPC request.
export function togglePairs(files: IngestBrowseFile[], excludedPairs: Set<string>) {
  const next = new Set(excludedPairs);
  const exclude = !files.some(file => excludedPairs.has(pairId(file)));
  for (const f of files) {
    if (exclude) next.add(pairId(f));
    else next.delete(pairId(f));
  }
  return next;
}

export function excludedFileKeys(files: IngestBrowseFile[], excludedPairs: Set<string>) {
  const keys = new Set<string>();
  if (excludedPairs.size) {
    for (const f of files) if (excludedPairs.has(pairId(f))) keys.add(fileKey(f));
  }
  return keys;
}

export function sourceLevel(files: IngestBrowseFile[], cardId: string, current: string) {
  const subset = cardId ? files.filter(f => f.sourceId === cardId) : files;
  let dir = current;
  while (dir && !subset.some(f => f.relativePath.startsWith(dir + "/"))) {
    dir = dir.slice(0, Math.max(0, dir.lastIndexOf("/")));
  }
  const folders = new Map<string, IngestBrowseFile[]>();
  const leaves: IngestBrowseFile[] = [];
  for (const f of subset) {
    if (dir && !f.relativePath.startsWith(dir + "/")) continue;
    const rest = f.relativePath.slice(dir ? dir.length + 1 : 0);
    const slash = rest.indexOf("/");
    if (slash < 0) { leaves.push(f); continue; }
    const name = rest.slice(0, slash);
    const group = folders.get(name) ?? [];
    group.push(f);
    folders.set(name, group);
  }
  return { dir, folders: [...folders].sort(([a], [b]) => a.localeCompare(b)), leaves: leaves.sort((a, b) => a.fileName.localeCompare(b.fileName)) };
}

type DestinationEntry = {
  name: string; isDir: boolean; disk?: IngestDirEntry; virtual?: IngestPlannedFile;
  pending: number; size: number;
};

export function destinationLevel(entries: IngestDirEntry[], folders: IngestPlannedFolderSummary[], files: IngestPlannedFile[],
  role: DestinationRole, dir: string, date: string, showAll: boolean) {
  const rows = new Map<string, DestinationEntry>();
  for (const disk of entries) {
    rows.set(disk.name, { name: disk.name, isDir: disk.isDir, disk, pending: 0, size: disk.size });
  }
  for (const folder of folders) {
    if (role !== folder.role || (dir && !folder.relativeDir.startsWith(dir + "/"))) continue;
    const name = folder.relativeDir.slice(dir ? dir.length + 1 : 0).split("/")[0];
    if (!name) continue;
    const row = rows.get(name) ?? { name, isDir: true, pending: 0, size: 0 };
    row.pending += folder.fileCount;
    row.size += folder.totalBytes;
    rows.set(name, row);
  }
  for (const virtual of files) {
    const name = virtual.targetRelative.split("/").pop()!;
    const row = rows.get(name);
    rows.set(name, { ...row, name, isDir: false, pending: 1, virtual, size: virtual.size });
  }
  let hidden = 0;
  const items = [...rows.values()].filter(row => {
    if (!date || !row.isDir || row.pending || row.name.includes(date) || row.name.includes(date.replace(/-/g, "")) ||
      (row.disk && localDate(new Date(row.disk.modifiedAt * 1000)) === date)) return true;
    hidden++;
    return showAll;
  });
  items.sort((a, b) => Number(b.isDir) - Number(a.isDir) || a.name.localeCompare(b.name));
  return { items, hidden };
}
