// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AssistanceResult, Photo } from "../../types/photo";
import { AiBatchApplyDialog, computeAiBatchPlan } from "./AiBatchApplyDialog";

// jsdom has no canvas renderer. Exercise the same fallback as a WebView without GPU support.
beforeEach(() => {
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const makePhoto = (relativePath: string, decision: Photo["decision"] = "unreviewed"): Photo => ({
  path: `/lib/${relativePath}`,
  relativePath,
  name: relativePath,
  extension: relativePath.endsWith(".RAF") ? "RAF" : "JPG",
  size: 1000,
  modifiedAt: 1,
  decision,
  rating: 0,
});

describe("AiBatchApplyDialog & computeAiBatchPlan", () => {
  const photos: Photo[] = [
    makePhoto("best.JPG", "unreviewed"),
    makePhoto("best.RAF", "unreviewed"),
    makePhoto("blur.JPG", "unreviewed"),
    makePhoto("blink.JPG", "unreviewed"),
    makePhoto("reviewed.JPG", "keep"),
  ];
  const assist = new Map<string, AssistanceResult>([
    ["best.JPG", { relativePath: "best.JPG", blurHint: false, blinkHint: false, sharpnessScore: 86, qualityScore: 88, faceCount: 1, recommendedBest: true, engine: "onnx-coreml" }],
    ["blur.JPG", { relativePath: "blur.JPG", blurHint: true, blinkHint: false, sharpnessScore: 18, qualityScore: 24, faceCount: 0, recommendedBest: false, engine: "onnx-coreml" }],
    ["blink.JPG", { relativePath: "blink.JPG", blurHint: false, blinkHint: true, sharpnessScore: 68, qualityScore: 42, faceCount: 1, recommendedBest: false, engine: "onnx-coreml" }],
    ["reviewed.JPG", { relativePath: "reviewed.JPG", blurHint: true, blinkHint: false, sharpnessScore: 15, qualityScore: 20, faceCount: 0, recommendedBest: false, engine: "onnx-coreml" }],
  ]);

  it("expands RAW+JPEG pairs, skips already reviewed by default, and flags blink frames", () => {
    const plan = computeAiBatchPlan(photos, assist, {
      keepBest: true,
      rejectBlurOrBlink: true,
      onlyUnreviewed: true,
      minSharpness: 32,
    });
    expect(plan.keepTargets.map((p) => p.relativePath)).toEqual(["best.JPG", "best.RAF"]);
    expect(plan.rejectTargets.map((p) => p.relativePath)).toEqual(["blur.JPG", "blink.JPG"]);
    expect(plan.skippedReviewed).toBe(1);
  });

  it("renders preview counts and invokes onApply with computed plan", () => {
    const onApply = vi.fn();
    render(
      <AiBatchApplyDialog
        open={true}
        photos={photos}
        assistanceByPath={assist}
        saving={false}
        onApply={onApply}
        onClose={vi.fn()}
      />,
    );
    expect(screen.getByRole("button", { name: "套用至 4 張照片" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "套用至 4 張照片" }));
    expect(onApply).toHaveBeenCalledTimes(1);
    expect(onApply.mock.calls[0][0].keepTargets).toHaveLength(2);
    expect(onApply.mock.calls[0][0].rejectTargets).toHaveLength(2);
  });

  it("supports keepBestPerGroup and Magic Number targetKeepCount while preserving pair atomicity", () => {
    const groupPhotos: Photo[] = [
      makePhoto("g1-a.JPG"),
      makePhoto("g1-a.RAF"),
      makePhoto("g1-b.JPG"),
      makePhoto("g2-a.JPG"),
      makePhoto("solo.JPG"),
    ];
    const groupAssist = new Map<string, AssistanceResult>([
      ["g1-a.JPG", { relativePath: "g1-a.JPG", blurHint: false, blinkHint: false, sharpnessScore: 80, qualityScore: 82, faceCount: 0, recommendedBest: false, engine: "onnx-coreml" }],
      ["g1-b.JPG", { relativePath: "g1-b.JPG", blurHint: false, blinkHint: false, sharpnessScore: 90, qualityScore: 93, faceCount: 0, recommendedBest: false, engine: "onnx-coreml" }],
      ["g2-a.JPG", { relativePath: "g2-a.JPG", blurHint: false, blinkHint: false, sharpnessScore: 76, qualityScore: 78, faceCount: 0, recommendedBest: false, engine: "onnx-coreml" }],
      ["solo.JPG", { relativePath: "solo.JPG", blurHint: false, blinkHint: false, sharpnessScore: 72, qualityScore: 74, faceCount: 0, recommendedBest: false, engine: "onnx-coreml" }],
    ]);
    const groups = [{ id: "visual:g1-a.JPG", photos: [groupPhotos[0], groupPhotos[2]] }];

    // Per-group best selects g1-b.JPG inside the visual group.
    const perGroupPlan = computeAiBatchPlan(
      groupPhotos,
      groupAssist,
      { keepBest: false, keepBestPerGroup: true, rejectBlurOrBlink: false, onlyUnreviewed: true, minSharpness: 32 },
      groups,
    );
    expect(perGroupPlan.keepTargets.map((p) => p.relativePath)).toEqual(["g1-b.JPG"]);

    // Magic Number targetKeepCount = 2 picks g1-b.JPG + g1-a pair (next highest qualityScore = 82, both JPG+RAF).
    const magicPlan = computeAiBatchPlan(
      groupPhotos,
      groupAssist,
      {
        keepBest: true,
        keepBestPerGroup: true,
        targetKeepEnabled: true,
        targetKeepCount: 2,
        rejectBlurOrBlink: false,
        onlyUnreviewed: true,
        minSharpness: 32,
      },
      groups,
    );
    expect(magicPlan.keepTargets.map((p) => p.relativePath)).toEqual(["g1-a.JPG", "g1-a.RAF", "g1-b.JPG"]);
  });
});
