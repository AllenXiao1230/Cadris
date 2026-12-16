import type {
  AiTier,
  GridMode,
  HardwareBindings,
  HardwarePresetId,
  IptcTemplate,
  PreviewProfile,
  RecentLibrary,
  ShortcutAction,
  ShortcutMap,
  Theme,
} from "../types/photo";
import { DEFAULT_AUTO_TAG_VOCABULARY } from "./codeReplacement";
import { defaultShortcuts, themeLabels } from "./constants";
import { HARDWARE_PRESETS } from "./hardwareController";

function readStorage(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function loadTheme(): Theme {
  const value = readStorage("cadris.theme");
  return typeof value === "string" && Object.prototype.hasOwnProperty.call(themeLabels, value) ? (value as Theme) : "midnight";
}

export function loadPreviewProfile(): PreviewProfile {
  const value = readStorage("cadris.preview-profile");
  return value === "speed" || value === "quality" ? value : "balanced";
}

export function loadAiTier(): AiTier {
  return readStorage("cadris.ai-tier") === "pro" ? "pro" : "standard";
}

export function loadAutoAnalyzeOnOpen(): boolean {
  return readStorage("cadris.auto-analyze-on-open") === "true";
}

export function loadVisualSimilarityThreshold(): number {
  const value = Number(readStorage("cadris.visual-similarity-threshold"));
  return Number.isFinite(value) && value >= 0.75 && value <= 0.95 ? Math.round(value * 100) / 100 : 0.86;
}

export function loadRawCacheOnly(): boolean {
  return readStorage("cadris.raw-cache-only") === "true";
}

export function loadAutoSyncXmp(): boolean {
  return readStorage("cadris.auto-sync-xmp") === "true";
}

export function loadExternalEditorPath(): string {
  return readStorage("cadris.external-editor") ?? "";
}

export function loadBurstGapMs(): number {
  const value = Number(readStorage("cadris.burst-gap-ms"));
  return Number.isFinite(value) && value >= 500 && value <= 5000 ? value : 1500;
}

export function loadPreloadCount(): number {
  const raw = readStorage("cadris.preload-count");
  if (raw === null) return 12;
  const value = Number(raw);
  return Number.isFinite(value) && value >= 0 && value <= 48 ? value : 12;
}

export function loadAutoAdvance(): boolean {
  return readStorage("cadris.auto-advance") === "true";
}

export function loadGridSize(): number {
  const value = Number(readStorage("cadris.grid-size"));
  return Number.isFinite(value) && value >= 120 && value <= 340 ? value : 185;
}

export function loadGridMode(): GridMode {
  return readStorage("cadris.grid-mode") === "photo" ? "photo" : "square";
}

export function loadShortcuts(): ShortcutMap {
  try {
    const saved = JSON.parse(readStorage("cadris.shortcuts") ?? "{}") as Partial<ShortcutMap>;
    const shortcuts = { ...defaultShortcuts, ...saved };
    return Object.keys(defaultShortcuts).every((action) => typeof shortcuts[action as ShortcutAction] === "string")
      && new Set(Object.values(shortcuts)).size === Object.keys(defaultShortcuts).length
      ? shortcuts
      : defaultShortcuts;
  } catch {
    return defaultShortcuts;
  }
}

export function loadRecentLibraries(): RecentLibrary[] {
  try {
    const parsed = JSON.parse(readStorage("cadris.recent-libraries") ?? "[]");
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (entry): entry is RecentLibrary =>
          Boolean(entry)
          && typeof entry.path === "string"
          && entry.path.length > 0
          && typeof entry.name === "string"
          && typeof entry.totalCount === "number"
          && typeof entry.reviewedCount === "number"
          && typeof entry.lastOpenedAt === "number",
      )
      .sort((a, b) => b.lastOpenedAt - a.lastOpenedAt)
      .slice(0, 10);
  } catch {
    return [];
  }
}

export function loadIptcTemplates(): IptcTemplate[] {
  try {
    const parsed = JSON.parse(readStorage("cadris.iptc-templates") ?? "[]");
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (entry): entry is IptcTemplate =>
          Boolean(entry) && typeof entry.id === "string" && typeof entry.name === "string" && Array.isArray(entry.keywords),
      )
      .slice(0, 40);
  } catch {
    return [];
  }
}

export function loadCodeReplacementRaw(): string {
  return readStorage("cadris.code-replacement-raw") ?? "";
}

export function loadCodeReplacementDelimiter(): string {
  const value = readStorage("cadris.code-replacement-delimiter") ?? "\\";
  return value.length === 1 ? value : "\\";
}

export function loadAutoTagVocabulary(): string[] {
  try {
    const parsed = JSON.parse(readStorage("cadris.auto-tag-vocabulary") ?? "null");
    if (Array.isArray(parsed) && parsed.every((v) => typeof v === "string")) {
      return parsed.slice(0, 128);
    }
  } catch {
    // fallback
  }
  return DEFAULT_AUTO_TAG_VOCABULARY;
}

export function loadIncludeNamedPeopleInXmp(): boolean {
  return readStorage("cadris.include-named-people-xmp") === "true";
}

export function loadHardwareEnabled(): boolean {
  const raw = readStorage("cadris.hardware-enabled");
  return raw === null ? true : raw === "true";
}

export function loadHardwarePreset(): HardwarePresetId {
  const raw = readStorage("cadris.hardware-preset");
  return raw === "standard-gamepad" || raw === "custom" ? raw : "micro-handheld";
}

export function loadHardwareBindings(): HardwareBindings {
  try {
    const parsed = JSON.parse(readStorage("cadris.hardware-bindings") ?? "null");
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
      return parsed as HardwareBindings;
    }
  } catch {
    // fallback
  }
  return { ...HARDWARE_PRESETS["micro-handheld"] };
}
