import { LOUPE_MAX_ACTUAL_SCALE, LOUPE_MAX_SCALE, LOUPE_MIN_SCALE } from "./constants";
import { isMacPlatform } from "./format";

export function measureLoupe(stage: HTMLElement, image: HTMLImageElement) {
  const { clientWidth: width, clientHeight: height } = stage;
  const { naturalWidth, naturalHeight } = image;
  if (!width || !height || !naturalWidth || !naturalHeight) return null;

  // macOS uses points for layout. At 1:1 each source pixel occupies one backing pixel.
  const density = isMacPlatform() ? window.devicePixelRatio || 1 : 1;
  const nativeWidth = naturalWidth / density;
  const nativeHeight = naturalHeight / density;
  const fit = Math.min(width / nativeWidth, height / nativeHeight, 1);
  const maxScale = Math.max(LOUPE_MIN_SCALE, Math.min(LOUPE_MAX_SCALE, LOUPE_MAX_ACTUAL_SCALE / fit));
  const nativeScale = Math.min(maxScale, 1 / fit);
  return { width, height, density, fit, nativeScale, maxScale, nativeWidth, nativeHeight };
}

export function loupeFrame(
  size: NonNullable<ReturnType<typeof measureLoupe>>,
  scale: number,
  pan: { x: number; y: number },
) {
  const { density, fit, nativeWidth, nativeHeight } = size;
  const snap = (value: number) => Math.round(value * density) / density;
  const width = nativeWidth * fit * scale;
  const height = nativeHeight * fit * scale;
  // Give WebKit the real drawing size instead of magnifying a composited fit-size layer.
  return {
    width,
    height,
    left: snap((size.width - width) / 2 + pan.x),
    top: snap((size.height - height) / 2 + pan.y),
    right: "auto",
    bottom: "auto",
    maxWidth: "none",
    maxHeight: "none",
    margin: 0,
  };
}
