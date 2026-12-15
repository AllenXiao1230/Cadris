import { describe, expect, it } from "vitest";
import type { AssistanceResult, Photo } from "../types/photo";
import { computeLibraryAnalytics, formatAnalyticsMarkdown } from "./analytics";

const makePhoto = (overrides: Partial<Photo>): Photo => ({
  path: "/lib/a.jpg",
  relativePath: "a.jpg",
  name: "a.jpg",
  extension: "JPG",
  size: 2_000_000,
  modifiedAt: 1700000000,
  decision: "unreviewed",
  rating: 0,
  ...overrides,
});

describe("library analytics report", () => {
  it("computes keep rates, gear/exposure buckets, color spaces, and AI summary", () => {
    const photos: Photo[] = [
      makePhoto({
        relativePath: "p1.jpg",
        decision: "keep",
        rating: 5,
        colorLabel: "red",
        camera: "FUJIFILM X-T5",
        lens: "XF 35mm F1.4",
        focalLength: "35 mm",
        aperture: "f/1.4",
        iso: "160",
        colorSpace: "Display P3",
        capturedAt: "2026-10-01 17:30:00",
      }),
      makePhoto({
        relativePath: "p2.jpg",
        decision: "reject",
        rating: 1,
        camera: "FUJIFILM X-T5",
        lens: "XF 35mm F1.4",
        focalLength: "35 mm",
        aperture: "f/2.8",
        iso: "3200",
        colorSpace: "Adobe RGB",
        capturedAt: "2026-10-01 18:10:00",
      }),
      makePhoto({
        relativePath: "p3.jpg",
        decision: "keep",
        rating: 4,
        camera: "Sony A7IV",
        lens: "FE 85mm F1.8",
        focalLength: "85 mm",
        aperture: "f/1.8",
        iso: "640",
        colorSpace: "Display P3",
        capturedAt: "2026-10-02 09:00:00",
      }),
      makePhoto({
        relativePath: "p4.jpg",
        decision: "unreviewed",
        rating: 0,
      }),
    ];

    const ai: Record<string, AssistanceResult> = {
      "p1.jpg": {
        relativePath: "p1.jpg",
        blurHint: false,
        blinkHint: false,
        sharpnessScore: 88,
        qualityScore: 86,
        faceCount: 1,
        recommendedBest: true,
        engine: "onnx-coreml",
      },
      "p2.jpg": {
        relativePath: "p2.jpg",
        blurHint: true,
        blinkHint: true,
        sharpnessScore: 22,
        qualityScore: 30,
        faceCount: 1,
        recommendedBest: false,
        engine: "onnx-coreml",
      },
    };

    const report = computeLibraryAnalytics(photos, "整個圖庫", new Map(Object.entries(ai)));
    expect(report.total).toBe(4);
    expect(report.keep).toBe(2);
    expect(report.reject).toBe(1);
    expect(report.unreviewed).toBe(1);
    expect(report.keepRate).toBeCloseTo(66.7, 1);
    expect(report.cameras[0].label).toBe("FUJIFILM X-T5");
    expect(report.cameras[0].keepRate).toBe(50);
    expect(report.colorSpaces.find((c) => c.label === "Display P3")?.total).toBe(2);
    expect(report.ai.analyzedCount).toBe(2);
    expect(report.ai.blurCount).toBe(1);
    expect(report.ai.blinkCount).toBe(1);
    expect(report.ai.avgKeptQuality).toBe(86);
    expect(report.ai.avgRejectedQuality).toBe(30);

    const md = formatAnalyticsMarkdown(report, "婚禮紀錄");
    expect(md).toContain("# Cadris 審片統計與交片報告 — 婚禮紀錄");
    expect(md).toContain("FUJIFILM X-T5");
    expect(md).toContain("Display P3");
    expect(md).toContain("66.7%");
  });
});
