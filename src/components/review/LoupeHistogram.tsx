import { useEffect, useRef, useState } from "react";
import { computeHistogram, type HistogramData } from "../../lib/imageDiagnostics";

type LoupeHistogramProps = {
  imageElement: HTMLImageElement | null;
  imageKey: string;
};

const SAMPLE_MAX_EDGE = 224;

export function LoupeHistogram({ imageElement, imageKey }: LoupeHistogramProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [stats, setStats] = useState<{ highlight: number; shadow: number } | null>(null);

  useEffect(() => {
    if (!imageElement || !imageElement.complete || imageElement.naturalWidth < 2 || imageElement.naturalHeight < 2) {
      setStats(null);
      return;
    }

    let histogram: HistogramData | null = null;
    try {
      const scale = Math.min(1, SAMPLE_MAX_EDGE / Math.max(imageElement.naturalWidth, imageElement.naturalHeight));
      const w = Math.max(2, Math.round(imageElement.naturalWidth * scale));
      const h = Math.max(2, Math.round(imageElement.naturalHeight * scale));
      const offscreen = document.createElement("canvas");
      offscreen.width = w;
      offscreen.height = h;
      const offCtx = offscreen.getContext("2d", { willReadFrequently: true });
      if (!offCtx) {
        setStats(null);
        return;
      }
      offCtx.drawImage(imageElement, 0, 0, w, h);
      const data = offCtx.getImageData(0, 0, w, h).data;
      histogram = computeHistogram(data);
    } catch {
      // Cross-origin tainted or headless canvas without 2D support: degrade silently.
      setStats(null);
      return;
    }

    setStats({ highlight: histogram.highlightClipPct, shadow: histogram.shadowClipPct });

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
        const normalized = Math.min(1, bins[i] / histogram!.maxCount);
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
  }, [imageElement, imageKey]);

  if (!stats) return null;

  return (
    <section className="histogram-summary" aria-label="即時 RGB 直方圖">
      <div className="histogram-heading">
        <b>直方圖</b>
        <span className="histogram-clip-stats">
          暗部 {stats.shadow.toFixed(1)}% · 亮部 {stats.highlight.toFixed(1)}%
        </span>
      </div>
      <canvas ref={canvasRef} className="histogram-canvas" width={256} height={68} aria-hidden="true" />
    </section>
  );
}
