import type { AdvancedFilter, Decision, ShortcutAction, ShortcutMap, Theme } from "../types/photo";

export const labels: Record<Decision, string> = {
  unreviewed: "未審",
  keep: "保留",
  reject: "淘汰",
};

export const defaultShortcuts: ShortcutMap = {
  keep: "Z",
  reject: "X",
  unreviewed: "U",
  "rating-0": "0",
  "rating-1": "1",
  "rating-2": "2",
  "rating-3": "3",
  "rating-4": "4",
  "rating-5": "5",
  previous: "ArrowLeft",
  next: "ArrowRight",
  "toggle-view": "Space",
  "toggle-filmstrip": "F",
  "toggle-clipping": "J",
  "toggle-focus-peaking": "P",
  "cycle-face-focus": "E",
  grid: "G",
  "compare-toggle": "C",
  "zoom-out": "-",
  "zoom-in": "=",
};

export const shortcutGroups: { title: string; actions: { action: ShortcutAction; label: string }[] }[] = [
  {
    title: "旗標",
    actions: [
      { action: "keep", label: "保留" },
      { action: "reject", label: "淘汰" },
      { action: "unreviewed", label: "清除旗標" },
    ],
  },
  {
    title: "星等",
    actions: [0, 1, 2, 3, 4, 5].map((rating) => ({
      action: (`rating-${rating}`) as ShortcutAction,
      label: rating ? `${rating} 星` : "清除評等",
    })),
  },
  {
    title: "檢視與導覽",
    actions: [
      { action: "previous", label: "上一張" },
      { action: "next", label: "下一張" },
      { action: "toggle-view", label: "開啟單張／縮放細節" },
      { action: "toggle-filmstrip", label: "切換單張底片帶" },
      { action: "toggle-clipping", label: "切換過曝／死黑警示" },
      { action: "toggle-focus-peaking", label: "切換對焦峰值" },
      { action: "cycle-face-focus", label: "人臉 1:1 巡檢" },
      { action: "grid", label: "圖庫檢視" },
      { action: "compare-toggle", label: "加入／移出比較" },
      { action: "zoom-out", label: "縮小圖庫" },
      { action: "zoom-in", label: "放大圖庫" },
    ],
  },
];

export const GRID_GAP = 14;
export const GRID_PADDING = 20;
export const LOUPE_MIN_SCALE = 1;
export const LOUPE_MAX_SCALE = 64;

export const RAW_EXTENSIONS = new Set(["ARW", "CR3", "CR2", "DNG", "NEF", "RAF", "ORF", "RW2"]);
export const RENDERED_EXTENSIONS = new Set(["JPG", "JPEG", "HEIC", "HEIF", "PNG", "TIFF", "TIF", "WEBP"]);

export const themeLabels: Record<Theme, string> = {
  midnight: "午夜藍",
  graphite: "石墨",
  warm: "暖灰",
  ocean: "深海",
  plum: "梅影",
  amber: "琥珀",
  slate: "銀墨",
};

export const emptyAdvancedFilter: AdvancedFilter = {
  camera: "",
  lens: "",
  focal: "",
  iso: "",
  aperture: "",
  dateFrom: "",
  dateTo: "",
  minRating: "",
  minSize: "",
  maxSize: "",
  burstOnly: false,
  pairedOnly: false,
  preview: "all",
  assistance: "all",
};
