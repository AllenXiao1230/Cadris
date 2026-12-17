import { useEffect, useRef, useState, type CSSProperties } from "react";
import { WebGL2LoupeRenderer, type GpuLoupeParams } from "../../lib/gpuLoupe";

type GpuLoupeCanvasProps = {
  image: HTMLImageElement | null;
  imageKey: string;
  params: GpuLoupeParams;
  style?: CSSProperties;
  onSupportChange?: (supported: boolean) => void;
};

export function GpuLoupeCanvas({
  image,
  imageKey,
  params,
  style,
  onSupportChange,
}: GpuLoupeCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const rendererRef = useRef<WebGL2LoupeRenderer | null>(null);
  const [contextEpoch, setContextEpoch] = useState(0);
  const [ready, setReady] = useState(false);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    const renderer = WebGL2LoupeRenderer.create(canvas);
    rendererRef.current = renderer;
    onSupportChange?.(Boolean(renderer));
    if (!renderer) {
      setReady(false);
      return;
    }

    const handleContextLost = (event: Event) => {
      event.preventDefault();
      rendererRef.current = null;
      setReady(false);
    };
    const handleContextRestored = () => {
      setContextEpoch((epoch) => epoch + 1);
    };

    canvas.addEventListener("webglcontextlost", handleContextLost);
    canvas.addEventListener("webglcontextrestored", handleContextRestored);

    return () => {
      canvas.removeEventListener("webglcontextlost", handleContextLost);
      canvas.removeEventListener("webglcontextrestored", handleContextRestored);
      renderer.dispose();
      if (rendererRef.current === renderer) {
        rendererRef.current = null;
      }
    };
  }, [contextEpoch, onSupportChange]);

  useEffect(() => {
    const renderer = rendererRef.current;
    if (!renderer || !image || renderer.isContextLost() || !image.complete || image.naturalWidth < 2 || image.naturalHeight < 2) {
      setReady(false);
      return;
    }
    const uploaded = renderer.uploadImage(image, imageKey);
    if (!uploaded) {
      setReady(false);
      if (!renderer.isContextLost()) {
        onSupportChange?.(false);
      }
      return;
    }
    const rendered = renderer.render(params);
    setReady(rendered);
  }, [image, imageKey, params, contextEpoch, onSupportChange]);

  return (
    <canvas
      ref={canvasRef}
      className={ready ? "loupe-gpu-canvas active" : "loupe-gpu-canvas"}
      aria-hidden="true"
      style={style}
    />
  );
}
