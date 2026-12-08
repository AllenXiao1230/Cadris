const numericNameCollator = new Intl.Collator(undefined, { numeric: true });
const plainNameCollator = new Intl.Collator();

export const comparePhotoNamesNumeric = (left: string, right: string) => numericNameCollator.compare(left, right);
export const comparePhotoNames = (left: string, right: string) => plainNameCollator.compare(left, right);

export const bytes = (value: number) =>
  value > 1_000_000 ? `${(value / 1_000_000).toFixed(1)} MB` : `${Math.max(1, Math.round(value / 1000))} KB`;

export const ratingLabel = (value: number) => (value ? `${value} / 5 星` : "未評等");

export const captureTime = (value?: string) =>
  value ? Date.parse(value.replace(/^(\d{4}):(\d{2}):(\d{2})/, "$1-$2-$3")) || 0 : 0;

export const normalizeShortcut = (key: string) => (key === " " ? "Space" : key.length === 1 ? key.toUpperCase() : key);

export const shortcutLabel = (key: string) => ({ ArrowLeft: "←", ArrowRight: "→", Space: "Space", Escape: "Esc" }[key] ?? key);

export const optionId = (relativePath: string) => `photo-option-${relativePath.replace(/[^a-zA-Z0-9_-]/g, "-")}`;
