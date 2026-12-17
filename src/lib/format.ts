const numericNameCollator = new Intl.Collator(undefined, { numeric: true });
const plainNameCollator = new Intl.Collator();

export const comparePhotoNamesNumeric = (left: string, right: string) => numericNameCollator.compare(left, right);
export const comparePhotoNames = (left: string, right: string) => plainNameCollator.compare(left, right);

export const bytes = (value: number) =>
  value >= 1024 * 1024 * 1024
    ? `${(value / (1024 * 1024 * 1024)).toFixed(1)} GB`
    : value >= 1024 * 1024
      ? `${(value / (1024 * 1024)).toFixed(1)} MB`
      : `${Math.max(1, Math.round(value / 1024))} KB`;

export const formatStorageBytes = (value?: number | null) => {
  if (value == null) return "無法讀取";
  if (value >= 1024 ** 3) return `${(value / 1024 ** 3).toFixed(1)} GB`;
  if (value >= 1024 ** 2) return `${Math.round(value / 1024 ** 2)} MB`;
  if (value >= 1024) return `${Math.round(value / 1024)} KB`;
  return `${value} B`;
};

const RAW_PHOTO_EXTENSIONS = new Set(["dng", "raf", "cr3", "cr2", "nef", "arw", "orf", "rw2"]);
const VIDEO_MEDIA_EXTENSIONS = new Set(["mp4", "mov"]);

export const isRawExtension = (extension?: string) =>
  Boolean(extension && RAW_PHOTO_EXTENSIONS.has(extension.toLowerCase()));

export const isVideoExtension = (extension?: string) =>
  Boolean(extension && VIDEO_MEDIA_EXTENSIONS.has(extension.toLowerCase()));

export const photoFormats = (photos: { extension: string }[]) =>
  [...new Set(photos.map((photo) => photo.extension.toUpperCase()))].join(" + ");

export const ratingLabel = (value: number) => (value ? `${value} / 5 星` : "未評等");

export const captureTime = (value?: string) =>
  value ? Date.parse(value.replace(/^(\d{4}):(\d{2}):(\d{2})/, "$1-$2-$3")) || 0 : 0;

export const captureDateKey = (value?: string) => {
  if (!value) return "";
  const match = value.match(/^(\d{4})[:-](\d{2})[:-](\d{2})/);
  return match ? `${match[1]}-${match[2]}-${match[3]}` : "";
};

export const normalizeShortcut = (key: string) => (key === " " ? "Space" : key.length === 1 ? key.toUpperCase() : key);

export const shortcutLabel = (key: string) => ({ ArrowLeft: "←", ArrowRight: "→", Space: "Space", Escape: "Esc" }[key] ?? key);

export const isMacPlatform = () =>
  typeof navigator !== "undefined" && /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent);

export const undoShortcutLabel = () => (isMacPlatform() ? "⌘Z" : "Ctrl+Z");

function fnv1aHex(input: string) {
  let hash = 0x811c9dc5;
  for (let index = 0; index < input.length; index += 1) {
    hash ^= input.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  return (hash >>> 0).toString(16).padStart(8, "0");
}

export const optionId = (relativePath: string) => {
  const slug = relativePath.replace(/[^a-zA-Z0-9_-]/g, "-").replace(/-+/g, "-").replace(/^-|-$/g, "").slice(0, 40);
  return `photo-option-${slug ? `${slug}-` : ""}${fnv1aHex(relativePath)}`;
};
