// @vitest-environment jsdom
import { createRef } from "react";
import { cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Photo } from "../../types/photo";
import { LoupeView } from "./LoupeView";

vi.mock("../common/CachedPhotoImage", () => ({
  CachedPhotoImage: ({ alt }: { alt?: string }) => <img alt={alt ?? ""} />,
}));

vi.mock("../liquid-glass/glass-layer", () => ({
  GlassLayer: () => null,
}));

const samplePhoto: Photo = {
  path: "/library/DSC_0001.JPG",
  relativePath: "DSC_0001.JPG",
  name: "DSC_0001.JPG",
  extension: "JPG",
  size: 4096,
  modifiedAt: 1,
  decision: "unreviewed",
  rating: 0,
};

afterEach(cleanup);

describe("LoupeView keyboard arrow delegation", () => {
  it("lets ArrowLeft/ArrowRight bubble to window when unzoomed (scale === 1)", () => {
    const onNudgePan = vi.fn();
    const windowKey = vi.fn();
    window.addEventListener("keydown", windowKey);

    const { getByLabelText } = render(
      <LoupeView
        root="/library"
        previewProfile="balanced"
        rawCacheOnly={false}
        current={samplePhoto}
        isBurstBest={false}
        history={[]}
        scale={1}
        pan={{ x: 0, y: 0 }}
        stageRef={createRef<HTMLDivElement>()}
        onStartPan={vi.fn()}
        onMovePan={vi.fn()}
        onEndPan={vi.fn()}
        onNudgePan={onNudgePan}
        onScale={vi.fn()}
        onSetNativeScale={vi.fn()}
        onReset={vi.fn()}
        onRememberRatio={vi.fn()}
        onAddBurstToComparison={vi.fn()}
        onMarkBurstBest={vi.fn()}
        onRestoreHistory={vi.fn()}
      />,
    );

    const stage = getByLabelText("照片檢視");
    fireEvent.keyDown(stage, { key: "ArrowRight" });
    expect(onNudgePan).not.toHaveBeenCalled();
    expect(windowKey).toHaveBeenCalledTimes(1);
    window.removeEventListener("keydown", windowKey);
  });

  it("intercepts arrow keys to pan when zoomed in (scale > 1)", () => {
    const onNudgePan = vi.fn();
    const windowKey = vi.fn();
    window.addEventListener("keydown", windowKey);

    const { getByLabelText } = render(
      <LoupeView
        root="/library"
        previewProfile="balanced"
        rawCacheOnly={false}
        current={samplePhoto}
        isBurstBest={false}
        history={[]}
        scale={2}
        pan={{ x: 0, y: 0 }}
        stageRef={createRef<HTMLDivElement>()}
        onStartPan={vi.fn()}
        onMovePan={vi.fn()}
        onEndPan={vi.fn()}
        onNudgePan={onNudgePan}
        onScale={vi.fn()}
        onSetNativeScale={vi.fn()}
        onReset={vi.fn()}
        onRememberRatio={vi.fn()}
        onAddBurstToComparison={vi.fn()}
        onMarkBurstBest={vi.fn()}
        onRestoreHistory={vi.fn()}
      />,
    );

    const stage = getByLabelText("原始像素照片；使用方向鍵平移");
    fireEvent.keyDown(stage, { key: "ArrowRight" });
    expect(onNudgePan).toHaveBeenCalledWith({ x: -48, y: 0 });
    expect(windowKey).not.toHaveBeenCalled();
    window.removeEventListener("keydown", windowKey);
  });
});
