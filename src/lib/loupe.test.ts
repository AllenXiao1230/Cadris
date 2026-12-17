// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { LOUPE_MAX_ACTUAL_SCALE } from "./constants";
import { loupeFrame, measureLoupe } from "./loupe";

function mockStage(width: number, height: number): HTMLElement {
  const stage = document.createElement("div");
  Object.defineProperty(stage, "clientWidth", { value: width });
  Object.defineProperty(stage, "clientHeight", { value: height });
  return stage;
}

function mockImage(naturalWidth: number, naturalHeight: number): HTMLImageElement {
  const image = document.createElement("img");
  Object.defineProperty(image, "naturalWidth", { value: naturalWidth });
  Object.defineProperty(image, "naturalHeight", { value: naturalHeight });
  return image;
}

describe("measureLoupe 200% zoom cap", () => {
  it("caps maxScale at exact 200% actual magnification for large photos while keeping 1:1 at 100%", () => {
    const size = measureLoupe(mockStage(1000, 700), mockImage(6000, 4000));
    expect(size).not.toBeNull();
    expect(size!.fit * size!.nativeScale).toBeCloseTo(1, 5);
    expect(size!.fit * size!.maxScale).toBeCloseTo(LOUPE_MAX_ACTUAL_SCALE, 5);
    expect(Math.round(size!.fit * size!.maxScale * 100)).toBe(200);

    const frameAtMax = loupeFrame(size!, size!.maxScale, { x: 0, y: 0 });
    expect(frameAtMax.width).toBeCloseTo(size!.nativeWidth * 2, 2);
    expect(frameAtMax.height).toBeCloseTo(size!.nativeHeight * 2, 2);
  });

  it("caps maxScale at 200% when the photo already fits at 100%", () => {
    const size = measureLoupe(mockStage(1200, 900), mockImage(600, 400));
    expect(size).not.toBeNull();
    expect(size!.fit).toBe(1);
    expect(size!.nativeScale).toBe(1);
    expect(size!.maxScale).toBe(2);
    expect(Math.round(size!.fit * size!.maxScale * 100)).toBe(200);
  });
});
