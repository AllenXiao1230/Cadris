const MAX_CODE_REPLACEMENT_BYTES = 2 * 1024 * 1024;
const MAX_CODE_REPLACEMENT_ENTRIES = 20_000;

export const DEFAULT_AUTO_TAG_VOCABULARY: string[] = [
  "人像",
  "合照",
  "婚禮",
  "風景",
  "海邊",
  "山脈",
  "城市街拍",
  "建築",
  "室內",
  "夜景",
  "日落夕陽",
  "逆光",
  "黑白",
  "美食",
  "咖啡",
  "寵物貓狗",
  "花卉植物",
  "兒童",
  "運動動作",
  "舞台表演",
  "旅行",
  "雨天",
  "雪景",
  "特寫微距",
  "汽車交通",
  "森林",
  "微笑",
  "剪影",
];

/**
 * Parses a Photo Mechanic-compatible tab-separated Code Replacement file (`code\texpansion`).
 * Ignores blank lines and `#`/`//` comment lines, and enforces strict size & count bounds.
 */
export function parseCodeReplacementTable(raw: string): Record<string, string> {
  const table: Record<string, string> = Object.create(null);
  if (!raw || raw.length > MAX_CODE_REPLACEMENT_BYTES) return table;
  let count = 0;
  for (const rawLine of raw.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#") || line.startsWith("//")) continue;
    const tabIndex = rawLine.indexOf("\t");
    if (tabIndex <= 0) continue;
    const code = rawLine.slice(0, tabIndex).trim();
    const expansion = rawLine.slice(tabIndex + 1).trim();
    if (!code || !expansion) continue;
    table[code] = expansion;
    count += 1;
    if (count >= MAX_CODE_REPLACEMENT_ENTRIES) break;
  }
  return table;
}

/**
 * Expands `\code\` (or custom single-character delimiter) tokens in linear time without RegExp backtracking.
 */
export function expandCodeReplacements(
  input: string,
  table: Record<string, string>,
  delimiter = "\\",
): { text: string; replaced: boolean } {
  const delim = delimiter.length === 1 ? delimiter : "\\";
  if (!input || !input.includes(delim) || Object.keys(table).length === 0) {
    return { text: input, replaced: false };
  }
  let out = "";
  let replaced = false;
  let cursor = 0;
  while (cursor < input.length) {
    const open = input.indexOf(delim, cursor);
    if (open === -1) {
      out += input.slice(cursor);
      break;
    }
    const close = input.indexOf(delim, open + 1);
    if (close === -1) {
      out += input.slice(cursor);
      break;
    }
    const code = input.slice(open + 1, close);
    if (code.length > 0 && Object.prototype.hasOwnProperty.call(table, code)) {
      out += input.slice(cursor, open) + table[code];
      replaced = true;
      cursor = close + 1;
    } else {
      out += input.slice(cursor, open + 1);
      cursor = open + 1;
    }
  }
  return { text: out, replaced };
}

export function serializeCodeReplacementTable(table: Record<string, string>): string {
  return Object.entries(table)
    .map(([code, expansion]) => `${code}\t${expansion}`)
    .join("\n");
}
