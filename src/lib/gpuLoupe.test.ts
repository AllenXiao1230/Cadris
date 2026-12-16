import { describe, expect, it } from "vitest";
import {
  channelModeIndex,
  clampExposureEv,
  clampShadowBoost,
  DEFAULT_GPU_LOUPE_PARAMS,
  fallbackLoupeFilterCss,
  hasTemporaryGradeAdjustment,
  isGpuLoupeActive,
} from "./gpuLoupe";

describe("gpuLoupe helpers", () => {
  it("clamps exposure EV to [-2, +2] in quarter-stop steps", () => {
    expect(clampExposureEv(0)).toBe(0);
    expect(clampExposureEv(1.3)).toBe(1.25);
    expect(clampExposureEv(-1.88)).toBe(-2);
    expect(clampExposureEv(5.5)).toBe(2);
    expect(clampExposureEv(-9.9)).toBe(-2);
    expect(clampExposureEv(Number.NaN)).toBe(0);
  });

  it("clamps shadow boost to integer stops [0, 3]", () => {
    expect(clampShadowBoost(-1)).toBe(0);
    expect(clampShadowBoost(0)).toBe(0);
    expect(clampShadowBoost(1.6)).toBe(2);
    expect(clampShadowBoost(7)).toBe(3);
    expect(clampShadowBoost(Number.POSITIVE_INFINITY)).toBe(0);
  });

  it("maps channel inspection modes to shader integer indices", () => {
    expect(channelModeIndex("rgb")).toBe(0);
    expect(channelModeIndex("r")).toBe(1);
    expect(channelModeIndex("g")).toBe(2);
    expect(channelModeIndex("b")).toBe(3);
    expect(channelModeIndex("luma")).toBe(4);
  });

  it("detects when GPU shader overlay should be active", () => {
    expect(isGpuLoupeActive(DEFAULT_GPU_LOUPE_PARAMS)).toBe(false);
    expect(isGpuLoupeActive({ ...DEFAULT_GPU_LOUPE_PARAMS, exposureEv: 0.5 })).toBe(true);
    expect(isGpuLoupeActive({ ...DEFAULT_GPU_LOUPE_PARAMS, shadowBoost: 1 })).toBe(true);
    expect(isGpuLoupeActive({ ...DEFAULT_GPU_LOUPE_PARAMS, channelMode: "r" })).toBe(true);
    expect(isGpuLoupeActive({ ...DEFAULT_GPU_LOUPE_PARAMS, showClipping: true })).toBe(true);
    expect(isGpuLoupeActive({ ...DEFAULT_GPU_LOUPE_PARAMS, showFocusPeaking: true })).toBe(true);
  });

  it("distinguishes temporary grade adjustments from clipping/peaking overlays", () => {
    expect(hasTemporaryGradeAdjustment(DEFAULT_GPU_LOUPE_PARAMS)).toBe(false);
    expect(hasTemporaryGradeAdjustment({ exposureEv: -0.5, shadowBoost: 0, channelMode: "rgb" })).toBe(true);
    expect(hasTemporaryGradeAdjustment({ exposureEv: 0, shadowBoost: 2, channelMode: "rgb" })).toBe(true);
    expect(hasTemporaryGradeAdjustment({ exposureEv: 0, shadowBoost: 0, channelMode: "luma" })).toBe(true);
  });

  it("produces fallback CSS filter only when temporary adjustments are active", () => {
    expect(fallbackLoupeFilterCss(DEFAULT_GPU_LOUPE_PARAMS)).toBeUndefined();
    expect(fallbackLoupeFilterCss({ exposureEv: 1, shadowBoost: 0, channelMode: "rgb" })).toContain("brightness(");
    expect(fallbackLoupeFilterCss({ exposureEv: 0, shadowBoost: 0, channelMode: "luma" })).toBe("grayscale(1)");
  });
});
