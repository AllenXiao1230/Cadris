import type { HardwareAction, HardwareBindings, HardwarePresetId } from "../types/photo";

export const HARDWARE_ACTION_LABELS: { action: HardwareAction; label: string }[] = [
  { action: "keep", label: "保留（Keep）" },
  { action: "reject", label: "淘汰（Reject）" },
  { action: "unreviewed", label: "清除旗標" },
  { action: "previous", label: "上一張" },
  { action: "next", label: "下一張" },
  { action: "toggle-view", label: "切換單張／1:1 細節" },
  { action: "cycle-face-focus", label: "人臉 1:1 巡檢（VIP 優先）" },
  { action: "toggle-af-overlay", label: "切換相機 AF 對焦點" },
  { action: "compare-toggle", label: "加入／移出比較" },
  { action: "undo", label: "復原上一步" },
  { action: "rating-5", label: "評為 5 星" },
  { action: "rating-4", label: "評為 4 星" },
  { action: "rating-3", label: "評為 3 星" },
  { action: "rating-0", label: "清除星等" },
  { action: "color-red", label: "紅色標籤" },
  { action: "color-yellow", label: "黃色標籤" },
  { action: "color-blue", label: "藍色標籤" },
  { action: "color-purple", label: "紫色標籤" },
];

export const HARDWARE_PRESET_LABELS: Record<HardwarePresetId, string> = {
  "micro-handheld": "單手微手把（8BitDo Micro / Joy-Con）",
  "standard-gamepad": "標準雙手手把（Xbox / DualSense）",
  custom: "自訂按鍵與 MIDI 映射",
};

/**
 * Standard W3C Gamepad button indices:
 * 0: A/Cross, 1: B/Circle, 2: X/Square, 3: Y/Triangle,
 * 4: LB/L1, 5: RB/R1, 6: LT/L2, 7: RT/R2,
 * 8: Back/Select, 9: Start, 12: Up, 13: Down, 14: Left, 15: Right
 */
export const HARDWARE_PRESETS: Record<Exclude<HardwarePresetId, "custom">, HardwareBindings> = {
  "micro-handheld": {
    keep: "gp:btn:0",
    reject: "gp:btn:1",
    unreviewed: "gp:btn:2",
    "toggle-view": "gp:btn:3",
    previous: "gp:btn:14",
    next: "gp:btn:15",
    "rating-5": "gp:btn:12",
    "cycle-face-focus": "gp:btn:13",
    "compare-toggle": "gp:btn:4",
    "toggle-af-overlay": "gp:btn:5",
    undo: "gp:btn:8",
  },
  "standard-gamepad": {
    keep: "gp:btn:0",
    reject: "gp:btn:1",
    unreviewed: "gp:btn:2",
    "toggle-view": "gp:btn:3",
    previous: "gp:btn:4",
    next: "gp:btn:5",
    "cycle-face-focus": "gp:btn:6",
    "toggle-af-overlay": "gp:btn:7",
    undo: "gp:btn:8",
    "compare-toggle": "gp:btn:9",
    "rating-5": "gp:btn:12",
    "rating-3": "gp:btn:13",
    "color-blue": "gp:btn:14",
    "color-red": "gp:btn:15",
  },
};

const GAMEPAD_BUTTON_NAMES: Record<number, string> = {
  0: "A / ✕（主鍵）",
  1: "B / ○（副鍵）",
  2: "X / □",
  3: "Y / △",
  4: "L1 / LB",
  5: "R1 / RB",
  6: "L2 / LT",
  7: "R2 / RT",
  8: "Select / Share",
  9: "Start / Options",
  10: "L3",
  11: "R3",
  12: "方向鍵 ↑",
  13: "方向鍵 ↓",
  14: "方向鍵 ←",
  15: "方向鍵 →",
};

export function formatHardwareInputKey(key: string | undefined): string {
  if (!key) return "未綁定";
  if (key.startsWith("gp:btn:")) {
    const idx = Number(key.slice("gp:btn:".length));
    return `手把 ${GAMEPAD_BUTTON_NAMES[idx] ?? `按鍵 #${idx}`}`;
  }
  if (key.startsWith("midi:")) {
    const parts = key.split(":");
    // midi:ch1:note:36 or midi:ch1:cc:10:inc
    const ch = parts[1]?.replace("ch", "Ch ") ?? "";
    if (parts[2] === "note") return `MIDI ${ch} Note ${parts[3]}`;
    if (parts[2] === "cc") {
      const dir = parts[4] === "inc" ? " 順轉" : parts[4] === "dec" ? " 逆轉" : "";
      return `MIDI ${ch} CC ${parts[3]}${dir}`;
    }
    if (parts[2] === "pc") return `MIDI ${ch} Program ${parts[3]}`;
  }
  return key;
}

export function resolveHardwareAction(
  inputKey: string,
  bindings: HardwareBindings,
): HardwareAction | null {
  for (const [action, boundKey] of Object.entries(bindings)) {
    if (boundKey === inputKey) {
      return action as HardwareAction;
    }
  }
  return null;
}
