import type { AssistanceResult, ColorLabel, Photo } from "../types/photo";
import { colorLabels } from "./constants";
import { bytes } from "./format";

export type AnalyticsBucket = {
  label: string;
  total: number;
  keep: number;
  reject: number;
  keepRate: number;
};

export type AiAnalyticsSummary = {
  analyzedCount: number;
  sharpCount: number;
  blurCount: number;
  blinkCount: number;
  recommendedBestCount: number;
  avgKeptQuality: number | null;
  avgRejectedQuality: number | null;
};

export type LibraryAnalyticsReport = {
  scopeLabel: string;
  generatedAt: string;
  total: number;
  totalBytes: number;
  keep: number;
  reject: number;
  unreviewed: number;
  reviewed: number;
  keepRate: number;
  ratings: { rating: number; count: number }[];
  colorLabels: { label: ColorLabel; name: string; count: number }[];
  colorSpaces: AnalyticsBucket[];
  cameras: AnalyticsBucket[];
  lenses: AnalyticsBucket[];
  focalBuckets: AnalyticsBucket[];
  apertureBuckets: AnalyticsBucket[];
  isoBuckets: AnalyticsBucket[];
  dates: AnalyticsBucket[];
  ai: AiAnalyticsSummary;
};

function parseFirstNumber(value: string | undefined): number | null {
  if (!value) return null;
  const match = value.match(/(\d+(?:\.\d+)?)/);
  if (!match) return null;
  const parsed = Number(match[1]);
  return Number.isFinite(parsed) ? parsed : null;
}

function focalBucketLabel(raw: string | undefined): string {
  const mm = parseFirstNumber(raw);
  if (mm === null) return "未記錄焦段";
  if (mm <= 24) return "≤ 24 mm（超廣角）";
  if (mm <= 35) return "25–35 mm（廣角）";
  if (mm <= 55) return "36–55 mm（標準）";
  if (mm <= 85) return "56–85 mm（人像中焦）";
  if (mm <= 135) return "86–135 mm（中望遠）";
  return "> 135 mm（望遠）";
}

function apertureBucketLabel(raw: string | undefined): string {
  const f = parseFirstNumber(raw);
  if (f === null) return "未記錄光圈";
  if (f <= 1.8) return "≤ f/1.8";
  if (f <= 2.8) return "f/2 – f/2.8";
  if (f <= 5.6) return "f/3.2 – f/5.6";
  if (f <= 11) return "f/6.3 – f/11";
  return "> f/11";
}

function isoBucketLabel(raw: string | undefined): string {
  const iso = parseFirstNumber(raw);
  if (iso === null) return "未記錄 ISO";
  if (iso <= 200) return "ISO ≤ 200";
  if (iso <= 800) return "ISO 201–800";
  if (iso <= 3200) return "ISO 801–3200";
  if (iso <= 6400) return "ISO 3201–6400";
  return "ISO > 6400";
}

function dateLabel(raw: string | undefined): string {
  if (!raw) return "未記錄日期";
  const match = raw.match(/(\d{4})[-:/](\d{2})[-:/](\d{2})/);
  return match ? `${match[1]}-${match[2]}-${match[3]}` : "未記錄日期";
}

function aggregateBuckets(
  photos: Photo[],
  keyOf: (photo: Photo) => string,
  order?: readonly string[],
): AnalyticsBucket[] {
  const map = new Map<string, { total: number; keep: number; reject: number }>();
  for (const photo of photos) {
    const key = keyOf(photo);
    const entry = map.get(key) ?? { total: 0, keep: 0, reject: 0 };
    entry.total += 1;
    if (photo.decision === "keep") entry.keep += 1;
    else if (photo.decision === "reject") entry.reject += 1;
    map.set(key, entry);
  }
  const items: AnalyticsBucket[] = Array.from(map.entries()).map(([label, counts]) => ({
    label,
    total: counts.total,
    keep: counts.keep,
    reject: counts.reject,
    keepRate: counts.total > 0 ? Math.round((counts.keep / counts.total) * 1000) / 10 : 0,
  }));
  if (order) {
    const indexOf = new Map(order.map((label, idx) => [label, idx]));
    items.sort((a, b) => (indexOf.get(a.label) ?? 999) - (indexOf.get(b.label) ?? 999));
  } else {
    items.sort((a, b) => b.total - a.total || b.keep - a.keep || a.label.localeCompare(b.label));
  }
  return items;
}

