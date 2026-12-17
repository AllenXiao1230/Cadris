import type { AdvancedFilter, ColorLabel, Decision, ShortcutAction, ShortcutMap, Theme } from "../types/photo";

export const labels: Record<Decision, string> = {
  unreviewed: "未審",
  keep: "保留",
  reject: "淘汰",
};

export const colorLabels: Record<ColorLabel, string> = {
  none: "無色標",
  red: "紅色",
  yellow: "黃色",
  blue: "藍色",
  purple: "紫色",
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
  "color-red": "6",
  "color-yellow": "7",
  "color-blue": "8",
  "color-purple": "9",
  previous: "ArrowLeft",
  next: "ArrowRight",
  "toggle-view": "Space",
  "toggle-filmstrip": "F",
  "toggle-clipping": "J",
  "toggle-focus-peaking": "P",
  "toggle-af-overlay": "A",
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
    title: "色彩標籤",
    actions: [
      { action: "color-red", label: "紅色標籤" },
      { action: "color-yellow", label: "黃色標籤" },
      { action: "color-blue", label: "藍色標籤" },
      { action: "color-purple", label: "紫色標籤" },
    ],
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
      { action: "toggle-af-overlay", label: "切換相機 AF 對焦點" },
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
export const LOUPE_MAX_ACTUAL_SCALE = 2;
export const LOUPE_MAX_SCALE = 64;

export const RAW_EXTENSIONS = new Set(["ARW", "CR3", "CR2", "DNG", "NEF", "RAF", "ORF", "RW2"]);
export const RENDERED_EXTENSIONS = new Set(["JPG", "JPEG", "HEIC", "HEIF", "AVIF", "JXL", "PNG", "TIFF", "TIF", "WEBP"]);
export const VIDEO_EXTENSIONS = new Set(["MP4", "MOV"]);

export const themeLabels: Record<Theme, string> = {
  midnight: "午夜藍",
  graphite: "石墨",
  warm: "暖灰",
  ocean: "深海",
  plum: "梅影",
  amber: "琥珀",
  slate: "銀墨",
  black: "純黑",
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
  gpsOnly: false,
  location: "",
  colorLabel: "all",
  preview: "all",
  assistance: "all",
  keyword: "",
  personId: null,
};
