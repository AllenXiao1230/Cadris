import type { AdvancedFilter, GridMode, Photo, SortOption, StackMode } from "../types/photo";
import { emptyAdvancedFilter } from "./constants";
import { comparePhotoNames } from "./format";
import { indexPhotos, scanOrder } from "./library";

export type PortableView = {
  version: 1;
  search: string;
  advancedFilter: AdvancedFilter;
  sortBy: SortOption;
  stackMode: StackMode;
  expanded: string[];
  gridMode: GridMode;
  gridSize: number;
  view: "grid" | "loupe";
  burstGapMs: number;
  threshold: number;
  semantic: boolean;
  personId: number | null;
  similarPath?: string;
};

const sorts: SortOption[] = ["name-asc", "name-desc", "captured-oldest", "captured-newest", "quality-desc", "rating-desc"];

// Workspace JSON travels on removable media. Only restore known, typed settings.
export function readPortableView(value: unknown): PortableView | null {
  if (!value || typeof value !== "object") return null;
  const v = value as Partial<PortableView>;
  if (v.version !== 1 || typeof v.search !== "string" || !v.advancedFilter ||
    !sorts.includes(v.sortBy!) || !["none", "burst", "visual"].includes(v.stackMode!) ||
    !["grid", "loupe"].includes(v.view!) || !["square", "photo"].includes(v.gridMode!) ||
    typeof v.gridSize !== "number" || v.gridSize < 120 || v.gridSize > 340 ||
    typeof v.burstGapMs !== "number" || v.burstGapMs < 500 || v.burstGapMs > 5000 ||
    typeof v.threshold !== "number" || v.threshold < .75 || v.threshold > .95 ||
    !Array.isArray(v.expanded) || v.expanded.some(key => typeof key !== "string") ||
    typeof v.semantic !== "boolean" || (v.personId !== null && !Number.isSafeInteger(v.personId)) ||
    (v.similarPath != null && typeof v.similarPath !== "string")) return null;
  const filter = { ...emptyAdvancedFilter };
  for (const [key, fallback] of Object.entries(emptyAdvancedFilter)) {
    const field = v.advancedFilter[key as keyof AdvancedFilter];
    if (field === undefined) continue;
    if (typeof field !== typeof fallback || (fallback === null && field !== null)) return null;
    Object.assign(filter, { [key]: field });
  }
  if (!["all", "none", "red", "yellow", "blue", "purple"].includes(filter.colorLabel) ||
      !["all", "ready", "failed"].includes(filter.preview) ||
      !["all", "best", "blur", "blink", "exposure", "similar"].includes(filter.assistance)) return null;
  return { ...v, advancedFilter: filter } as PortableView;
}

export function stableTie(a: Photo, b: Photo) {
  const left = a.photoId || a.relativePath;
  const right = b.photoId || b.relativePath;
  return left < right ? -1 : left > right ? 1 : 0;
}

// The anchor can be reviewed and absent from the unreviewed list.
export function nextUnreviewed(photos: Photo[], eligible: Set<string>, anchor: string, sort: SortOption,
  scores: Map<string, { qualityScore?: number }>) {
  const order = scanOrder(indexPhotos(photos), sort);
  const value = (p: Photo) => sort === "rating-desc" ? p.rating : scores.get(p.relativePath)?.qualityScore ?? -1;
  const sorted = order ? order.map(entry => photos[entry.position]) :
    [...photos].sort((a, b) => value(b) - value(a) || comparePhotoNames(a.name, b.name) || stableTie(a, b));
  const index = sorted.findIndex(p => p.relativePath === anchor);
  if (index < 0) return undefined;
  return sorted.slice(index + 1).find(p => p.decision === "unreviewed" && eligible.has(p.relativePath));
}

export function deviceLabel() {
  const platform = navigator.platform;
  try {
    const custom = localStorage.getItem("cadris.device-label")?.trim();
    if (custom) return custom.slice(0, 32);
  } catch { /* A local alias is optional. */ }
  return /Mac/.test(platform) ? "Mac" : /Win/.test(platform) ? "Windows" : "Linux";
}
