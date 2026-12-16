import { useEffect, useRef } from "react";
import type { HistogramData } from "../../lib/imageDiagnostics";
import type { RawHistogramData } from "../../types/photo";

type LoupeHistogramProps = {
  histogram: HistogramData | null;
  isRaw?: boolean;
  mode?: "preview" | "raw";
  rawHistogram?: RawHistogramData | null;
  rawLoading?: boolean;
  rawError?: string | null;
  onModeChange?: (mode: "preview" | "raw") => void;
};

export function LoupeHistogram({
  histogram,
  isRaw = false,
  mode = "preview",
  rawHistogram = null,
  rawLoading = false,
  rawError = null,
  onModeChange,
}: LoupeHistogramProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const showingRaw = isRaw && mode === "raw";
  const active = showingRaw ? rawHistogram : histogram;

  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;

    const width = canvas.width;
    const height = canvas.height;
    ctx.clearRect(0, 0, width, height);
    if (!active) return;

    const maxCount = Math.max(1, active.maxCount);
    const drawChannel = (bins: ArrayLike<number>, fill: string) => {
      ctx.beginPath();
      ctx.moveTo(0, height);
      for (let i = 0; i < 256; i += 1) {
        const x = (i / 255) * width;
        const normalized = Math.min(1, (bins[i] ?? 0) / maxCount);
        const y = height - normalized * (height - 4);
        ctx.lineTo(x, y);
      }
      ctx.lineTo(width, height);
      ctx.closePath();
      ctx.fillStyle = fill;
      ctx.fill();
    };

    ctx.globalCompositeOperation = "screen";
    drawChannel(active.r, "rgba(255, 112, 112, 0.48)");
    drawChannel(active.g, "rgba(130, 224, 175, 0.42)");
    drawChannel(active.b, "rgba(116, 188, 255, 0.52)");
    ctx.globalCompositeOperation = "source-over";
    drawChannel(active.luma, "rgba(245, 247, 255, 0.24)");
  }, [active]);

  if (!histogram && !isRaw) return null;

  return (
    <section className="histogram-summary" aria-label={showingRaw ? "真 RAW 感測器直方圖" : "即時 RGB 直方圖"}>
      <div className="histogram-mode-row">
        <b>{showingRaw ? "真 RAW 直方圖" : "直方圖"}</b>
        {isRaw && onModeChange && (
          <div className="histogram-mode-switch" role="group" aria-label="直方圖來源切換">
            <button
              type="button"
              aria-pressed={!showingRaw}
              className={!showingRaw ? "histogram-mode-btn active" : "histogram-mode-btn"}
              onClick={() => onModeChange("preview")}
            >
              預覽 JPG
            </button>
            <button
              type="button"
              aria-pressed={showingRaw}
              className={showingRaw ? "histogram-mode-btn active" : "histogram-mode-btn"}
              onClick={() => onModeChange("raw")}
            >
              真 RAW
            </button>
          </div>
        )}
      </div>
      {active && (
        <div className="histogram-heading">
          <span className="histogram-clip-stats">
            暗部 {active.shadowClipPct.toFixed(1)}% · 亮部 {active.highlightClipPct.toFixed(1)}%
          </span>
          {showingRaw && rawHistogram && (
            <span className="histogram-raw-meta">{rawHistogram.bitDepth}-bit</span>
          )}
        </div>
      )}
      {showingRaw && rawLoading && (
        <p className="histogram-raw-meta">正在解析 RAW 感測器資料…</p>
      )}
      {showingRaw && !rawLoading && rawError && (
        <p className="histogram-raw-meta">{rawError}</p>
      )}
      <canvas ref={canvasRef} className="histogram-canvas" width={256} height={68} aria-hidden="true" />
      {showingRaw && rawHistogram && (
        <div className="histogram-raw-channels" aria-label="RAW 原始感測器各通道亮部溢位比例">
          <span>R 溢位 {rawHistogram.redClipPct.toFixed(2)}%</span>
          <span>G 溢位 {rawHistogram.greenClipPct.toFixed(2)}%</span>
          <span>B 溢位 {rawHistogram.blueClipPct.toFixed(2)}%</span>
        </div>
      )}
    </section>
  );
}