const FOCAL_ORDER = [
  "≤ 24 mm（超廣角）",
  "25–35 mm（廣角）",
  "36–55 mm（標準）",
  "56–85 mm（人像中焦）",
  "86–135 mm（中望遠）",
  "> 135 mm（望遠）",
  "未記錄焦段",
] as const;

const APERTURE_ORDER = [
  "≤ f/1.8",
  "f/2 – f/2.8",
  "f/3.2 – f/5.6",
  "f/6.3 – f/11",
  "> f/11",
  "未記錄光圈",
] as const;

const ISO_ORDER = [
  "ISO ≤ 200",
  "ISO 201–800",
  "ISO 801–3200",
  "ISO 3201–6400",
  "ISO > 6400",
  "未記錄 ISO",
] as const;

export function computeLibraryAnalytics(
  photos: Photo[],
  scopeLabel: string,
  assistanceByPath: ReadonlyMap<string, AssistanceResult> = new Map(),
): LibraryAnalyticsReport {
  let totalBytes = 0;
  let keep = 0;
  let reject = 0;
  let unreviewed = 0;
  const ratingCounts = [0, 0, 0, 0, 0, 0];
  const colorCounts: Record<ColorLabel, number> = {
    none: 0,
    red: 0,
    yellow: 0,
    blue: 0,
    purple: 0,
  };

  let analyzedCount = 0;
  let sharpCount = 0;
  let blurCount = 0;
  let blinkCount = 0;
  let recommendedBestCount = 0;
  let keptQualitySum = 0;
  let keptQualityN = 0;
  let rejectedQualitySum = 0;
  let rejectedQualityN = 0;

  for (const photo of photos) {
    totalBytes += photo.size;
    if (photo.decision === "keep") keep += 1;
    else if (photo.decision === "reject") reject += 1;
    else unreviewed += 1;

    const r = Math.max(0, Math.min(5, Math.round(photo.rating || 0)));
    ratingCounts[r] += 1;
    const color = photo.colorLabel ?? "none";
    colorCounts[color] = (colorCounts[color] ?? 0) + 1;

    const ai = assistanceByPath.get(photo.relativePath);
    if (ai) {
      analyzedCount += 1;
      if (ai.blurHint) blurCount += 1;
      else sharpCount += 1;
      if (ai.blinkHint) blinkCount += 1;
      if (ai.recommendedBest) recommendedBestCount += 1;
      if (photo.decision === "keep") {
        keptQualitySum += ai.qualityScore;
        keptQualityN += 1;
      } else if (photo.decision === "reject") {
        rejectedQualitySum += ai.qualityScore;
        rejectedQualityN += 1;
      }
    }
  }

  const total = photos.length;
  const reviewed = keep + reject;
  const keepRate = reviewed > 0 ? Math.round((keep / reviewed) * 1000) / 10 : 0;

  return {
    scopeLabel,
    generatedAt: new Date().toISOString(),
    total,
    totalBytes,
    keep,
    reject,
    unreviewed,
    reviewed,
    keepRate,
    ratings: [5, 4, 3, 2, 1, 0].map((rating) => ({ rating, count: ratingCounts[rating] })),
    colorLabels: (["red", "yellow", "blue", "purple"] as const).map((label) => ({
      label,
      name: colorLabels[label],
      count: colorCounts[label],
    })),
    colorSpaces: aggregateBuckets(photos, (p) => p.colorSpace?.trim() || "未標示 / sRGB"),
    cameras: aggregateBuckets(photos, (p) => p.camera?.trim() || "未記錄相機"),
    lenses: aggregateBuckets(photos, (p) => p.lens?.trim() || "未記錄鏡頭"),
    focalBuckets: aggregateBuckets(photos, (p) => focalBucketLabel(p.focalLength), FOCAL_ORDER),
    apertureBuckets: aggregateBuckets(photos, (p) => apertureBucketLabel(p.aperture), APERTURE_ORDER),
    isoBuckets: aggregateBuckets(photos, (p) => isoBucketLabel(p.iso), ISO_ORDER),
    dates: aggregateBuckets(photos, (p) => dateLabel(p.capturedAt)),
    ai: {
      analyzedCount,
      sharpCount,
      blurCount,
      blinkCount,
      recommendedBestCount,
      avgKeptQuality: keptQualityN > 0 ? Math.round((keptQualitySum / keptQualityN) * 10) / 10 : null,
      avgRejectedQuality:
        rejectedQualityN > 0 ? Math.round((rejectedQualitySum / rejectedQualityN) * 10) / 10 : null,
    },
  };
}

