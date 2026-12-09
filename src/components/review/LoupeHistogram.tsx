import { useEffect, useRef } from "react";
import type { HistogramData } from "../../lib/imageDiagnostics";

type LoupeHistogramProps = {
  histogram: HistogramData | null;
};

export function LoupeHistogram({ histogram }: LoupeHistogramProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    if (!histogram) return;
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;

    const width = canvas.width;
    const height = canvas.height;
    ctx.clearRect(0, 0, width, height);

    const drawChannel = (bins: Uint32Array, fill: string) => {
      ctx.beginPath();
      ctx.moveTo(0, height);
      for (let i = 0; i < 256; i += 1) {
        const x = (i / 255) * width;
        const normalized = Math.min(1, bins[i] / histogram.maxCount);
        const y = height - normalized * (height - 4);
        ctx.lineTo(x, y);
      }
      ctx.lineTo(width, height);
      ctx.closePath();
      ctx.fillStyle = fill;
      ctx.fill();
    };

    ctx.globalCompositeOperation = "screen";
    drawChannel(histogram.r, "rgba(255, 112, 112, 0.48)");
    drawChannel(histogram.g, "rgba(130, 224, 175, 0.42)");
    drawChannel(histogram.b, "rgba(116, 188, 255, 0.52)");
    ctx.globalCompositeOperation = "source-over";
    drawChannel(histogram.luma, "rgba(245, 247, 255, 0.24)");
  }, [histogram]);

  if (!histogram) return null;

  return (
    <section className="histogram-summary" aria-label="即時 RGB 直方圖">
      <div className="histogram-heading">
        <b>直方圖</b>
        <span className="histogram-clip-stats">
          暗部 {histogram.shadowClipPct.toFixed(1)}% · 亮部 {histogram.highlightClipPct.toFixed(1)}%
        </span>
      </div>
      <canvas ref={canvasRef} className="histogram-canvas" width={256} height={68} aria-hidden="true" />
    </section>
  );
}
