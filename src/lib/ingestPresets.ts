import type {
  IngestConfig,
  IngestFolderMode,
  IngestPreset,
  IngestRenameMode,
  IngestVerifyMode,
} from "../types/ingest";

const STORAGE_KEY = "cadris.ingest.presets.v1";
const LAST_CONFIG_KEY = "cadris.ingest.lastConfig.v1";

export const defaultIngestConfig: IngestConfig = {
  primaryDestination: "",
  secondaryDestination: "",
  includeVideos: true,
  includeSidecars: true,
  renameMode: "timestampSubsec",
  customTemplate: "{YYYY}{MM}{DD}_{HH}{mm}{ss}_{subsec}_{orig_num}",
  prefix: "Shoot",
  jobName: "",
  seqDigits: 4,
  startSeq: 1,
  continueSeqFromLedger: true,
  extCase: "keep",
  folderMode: "date",
  customFolderTemplate: "{YYYY}-{MM}-{DD}_{job}/{ext_group}",
  skipDuplicates: true,
  verifyMode: "readBack",
  hddSerialWrite: false,
  autoEject: false,
};

export const RENAME_MODE_OPTIONS: Array<{
  value: IngestRenameMode;
  label: string;
  example: string;
  hint: string;
}> = [
  {
    value: "timestampSubsec",
    label: "拍攝時間＋次秒（增量穩定預設）",
    example: "20261216_142305_42.ARW",
    hint: "多卡與分批續傳檔名最穩定，同時間連拍自動補 _01、_02",
  },
  {
    value: "timestampOrigNum",
    label: "拍攝時間＋原檔編號",
    example: "20261216_142305_0123.ARW",
    hint: "依拍攝時間排序，同時保留相機原始尾碼方便回溯",
  },
  {
    value: "timestampSeq",
    label: "拍攝時間＋全局流水號",
    example: "20261216_142305_0001.ARW",
    hint: "依跨卡拍攝時間軸依序編號，增量備份可自動接續上次最大序號",
  },
  {
    value: "prefixSeq",
    label: "自定義檔頭＋編號",
    example: "TaipeiWedding_0001.ARW",
    hint: "按拍攝時間排序後套用自訂前綴與流水號（RAW/JPG 同組同號）",
  },
  {
    value: "original",
    label: "保持原始檔名",
    example: "DSC00123.ARW",
    hint: "不更動原檔名，僅做安全分流備份與碰撞保護",
  },
  {
    value: "custom",
    label: "進階自訂樣板（Token 自由組合）",
    example: "{YYYY}{MM}{DD}_{HH}{mm}{ss}_{camera}_{seq4}",
    hint: "點擊下方變數標籤即可自由拼裝命名格式",
  },
];

export const FOLDER_MODE_OPTIONS: Array<{ value: IngestFolderMode; label: string; example: string }> = [
  { value: "date", label: "依拍攝日期分類", example: "2026-12-16/" },
  { value: "dateJob", label: "拍攝日期＋案名資料夾", example: "2026-12-16_TaipeiWedding/" },
  { value: "mediaTypeSplit", label: "依格式分流（RAW / JPG / VIDEO）", example: "2026-12-16/RAW/、JPG/、VIDEO/" },
  { value: "flat", label: "直接放入目的地根目錄", example: "（無子資料夾）" },
  { value: "preserve", label: "保留記憶卡原始子目錄結構", example: "DCIM/100MSDCF/" },
  { value: "custom", label: "自訂子資料夾樣板", example: "{YYYY}-{MM}-{DD}_{job}/{ext_group}" },
];

export const VERIFY_MODE_OPTIONS: Array<{ value: IngestVerifyMode; label: string; detail: string }> = [
  {
    value: "readBack",
    label: "BLAKE3 寫後回讀校驗（推薦）",
    detail: "寫入完畢後從目的地硬碟重新讀回比對雜湊，全批通過後才可在程式內退卡",
  },
  {
    value: "streamHash",
    label: "串流寫入雜湊＋大小確認",
    detail: "讀卡時計算來源 BLAKE3 紀錄於帳本，略過回讀以換取更高速度",
  },
  {
    value: "sizeOnly",
    label: "快速大小比對",
    detail: "目的地僅確認長度，不進行內容回讀或自動退卡",
  },
];

