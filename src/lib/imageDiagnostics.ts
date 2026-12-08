export type HistogramData = {
  r: Uint32Array;
  g: Uint32Array;
  b: Uint32Array;
  luma: Uint32Array;
  maxCount: number;
  highlightClipPct: number;
  shadowClipPct: number;
};

export function computeHistogram(rgba: Uint8ClampedArray): HistogramData {
  const r = new Uint32Array(256);
  const g = new Uint32Array(256);
  const b = new Uint32Array(256);
  const luma = new Uint32Array(256);
  const totalPixels = Math.floor(rgba.length / 4);
  if (totalPixels === 0) {
    return { r, g, b, luma, maxCount: 1, highlightClipPct: 0, shadowClipPct: 0 };
  }

  let highlightClipped = 0;
  let shadowClipped = 0;
  for (let i = 0; i < rgba.length; i += 4) {
    const rv = rgba[i];
    const gv = rgba[i + 1];
    const bv = rgba[i + 2];
    const lv = Math.min(255, Math.round(0.299 * rv + 0.587 * gv + 0.114 * bv));
    r[rv] += 1;
    g[gv] += 1;
    b[bv] += 1;
    luma[lv] += 1;
    if (rv >= 252 || gv >= 252 || bv >= 252) highlightClipped += 1;
    if (rv <= 3 && gv <= 3 && bv <= 3) shadowClipped += 1;
  }

  // Compute max excluding extreme 0/255 clip spikes so midtones remain readable.
  let maxCount = 1;
  for (let bin = 4; bin <= 251; bin += 1) {
    if (r[bin] > maxCount) maxCount = r[bin];
    if (g[bin] > maxCount) maxCount = g[bin];
    if (b[bin] > maxCount) maxCount = b[bin];
    if (luma[bin] > maxCount) maxCount = luma[bin];
  }
  if (maxCount === 1) {
    for (let bin = 0; bin < 256; bin += 1) {
      if (luma[bin] > maxCount) maxCount = luma[bin];
    }
  }

  return {
    r,
    g,
    b,
    luma,
    maxCount,
    highlightClipPct: (highlightClipped / totalPixels) * 100,
    shadowClipPct: (shadowClipped / totalPixels) * 100,
  };
}

/**
 * Produces RGBA overlay marking blown highlights (>= 252 any channel) in coral-red
 * and crushed shadows (<= 3 all channels) in cool ice-blue.
 */
export function buildClippingOverlay(source: Uint8ClampedArray): Uint8ClampedArray {
  const out = new Uint8ClampedArray(source.length);
  for (let i = 0; i < source.length; i += 4) {
    const rv = source[i];
    const gv = source[i + 1];
    const bv = source[i + 2];
    if (rv >= 252 || gv >= 252 || bv >= 252) {
      out[i] = 255;
      out[i + 1] = 88;
      out[i + 2] = 88;
      out[i + 3] = 195;
    } else if (rv <= 3 && gv <= 3 && bv <= 3) {
      out[i] = 96;
      out[i + 1] = 178;
      out[i + 2] = 255;
      out[i + 3] = 195;
    }
  }
  return out;
}

/**
 * Computes fast Sobel luma gradient magnitude and highlights in-focus sharp edges
 * using a high-contrast non-green ice-cyan/amber overlay (respecting PRODUCT.md).
 */
export function buildFocusPeakingOverlay(
  source: Uint8ClampedArray,
  width: number,
  height: number,
  threshold = 72,
): Uint8ClampedArray {
  const out = new Uint8ClampedArray(source.length);
  if (width < 3 || height < 3) return out;
  const luma = new Float32Array(width * height);
  for (let p = 0, i = 0; p < luma.length; p += 1, i += 4) {
    luma[p] = 0.299 * source[i] + 0.587 * source[i + 1] + 0.114 * source[i + 2];
  }
  const thresholdSq = threshold * threshold;
  for (let y = 1; y < height - 1; y += 1) {
    const row = y * width;
    const up = (y - 1) * width;
    const down = (y + 1) * width;
    for (let x = 1; x < width - 1; x += 1) {
      const tl = luma[up + x - 1];
      const tc = luma[up + x];
      const tr = luma[up + x + 1];
      const ml = luma[row + x - 1];
      const mr = luma[row + x + 1];
      const bl = luma[down + x - 1];
      const bc = luma[down + x];
      const br = luma[down + x + 1];

      const gx = -tl + tr - 2 * ml + 2 * mr - bl + br;
      const gy = -tl - 2 * tc - tr + bl + 2 * bc + br;
      const magSq = gx * gx + gy * gy;
      if (magSq >= thresholdSq) {
        const idx = (row + x) * 4;
        out[idx] = 110;
        out[idx + 1] = 212;
        out[idx + 2] = 255;
        out[idx + 3] = Math.min(235, Math.round(135 + Math.sqrt(magSq) * 0.45));
      }
    }
  }
  return out;
}
