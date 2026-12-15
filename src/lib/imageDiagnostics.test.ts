import { afterEach, describe, expect, it, vi } from "vitest";
import { buildClippingOverlay, buildFocusPeakingOverlay, computeHistogram } from "./imageDiagnostics";

describe("imageDiagnostics", () => {
  it("computes histogram bins and clipping percentages accurately", () => {
    // 2 pure white, 1 pure black, 1 mid-gray pixel
    const rgba = new Uint8ClampedArray([
      255, 255, 255, 255,
      254, 254, 254, 255,
      0, 0, 0, 255,
      128, 128, 128, 255,
    ]);
    const hist = computeHistogram(rgba);
    expect(hist.highlightClipPct).toBeCloseTo(50, 2);
    expect(hist.shadowClipPct).toBeCloseTo(25, 2);
    expect(hist.luma[128]).toBe(1);
    expect(hist.r[255]).toBe(1);
  });

  it("marks highlights and shadows in clipping overlay while leaving midtones transparent", () => {
    const rgba = new Uint8ClampedArray([
      255, 200, 100, 255, // highlight clipped (R >= 252)
      2, 2, 2, 255,       // shadow clipped (all <= 3)
      120, 120, 120, 255, // midtone
    ]);
    const overlay = buildClippingOverlay(rgba);
    expect(overlay[3]).toBeGreaterThan(0);
    expect(overlay[0]).toBeGreaterThan(overlay[2]); // red highlight
    expect(overlay[7]).toBeGreaterThan(0);
    expect(overlay[6]).toBeGreaterThan(overlay[4]); // blue shadow
    expect(overlay[11]).toBe(0); // transparent midtone
  });

  it("highlights crisp edges in focus peaking and stays silent on flat images", () => {
    const width = 8;
    const height = 8;
    const flat = new Uint8ClampedArray(width * height * 4).fill(128);
    const flatOverlay = buildFocusPeakingOverlay(flat, width, height);
    const flatLit = Array.from({ length: width * height }, (_, i) => flatOverlay[i * 4 + 3]).filter((a) => a > 0).length;
    expect(flatLit).toBe(0);

    const sharp = new Uint8ClampedArray(width * height * 4);
    for (let y = 0; y < height; y += 1) {
      for (let x = 0; x < width; x += 1) {
        const v = x < 4 ? 20 : 235;
        const i = (y * width + x) * 4;
        sharp[i] = v;
        sharp[i + 1] = v;
        sharp[i + 2] = v;
        sharp[i + 3] = 255;
      }
    }
    const sharpOverlay = buildFocusPeakingOverlay(sharp, width, height);
    const sharpLit = Array.from({ length: width * height }, (_, i) => sharpOverlay[i * 4 + 3]).filter((a) => a > 0).length;
    expect(sharpLit).toBeGreaterThan(0);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  it("falls back to main thread when diagnostics worker errors", async () => {
    class FailingWorker {
      onmessage: ((event: MessageEvent) => void) | null = null;
      onerror: (() => void) | null = null;
      onmessageerror: (() => void) | null = null;
      postMessage() {
        queueMicrotask(() => this.onerror?.());
      }
      terminate() {}
    }
    vi.stubGlobal("Worker", FailingWorker);
    const { runImageDiagnostics } = await import("./diagnosticsRunner");
    const width = 6;
    const height = 6;
    const source = new Uint8ClampedArray(width * height * 4);
    for (let y = 0; y < height; y += 1) {
      for (let x = 0; x < width; x += 1) {
        const v = x < 3 ? 0 : 255;
        const i = (y * width + x) * 4;
        source[i] = v;
        source[i + 1] = v;
        source[i + 2] = v;
        source[i + 3] = 255;
      }
    }
    const result = await runImageDiagnostics({
      source,
      width,
      height,
      needHistogram: true,
      needClipping: true,
      needPeaking: true,
    });
    expect(result.histogram?.highlightClipPct).toBeCloseTo(50, 1);
    expect(result.histogram?.shadowClipPct).toBeCloseTo(50, 1);
    const lit = Array.from({ length: width * height }, (_, i) => result.overlay?.[i * 4 + 3] ?? 0).filter((a) => a > 0).length;
    expect(lit).toBeGreaterThan(0);
  });
});