export const RENAME_TOKENS: Array<{ token: string; label: string }> = [
  { token: "{YYYY}", label: "西元年" },
  { token: "{MM}", label: "月" },
  { token: "{DD}", label: "日" },
  { token: "{HH}", label: "時" },
  { token: "{mm}", label: "分" },
  { token: "{ss}", label: "秒" },
  { token: "{subsec}", label: "次秒" },
  { token: "{prefix}", label: "自訂檔頭" },
  { token: "{seq4}", label: "4碼序號" },
  { token: "{orig_num}", label: "原檔編號" },
  { token: "{orig}", label: "原檔名" },
  { token: "{camera}", label: "機型" },
  { token: "{card}", label: "卡名" },
  { token: "{job}", label: "案名" },
];

export function sequenceNumber(value: number) {
  return Number.isFinite(value) ? Math.min(0xffff_ffff, Math.max(1, Math.trunc(value))) : 1;
}

// Persisted values may come from an older version or a partially written preset.
export function normalizeIngestConfig(value: unknown): IngestConfig {
  const config = { ...defaultIngestConfig };
  if (!value || typeof value !== "object") return config;
  const raw = value as Record<string, unknown>;
  for (const [key, fallback] of Object.entries(config)) {
    if (typeof raw[key] === typeof fallback) Object.assign(config, { [key]: raw[key] });
  }
  config.seqDigits = Math.min(5, Math.max(3, Math.trunc(config.seqDigits) || 4));
  config.startSeq = sequenceNumber(config.startSeq);
  if (!RENAME_MODE_OPTIONS.some(o => o.value === config.renameMode)) config.renameMode = defaultIngestConfig.renameMode;
  if (!FOLDER_MODE_OPTIONS.some(o => o.value === config.folderMode)) config.folderMode = defaultIngestConfig.folderMode;
  if (!VERIFY_MODE_OPTIONS.some(o => o.value === config.verifyMode)) config.verifyMode = defaultIngestConfig.verifyMode;
  if (!["keep", "upper", "lower"].includes(config.extCase)) config.extCase = "keep";
  config.autoEject = raw.verifyMode === "readBack" && raw.autoEject === true;
  return config;
}

export function loadIngestPresets(): IngestPreset[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (item): item is IngestPreset =>
        Boolean(item) && typeof item.id === "string" && typeof item.name === "string" && typeof item.config === "object" && item.config !== null,
    ).map(item => ({ ...item, config: normalizeIngestConfig(item.config) }));
  } catch {
    return [];
  }
}

export function saveIngestPresets(presets: IngestPreset[]): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(presets));
  } catch {
    /* Ignore storage quota errors */
  }
}

export function loadLastIngestConfig(): IngestConfig {
  try {
    const raw = localStorage.getItem(LAST_CONFIG_KEY);
    if (!raw) return { ...defaultIngestConfig };
    return normalizeIngestConfig(JSON.parse(raw));
  } catch {
    return { ...defaultIngestConfig };
  }
}

export function saveLastIngestConfig(config: IngestConfig): void {
  try {
    localStorage.setItem(LAST_CONFIG_KEY, JSON.stringify(config));
  } catch {
    /* Ignore storage quota errors */
  }
}

export function formatOffsetSeconds(seconds: number): string {
  if (!seconds) return "0 秒";
  const sign = seconds > 0 ? "+" : "-";
  const abs = Math.abs(Math.trunc(seconds));
  const h = Math.floor(abs / 3600);
  const m = Math.floor((abs % 3600) / 60);
  const s = abs % 60;
  const parts: string[] = [];
  if (h > 0) parts.push(`${h} 時`);
  if (m > 0) parts.push(`${m} 分`);
  if (s > 0 || parts.length === 0) parts.push(`${s} 秒`);
  return `${sign}${parts.join(" ")}`;
}

export function formatSpeed(bps: number): string {
  if (!bps || bps <= 0) return "0 MB/s";
  const mbps = bps / (1024 * 1024);
  if (mbps >= 100) return `${Math.round(mbps)} MB/s`;
  if (mbps >= 10) return `${mbps.toFixed(1)} MB/s`;
  return `${mbps.toFixed(2)} MB/s`;
}

export function formatEta(seconds: number | null): string {
  if (seconds === null || seconds < 0) return "計算中";
  if (seconds < 60) return `${seconds} 秒`;
  const m = Math.floor(seconds / 60);
  const s = seconds % 60;
  if (m < 60) return `${m} 分 ${s} 秒`;
  const h = Math.floor(m / 60);
  return `${h} 時 ${m % 60} 分`;
}