function renderBucketTable(title: string, buckets: AnalyticsBucket[], maxRows = 12): string {
  if (buckets.length === 0) return "";
  const rows = buckets
    .slice(0, maxRows)
    .map((b) => `| ${b.label} | ${b.total} | ${b.keep} | ${b.reject} | ${b.keepRate.toFixed(1)}% |`)
    .join("\n");
  return `### ${title}\n\n| 項目 | 張數 | 保留 | 淘汰 | 保留率 |\n|---|---:|---:|---:|---:|\n${rows}\n`;
}

export function formatAnalyticsMarkdown(report: LibraryAnalyticsReport, libraryName: string): string {
  const lines: string[] = [
    `# Cadris 審片統計與交片報告 — ${libraryName}`,
    "",
    `- 統計範圍：${report.scopeLabel}`,
    `- 產生時間：${report.generatedAt}`,
    `- 照片總數：${report.total} 張（${bytes(report.totalBytes)}）`,
    `- 審查進度：已審 ${report.reviewed} / ${report.total}（保留 ${report.keep} · 淘汰 ${report.reject} · 未審 ${report.unreviewed}）`,
    `- 已審保留率：**${report.keepRate.toFixed(1)}%**`,
    "",
    "### 星等分佈",
    "",
    ...report.ratings.map((item) =>
      `- ${item.rating > 0 ? `${"★".repeat(item.rating)}（${item.rating} 星）` : "未評星"}：${item.count} 張`,
    ),
    "",
  ];

  const activeColors = report.colorLabels.filter((item) => item.count > 0);
  if (activeColors.length > 0) {
    lines.push("### 色彩標籤", "");
    for (const item of activeColors) {
      lines.push(`- ${item.name}：${item.count} 張`);
    }
    lines.push("");
  }

  if (report.ai.analyzedCount > 0) {
    lines.push(
      "### 本機 AI 品質摘要",
      "",
      `- 已分析：${report.ai.analyzedCount} 張（清晰 ${report.ai.sharpCount} · 疑似模糊 ${report.ai.blurCount} · 疑似閉眼 ${report.ai.blinkCount} · AI 推薦最佳 ${report.ai.recommendedBestCount}）`,
    );
    if (report.ai.avgKeptQuality !== null) {
      lines.push(`- 保留照片平均品質分：${report.ai.avgKeptQuality}`);
    }
    if (report.ai.avgRejectedQuality !== null) {
      lines.push(`- 淘汰照片平均品質分：${report.ai.avgRejectedQuality}`);
    }
    lines.push("");
  }

  for (const [title, buckets] of [
    ["相機機身", report.cameras],
    ["鏡頭分佈", report.lenses],
    ["焦段分佈", report.focalBuckets],
    ["光圈分佈", report.apertureBuckets],
    ["ISO 分佈", report.isoBuckets],
    ["色彩空間（ICC / EXIF）", report.colorSpaces],
    ["拍攝日期", report.dates],
  ] as const) {
    const block = renderBucketTable(title, buckets);
    if (block) lines.push(block);
  }

  return lines.join("\n").trim() + "\n";
}
