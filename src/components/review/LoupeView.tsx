import { useCallback, useLayoutEffect, useEffect, useMemo, useRef, useState, type CSSProperties, type PointerEvent, type RefObject } from "react";
import { expandCodeReplacements } from "../../lib/codeReplacement";
import { colorLabels, defaultShortcuts, labels, LOUPE_MIN_SCALE } from "../../lib/constants";
import { bytes, isMacPlatform, isRawExtension, isVideoExtension, photoFormats, ratingLabel, shortcutLabel } from "../../lib/format";
import { tauriApi } from "../../lib/tauriApi";
import {
  clampExposureEv,
  clampShadowBoost,
  fallbackLoupeFilterCss,
  hasTemporaryGradeAdjustment,
  isGpuLoupeActive,
  type ChannelInspectionMode,
  type GpuLoupeParams,
} from "../../lib/gpuLoupe";
import { loupeFrame, measureLoupe } from "../../lib/loupe";
import { runImageDiagnostics } from "../../lib/diagnosticsRunner";
import type { HistogramData } from "../../lib/imageDiagnostics";
import type {
  AssistanceResult,
  BurstInfo,
  ColorLabel,
  DecisionHistoryEntry,
  FaceFocusMetric,
  LibraryItem,
  Photo,
  PreviewProfile,
  RawHistogramData,
  ShortcutMap,
} from "../../types/photo";
import { CachedPhotoImage } from "../common/CachedPhotoImage";
import { GpuLoupeCanvas } from "./GpuLoupeCanvas";
import { LoupeHistogram } from "./LoupeHistogram";

function FaceCropTile({
  image,
  face,
  index,
  active,
  onSelect,
}: {
  image: HTMLImageElement | null;
  face: FaceFocusMetric;
  index: number;
  active: boolean;
  onSelect: () => void;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !image || !image.complete || image.naturalWidth < 2 || image.naturalHeight < 2) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const padX = (face.x2 - face.x1) * 0.25;
    const padY = (face.y2 - face.y1) * 0.25;
    const sx = Math.max(0, Math.floor((face.x1 - padX) * image.naturalWidth));
    const sy = Math.max(0, Math.floor((face.y1 - padY) * image.naturalHeight));
    const ex = Math.min(image.naturalWidth, Math.ceil((face.x2 + padX) * image.naturalWidth));
    const ey = Math.min(image.naturalHeight, Math.ceil((face.y2 + padY) * image.naturalHeight));
    const sw = Math.max(1, ex - sx);
    const sh = Math.max(1, ey - sy);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    try {
      ctx.drawImage(image, sx, sy, sw, sh, 0, 0, canvas.width, canvas.height);
    } catch {
      // Ignore cross-origin draw failures in restricted environments.
    }
  }, [face, image]);

  return (
    <button
      type="button"
      className={
        active
          ? `face-crop-tile active${face.isVip ? " is-vip" : ""}`
          : `face-crop-tile${face.isVip ? " is-vip" : ""}`
      }
      onClick={onSelect}
      aria-label={`跳至${face.personName ? ` ${face.personName}` : `第 ${index + 1} 張人臉`}，清晰度 ${face.sharpnessScore}${face.isVip ? "，VIP 主角" : ""}${face.eyesClosed ? "，疑似閉眼" : ""}`}
      title={`點擊 1:1 聚焦${face.personName ? ` ${face.personName}` : `人臉 #${index + 1}`}`}
    >
      <canvas ref={canvasRef} width={64} height={64} aria-hidden="true" />
      {face.isVip && <span className="face-crop-vip" aria-hidden="true">★</span>}
      <span className="face-crop-score">{face.sharpnessScore}</span>
      {face.personName && <span className="face-crop-name">{face.personName}</span>}
      {face.eyesClosed && <span className="face-crop-blink">閉眼</span>}
    </button>
  );
}

type LoupeViewProps = {
  root: string;
  previewProfile: PreviewProfile;
  rawCacheOnly: boolean;
  current: Photo;
  currentItem?: LibraryItem;
  currentBurst?: BurstInfo;
  isBurstBest: boolean;
  assistance?: AssistanceResult;
  history: DecisionHistoryEntry[];
  shortcuts?: ShortcutMap;
  scale: number;
  pan: { x: number; y: number };
  showClipping?: boolean;
  showFocusPeaking?: boolean;
  showAfOverlay?: boolean;
  activeFaceIndex?: number;
  stageRef: RefObject<HTMLDivElement | null>;
  onStartPan: (event: PointerEvent<HTMLDivElement>) => void;
  onMovePan: (event: PointerEvent<HTMLDivElement>) => void;
  onEndPan: (event: PointerEvent<HTMLDivElement>) => void;
  onNudgePan: (offset: { x: number; y: number }) => void;
  onScale: (scale: number) => void;
  onSetNativeScale: (scale: number) => void;
  onReset: () => void;
  onMetricsChange?: (metrics: { fit: number; nativeScale: number; maxScale: number } | null) => void;
  onFocusFace?: (index: number, face: FaceFocusMetric) => void;
  onRememberRatio: (relativePath: string, image: HTMLImageElement) => void;
  onAddBurstToComparison: () => void;
  onMarkBurstBest: () => void;
  onRestoreHistory: (entry: DecisionHistoryEntry) => void;
  onColorLabel?: (color: ColorLabel) => void;
  onSaveNote?: (relativePath: string, note: string) => void;
  onSaveKeywords?: (relativePath: string, keywords: string[]) => void;
  codeReplacementTable?: Record<string, string>;
  codeReplacementDelimiter?: string;
  onRevealInFileManager?: () => void;
  onOpenExternalEditor?: () => void;
};

export function LoupeView({
  root,
  previewProfile,
  rawCacheOnly,
  current,
  currentItem,
  currentBurst,
  isBurstBest,
  assistance,
  history,
  shortcuts = defaultShortcuts,
  scale,
  pan,
  showClipping = false,
  showFocusPeaking = false,
  showAfOverlay = false,
  activeFaceIndex = -1,
  stageRef,
  onStartPan,
  onMovePan,
  onEndPan,
  onNudgePan,
  onScale,
  onSetNativeScale,
  onReset,
  onMetricsChange,
  onFocusFace,
  onRememberRatio,
  onAddBurstToComparison,
  onMarkBurstBest,
  onRestoreHistory,
  onColorLabel,
  onSaveNote,
  onSaveKeywords,
  codeReplacementTable,
  codeReplacementDelimiter = "\\",
  onRevealInFileManager,
  onOpenExternalEditor,
}: LoupeViewProps) {
  const [size, setSize] = useState<ReturnType<typeof measureLoupe>>(null);
  const [loaded, setLoaded] = useState<{ image: HTMLImageElement; src: string } | null>(null);
  const loadedImage = loaded?.image ?? null;
  const [histogram, setHistogram] = useState<HistogramData | null>(null);
  const [histogramMode, setHistogramMode] = useState<"preview" | "raw">("preview");
  const [rawHistogram, setRawHistogram] = useState<RawHistogramData | null>(null);
  const [rawHistogramLoading, setRawHistogramLoading] = useState(false);
  const [rawHistogramError, setRawHistogramError] = useState<string | null>(null);
  const [livePhotoPlaying, setLivePhotoPlaying] = useState(false);
  const [livePhotoUrl, setLivePhotoUrl] = useState<string | null>(null);
  const isCurrentRaw = isRawExtension(current.extension);
  const isCurrentVideo = isVideoExtension(current.extension);
  const livePhotoCompanion = currentItem?.livePhotoVideo ?? null;
  const [exposureEv, setExposureEv] = useState(0);
  const [shadowBoost, setShadowBoost] = useState(0);
  const [channelMode, setChannelMode] = useState<ChannelInspectionMode>("rgb");
  const [autoResetInspection, setAutoResetInspection] = useState(true);
  const [inspectionExpanded, setInspectionExpanded] = useState(false);
  const [gpuSupported, setGpuSupported] = useState(true);
  const [noteDraft, setNoteDraft] = useState(current.note ?? "");
  const [keywordDraft, setKeywordDraft] = useState("");
  const noteTimerRef = useRef<number | null>(null);
  const overlayCanvasRef = useRef<HTMLCanvasElement>(null);
  const autoResetInspectionRef = useRef(autoResetInspection);
  autoResetInspectionRef.current = autoResetInspection;
  const handleGpuSupportChange = useCallback((supported: boolean) => {
    setGpuSupported(supported);
  }, []);
  const gpuParams = useMemo<GpuLoupeParams>(
    () => ({
      exposureEv,
      shadowBoost,
      channelMode,
      showClipping,
      showFocusPeaking,
    }),
    [exposureEv, shadowBoost, channelMode, showClipping, showFocusPeaking],
  );
  const gpuActive = isGpuLoupeActive(gpuParams);
  const gradeActive = hasTemporaryGradeAdjustment(gpuParams);
  const useGpuPipeline = gpuActive && gpuSupported;
  const useCpuFallbackOverlay = !useGpuPipeline && (showClipping || showFocusPeaking);
  const sampleCacheRef = useRef<{
    key: string;
    maxEdge: number;
    width: number;
    height: number;
    pixels: Uint8ClampedArray;
  } | null>(null);
  const histogramKeyRef = useRef<string | null>(null);
  const scaleRef = useRef(scale);
  scaleRef.current = scale;
  const onScaleRef = useRef(onScale);
  onScaleRef.current = onScale;
  const onMetricsChangeRef = useRef(onMetricsChange);
  onMetricsChangeRef.current = onMetricsChange;

  useLayoutEffect(() => {
    setSize(null);
    setLoaded(null);
    setHistogram(null);
    setRawHistogram(null);
    setRawHistogramError(null);
    setRawHistogramLoading(false);
    setLivePhotoPlaying(false);
    setLivePhotoUrl(null);
    onMetricsChangeRef.current?.(null);
    sampleCacheRef.current = null;
    histogramKeyRef.current = null;
    if (autoResetInspectionRef.current) {
      setExposureEv(0);
      setShadowBoost(0);
      setChannelMode("rgb");
    }
    if (noteTimerRef.current !== null) {
      window.clearTimeout(noteTimerRef.current);
      noteTimerRef.current = null;
    }
  }, [current.relativePath]);

  useEffect(() => {
    setNoteDraft(current.note ?? "");
  }, [current.relativePath, current.note]);

  useEffect(() => () => {
    if (noteTimerRef.current !== null) window.clearTimeout(noteTimerRef.current);
  }, []);

  useEffect(() => {
    const stage = stageRef.current;
    if (!stage) return;
    const handleWheel = (event: WheelEvent) => {
      event.preventDefault();
      const factor = event.deltaY < 0 ? 1.15 : 1 / 1.15;
      onScaleRef.current(scaleRef.current * factor);
    };
    stage.addEventListener("wheel", handleWheel, { passive: false });
    return () => stage.removeEventListener("wheel", handleWheel);
  }, [stageRef]);

  useLayoutEffect(() => {
    const stage = stageRef.current;
    if (!stage || !loadedImage) return;
    let previous: ReturnType<typeof measureLoupe> = null;
    const measure = () => {
      const next = measureLoupe(stage, loadedImage);
      if (!next) return;
      if (previous && previous.fit !== next.fit && scaleRef.current > 1
        && Math.abs(scaleRef.current * previous.fit - 1) < 0.0001) {
        scaleRef.current = next.nativeScale;
        onSetNativeScale(next.nativeScale);
      } else if (scaleRef.current > next.maxScale + 0.0001) {
        scaleRef.current = next.maxScale;
        onSetNativeScale(next.maxScale);
      }
      previous = next;
      setSize(next);
      onMetricsChangeRef.current?.({ fit: next.fit, nativeScale: next.nativeScale, maxScale: next.maxScale });
    };
    // Moving a window between Retina and external displays need not change its CSS size.
    let resolution: MediaQueryList | undefined;
    const watchDensity = () => {
      resolution = window.matchMedia?.(`(resolution: ${window.devicePixelRatio}dppx)`);
      resolution?.addEventListener("change", watchDensity, { once: true });
      measure();
    };
    watchDensity();
    const observer = typeof ResizeObserver !== "undefined" ? new ResizeObserver(measure) : null;
    observer?.observe(stage);
    window.addEventListener("resize", measure);
    return () => {
      resolution?.removeEventListener("change", watchDensity);
      observer?.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, [loaded, loadedImage, stageRef, onSetNativeScale]);

  const nudgeForKey = (key: string) => {
    if (key === "ArrowLeft") return { x: 48, y: 0 };
    if (key === "ArrowRight") return { x: -48, y: 0 };
    if (key === "ArrowUp") return { x: 0, y: 48 };
    if (key === "ArrowDown") return { x: 0, y: -48 };
    return null;
  };

  useEffect(() => {
    if (!livePhotoPlaying || !livePhotoCompanion || !root) {
      setLivePhotoUrl(null);
      return;
    }
    let cancelled = false;
    void tauriApi
      .thumbnailFor({
        root,
        relativePath: livePhotoCompanion.relativePath,
        variant: "original",
        profile: previewProfile,
        cacheOnly: false,
      })
      .then((url) => {
        if (!cancelled) setLivePhotoUrl(url ?? null);
      })
      .catch(() => {
        if (!cancelled) {
          setLivePhotoUrl(null);
          setLivePhotoPlaying(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [livePhotoPlaying, livePhotoCompanion, root, previewProfile]);

  useEffect(() => {
    if (!isCurrentRaw || histogramMode !== "raw" || !root) {
      setRawHistogramLoading(false);
      return;
    }
    let cancelled = false;
    setRawHistogramLoading(true);
    setRawHistogramError(null);
    void tauriApi
      .computeRawHistogram(root, current.relativePath)
      .then((data) => {
        if (cancelled) return;
        setRawHistogram(data ?? null);
      })
      .catch((error) => {
        if (cancelled) return;
        setRawHistogram(null);
        setRawHistogramError(typeof error === "string" ? error : "無法解析此 RAW 的感測器直方圖");
      })
      .finally(() => {
        if (!cancelled) setRawHistogramLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [root, current.relativePath, isCurrentRaw, histogramMode]);

  useEffect(() => {
    const needOverlay = useCpuFallbackOverlay;
    const canvas = overlayCanvasRef.current;
    if (!loadedImage || !loadedImage.complete || loadedImage.naturalWidth < 2 || loadedImage.naturalHeight < 2) {
      if (canvas) {
        const ctx = canvas.getContext("2d");
        ctx?.clearRect(0, 0, canvas.width, canvas.height);
      }
      setHistogram(null);
      return;
    }

    const imageKey = `${current.relativePath}|${loadedImage.currentSrc || loadedImage.src}`;
    const targetMaxEdge = needOverlay ? 720 : 256;
    const needHistogram = histogramKeyRef.current !== imageKey;
    if (!needOverlay && !needHistogram) {
      if (canvas) {
        const ctx = canvas.getContext("2d");
        ctx?.clearRect(0, 0, canvas.width, canvas.height);
      }
      return;
    }

    let sample = sampleCacheRef.current;
    if (!sample || sample.key !== imageKey || sample.maxEdge < targetMaxEdge) {
      try {
        const ratio = Math.min(1, targetMaxEdge / Math.max(loadedImage.naturalWidth, loadedImage.naturalHeight));
        const w = Math.max(2, Math.round(loadedImage.naturalWidth * ratio));
        const h = Math.max(2, Math.round(loadedImage.naturalHeight * ratio));
        const offscreen = document.createElement("canvas");
        offscreen.width = w;
        offscreen.height = h;
        const offCtx = offscreen.getContext("2d", { willReadFrequently: true });
        if (!offCtx) {
          setHistogram(null);
          return;
        }
        offCtx.drawImage(loadedImage, 0, 0, w, h);
        const pixels = offCtx.getImageData(0, 0, w, h).data;
        sample = { key: imageKey, maxEdge: targetMaxEdge, width: w, height: h, pixels };
        sampleCacheRef.current = sample;
      } catch {
        setHistogram(null);
        if (canvas) {
          const ctx = canvas.getContext("2d");
          ctx?.clearRect(0, 0, canvas.width, canvas.height);
        }
        return;
      }
    }

    let cancelled = false;
    void runImageDiagnostics({
      source: sample.pixels,
      width: sample.width,
      height: sample.height,
      needHistogram,
      needClipping: needOverlay && showClipping,
      needPeaking: needOverlay && showFocusPeaking,
    }).then((result) => {
      if (cancelled) return;
      if (result.histogram) {
        histogramKeyRef.current = imageKey;
        setHistogram(result.histogram);
      }
      const overlayCanvas = overlayCanvasRef.current;
      if (!overlayCanvas) return;
      if (!needOverlay || !result.overlay) {
        const ctx = overlayCanvas.getContext("2d");
        ctx?.clearRect(0, 0, overlayCanvas.width, overlayCanvas.height);
        return;
      }
      overlayCanvas.width = result.width;
      overlayCanvas.height = result.height;
      const ctx = overlayCanvas.getContext("2d");
      if (!ctx) return;
      try {
        ctx.putImageData(
          new ImageData(new Uint8ClampedArray(result.overlay), result.width, result.height),
          0,
          0,
        );
      } catch {
        ctx.clearRect(0, 0, result.width, result.height);
      }
    });

    return () => {
      cancelled = true;
    };
  }, [loaded, loadedImage, current.relativePath, showClipping, showFocusPeaking, useCpuFallbackOverlay]);

  const frame = size ? loupeFrame(size, scale, pan) : undefined;
  const fallbackFilter = !gpuSupported && gradeActive ? fallbackLoupeFilterCss(gpuParams) : undefined;
  const imageStyle: CSSProperties | undefined = fallbackFilter
    ? { ...frame, filter: fallbackFilter }
    : frame;
  const gpuImageKey = loaded ? `${current.relativePath}|${loaded.src}` : current.relativePath;
  const fitScale = size?.fit ?? 1;
  const actualScale = fitScale * scale;
  const nativeScale = size?.nativeScale ?? 1;
  const isAtNativeScale = Math.abs(actualScale - 1) < 0.0001;
  const isZoomed = scale > LOUPE_MIN_SCALE + 0.001;

  function handleImageLoad(image: HTMLImageElement) {
    onRememberRatio(current.relativePath, image);
    setLoaded({ image, src: image.currentSrc || image.src });
  }

  return (
    <section className="loupe">
      <div
        className={scale > LOUPE_MIN_SCALE ? "stage zoomed" : "stage"}
        ref={stageRef}
        tabIndex={0}
        aria-label={scale > LOUPE_MIN_SCALE ? "原始像素照片；使用方向鍵平移" : "照片檢視"}
        aria-keyshortcuts={scale > LOUPE_MIN_SCALE ? "ArrowLeft ArrowRight ArrowUp ArrowDown" : undefined}
        onDoubleClick={() => {
          if (isZoomed || isAtNativeScale) onReset();
          else onSetNativeScale(nativeScale);
        }}
        onKeyDown={(event) => {
          if (scale <= LOUPE_MIN_SCALE) return;
          const offset = nudgeForKey(event.key);
          if (!offset) return;
          event.preventDefault();
          event.stopPropagation();
          onNudgePan(offset);
        }}
        onPointerDown={onStartPan}
        onPointerMove={onMovePan}
        onPointerUp={onEndPan}
        onPointerCancel={onEndPan}
      >
        <CachedPhotoImage
          key={current.relativePath}
          root={root}
          photo={current}
          variant="original"
          previewProfile={previewProfile}
          rawCacheOnly={rawCacheOnly}
          className="loupe-image"
          alt={current.name}
          draggable={false}
          onLoad={(event) => handleImageLoad(event.currentTarget)}
          style={imageStyle}
        />
        {livePhotoPlaying && livePhotoUrl && (
          <video
            className="loupe-live-photo-video"
            src={livePhotoUrl}
            autoPlay
            playsInline
            controls
            style={frame}
            onPointerDown={(event) => event.stopPropagation()}
            onEnded={() => setLivePhotoPlaying(false)}
          />
        )}
        {livePhotoCompanion && (
          <button
            type="button"
            className={livePhotoPlaying ? "loupe-live-badge active" : "loupe-live-badge"}
            aria-pressed={livePhotoPlaying}
            onPointerDown={(event) => event.stopPropagation()}
            onClick={(event) => {
              event.stopPropagation();
              setLivePhotoPlaying((playing) => !playing);
            }}
            title="播放 Apple Live Photo 動態影片"
          >
            LIVE
          </button>
        )}
        {!isCurrentVideo && useGpuPipeline && (
          <GpuLoupeCanvas
            image={loadedImage}
            imageKey={gpuImageKey}
            params={gpuParams}
            style={frame}
            onSupportChange={handleGpuSupportChange}
          />
        )}
        {useCpuFallbackOverlay && (
          <canvas
            ref={overlayCanvasRef}
            className="loupe-diagnostic-overlay"
            aria-hidden="true"
            style={frame}
          />
        )}
        {showAfOverlay && current.afPoints && current.afPoints.length > 0 && (
          <svg
            className="loupe-af-overlay"
            viewBox="0 0 1000 1000"
            preserveAspectRatio="none"
            aria-label={`顯示 ${current.afPoints.length} 個相機 AF 對焦點`}
            style={frame}
          >
            {current.afPoints.map((pt, idx) => {
              const rx = Math.max(0, (pt.x - pt.width / 2) * 1000);
              const ry = Math.max(0, (pt.y - pt.height / 2) * 1000);
              const rw = Math.max(18, pt.width * 1000);
              const rh = Math.max(18, pt.height * 1000);
              return (
                <g key={idx} className={pt.active ? "af-box active" : "af-box"}>
                  <rect x={rx} y={ry} width={rw} height={rh} rx={4} />
                  <circle cx={pt.x * 1000} cy={pt.y * 1000} r={4} />
                </g>
              );
            })}
          </svg>
        )}
      </div>
      <aside>
        <span className={`loupe-decision-pill ${current.decision}`}>{labels[current.decision]}</span>
        <h2>{current.name}</h2>
        {current.relativePath !== current.name && (
          <p className="loupe-relative-path">{current.relativePath}</p>
        )}
        <LoupeHistogram
          histogram={histogram}
          isRaw={isCurrentRaw}
          mode={isCurrentRaw ? histogramMode : "preview"}
          rawHistogram={rawHistogram}
          rawLoading={rawHistogramLoading}
          rawError={rawHistogramError}
          onModeChange={setHistogramMode}
        />
        <section className="loupe-inspection-card" aria-label="暫時曝光與通道檢視">
          <div className="loupe-inspection-head">
            <button
              type="button"
              className="loupe-inspection-toggle"
              aria-expanded={inspectionExpanded || gradeActive}
              onClick={() => setInspectionExpanded((prev) => !prev)}
            >
              <b>曝光／通道檢視</b>
              <span className="loupe-inspection-badge">
                {gradeActive
                  ? [
                      Math.abs(exposureEv) > 0.001
                        ? `${exposureEv > 0 ? "+" : ""}${exposureEv.toFixed(2)} EV`
                        : null,
                      shadowBoost > 0 ? `暗部 +${shadowBoost}` : null,
                      channelMode !== "rgb" ? channelMode.toUpperCase() : null,
                    ]
                      .filter(Boolean)
                      .join(" · ")
                  : gpuSupported
                    ? "WebGL2"
                    : "退路"}
              </span>
            </button>
            {gradeActive && (
              <button
                type="button"
                className="loupe-inspection-reset"
                onClick={() => {
                  setExposureEv(0);
                  setShadowBoost(0);
                  setChannelMode("rgb");
                }}
              >
                歸零
              </button>
            )}
          </div>
          {(inspectionExpanded || gradeActive) && (
            <div className="loupe-inspection-body">
              <label className="loupe-ev-row">
                <span>
                  暫時曝光 <b>{exposureEv > 0 ? `+${exposureEv.toFixed(2)}` : exposureEv.toFixed(2)} EV</b>
                </span>
                <input
                  type="range"
                  min={-2}
                  max={2}
                  step={0.25}
                  value={exposureEv}
                  aria-label="暫時曝光 EV 調整"
                  onChange={(event) => setExposureEv(clampExposureEv(Number(event.target.value)))}
                />
              </label>
              <div className="loupe-pill-row" role="group" aria-label="暗部提亮段位">
                <span className="loupe-pill-label">暗部提亮</span>
                <div className="loupe-pill-group">
                  {[0, 1, 2, 3].map((level) => (
                    <button
                      key={level}
                      type="button"
                      aria-pressed={shadowBoost === level}
                      className={shadowBoost === level ? "loupe-pill active" : "loupe-pill"}
                      onClick={() => setShadowBoost(clampShadowBoost(level))}
                    >
                      {level === 0 ? "關閉" : `+${level}`}
                    </button>
                  ))}
                </div>
              </div>
              <div className="loupe-pill-row" role="group" aria-label="單通道檢視模式">
                <span className="loupe-pill-label">通道</span>
                <div className="loupe-pill-group">
                  {(
                    [
                      ["rgb", "RGB"],
                      ["r", "R"],
                      ["g", "G"],
                      ["b", "B"],
                      ["luma", "灰階"],
                    ] as const
                  ).map(([mode, label]) => (
                    <button
                      key={mode}
                      type="button"
                      aria-pressed={channelMode === mode}
                      className={channelMode === mode ? "loupe-pill active" : "loupe-pill"}
                      onClick={() => setChannelMode(mode)}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>
              <label className="loupe-auto-reset-check">
                <input
                  type="checkbox"
                  checked={autoResetInspection}
                  onChange={(event) => setAutoResetInspection(event.target.checked)}
                />
                <span>切圖時自動歸零（僅暫時檢視，不寫入原檔或 XMP）</span>
              </label>
            </div>
          )}
        </section>
        {assistance?.faces && assistance.faces.length > 0 && onFocusFace && (
          <section className="face-focus-strip" aria-label="人臉對焦檢視">
            <b>人臉對焦（按 {shortcutLabel(shortcuts["cycle-face-focus"])} 巡檢）</b>
            <div className="face-focus-grid">
              {assistance.faces.map((face, index) => (
                <FaceCropTile
                  key={`${current.relativePath}-face-${index}`}
                  image={loadedImage}
                  face={face}
                  index={index}
                  active={activeFaceIndex === index}
                  onSelect={() => onFocusFace(index, face)}
                />
              ))}
            </div>
          </section>
        )}
        {currentItem?.kind === "pair" && (
          <section className="pair-summary">
            <b>{photoFormats(currentItem.photos)} 配對 · {currentItem.photos.length} 個檔案</b>
            <p>旗標與星等會一起套用，原始檔不會被移動或刪除。</p>
          </section>
        )}
        {currentBurst && (
          <section className="burst-summary">
            <b>連拍組 · 第 {currentBurst.position + 1} / {currentBurst.total} 張{isBurstBest ? " · 最佳" : ""}</b>
            <div>
              <button type="button" onClick={onAddBurstToComparison}>加入比較</button>
              <button type="button" onClick={onMarkBurstBest}>{isBurstBest ? "目前最佳" : "指定最佳"}</button>
            </div>
          </section>
        )}
        {assistance && (
          <section className="ai-summary" aria-label="AI 影像評估">
            <b>
              AI 影像評估 · 綜合 {assistance.qualityScore} 分
              {assistance.recommendedBest ? " · AI 推薦最佳" : ""}
            </b>
            <div className="ai-metrics">
              <span>清晰 {assistance.sharpnessScore}</span>
              {assistance.aestheticScore !== undefined && <span>美學 {assistance.aestheticScore}</span>}
              {assistance.faceCount > 0 && <span>人臉 {assistance.faceCount}</span>}
            </div>
            {(assistance.summary || assistance.blurHint || assistance.exposureHint || assistance.similarGroup) && (
              <p>
                {[
                  assistance.summary,
                  assistance.blurHint ? "疑似模糊或失焦" : null,
                  assistance.exposureHint ? `曝光${assistance.exposureHint}` : null,
                  assistance.similarGroup ?? null,
                ].filter(Boolean).join(" · ")}
              </p>
            )}
          </section>
        )}
        <dl>
          <dt>格式</dt><dd>{current.extension}</dd>
          <dt>大小</dt><dd>{bytes(current.size)}</dd>
          <dt>拍攝時間</dt><dd>{current.capturedAt ?? "—"}</dd>
          <dt>相機</dt><dd>{current.camera ?? "—"}</dd>
          <dt>鏡頭</dt><dd>{current.lens ?? "—"}</dd>
          <dt>曝光</dt><dd>{current.exposure ?? "—"}</dd>
          <dt>色彩空間</dt>
          <dd>
            {current.colorSpace ? (
              <span className={current.colorSpace !== "sRGB" ? "color-space-badge" : ""}>
                {current.colorSpace}
              </span>
            ) : (
              "—"
            )}
          </dd>
          {current.focusMode && (
            <>
              <dt>對焦模式</dt>
              <dd>{current.focusMode}</dd>
            </>
          )}
          {current.filmSimulation && (
            <>
              <dt>軟片模擬</dt>
              <dd>{current.filmSimulation}</dd>
            </>
          )}
          {current.shutterCount !== undefined && (
            <>
              <dt>快門數</dt>
              <dd>{current.shutterCount.toLocaleString()}</dd>
            </>
          )}
          {(current.gpsPlace || (current.gpsLat !== undefined && current.gpsLon !== undefined)) && (
            <>
              <dt>拍攝地點</dt>
              <dd title={current.gpsLat !== undefined && current.gpsLon !== undefined ? `${current.gpsLat.toFixed(5)}, ${current.gpsLon.toFixed(5)}` : undefined}>
                {current.gpsPlace ?? `${current.gpsLat?.toFixed(4)}, ${current.gpsLon?.toFixed(4)}`}
              </dd>
            </>
          )}
          <dt>星等</dt><dd>{ratingLabel(current.rating)}</dd>
        </dl>
        {onColorLabel && (
          <section className="color-note-summary" aria-label="色彩標籤與單張備註">
            <b>色彩標籤</b>
            <div className="color-label-row" role="group" aria-label="設定色彩標籤">
              {(["red", "yellow", "blue", "purple"] as const).map((color) => {
                const active = current.colorLabel === color;
                const keyName = shortcutLabel(shortcuts[`color-${color}`]);
                return (
                  <button
                    key={color}
                    type="button"
                    aria-pressed={active}
                    className={active ? `color-chip ${color} active` : `color-chip ${color}`}
                    onClick={() => onColorLabel(color)}
                    title={`${colorLabels[color]} (${keyName})`}
                  >
                    <span className={`color-dot ${color}`} aria-hidden="true" />
                    {colorLabels[color]}
                  </button>
                );
              })}
            </div>
            {onSaveNote && (
              <label className="photo-note-field">
                <span>單張備註</span>
                <textarea
                  rows={2}
                  value={noteDraft}
                  placeholder="輸入交片或修圖備註（支援 \代碼\ 展開，同步至 XMP 描述）…"
                  onChange={(event) => {
                    const expanded = codeReplacementTable
                      ? expandCodeReplacements(event.target.value, codeReplacementTable, codeReplacementDelimiter).text
                      : event.target.value;
                    setNoteDraft(expanded);
                    if (noteTimerRef.current !== null) window.clearTimeout(noteTimerRef.current);
                    noteTimerRef.current = window.setTimeout(() => {
                      noteTimerRef.current = null;
                      onSaveNote(current.relativePath, expanded);
                    }, 500);
                  }}
                  onBlur={() => {
                    if (noteTimerRef.current !== null) {
                      window.clearTimeout(noteTimerRef.current);
                      noteTimerRef.current = null;
                    }
                    if (noteDraft.trim() !== (current.note ?? "").trim()) {
                      onSaveNote(current.relativePath, noteDraft);
                    }
                  }}
                />
              </label>
            )}
            {onSaveKeywords && (
              <div className="photo-keywords-field">
                <span>關鍵字（dc:subject）</span>
                {(current.keywords ?? []).length > 0 && (
                  <div className="photo-keyword-chips">
                    {(current.keywords ?? []).map((kw) => (
                      <span key={kw} className="photo-keyword-chip">
                        {kw}
                        <button
                          type="button"
                          aria-label={`移除關鍵字 ${kw}`}
                          onClick={() =>
                            onSaveKeywords(
                              current.relativePath,
                              (current.keywords ?? []).filter((item) => item !== kw),
                            )
                          }
                        >
                          ×
                        </button>
                      </span>
                    ))}
                  </div>
                )}
                <input
                  type="text"
                  value={keywordDraft}
                  placeholder="輸入關鍵字按 Enter 新增（支援 \代碼\）…"
                  onChange={(event) => {
                    const expanded = codeReplacementTable
                      ? expandCodeReplacements(event.target.value, codeReplacementTable, codeReplacementDelimiter).text
                      : event.target.value;
                    setKeywordDraft(expanded);
                  }}
                  onKeyDown={(event) => {
                    if (event.key !== "Enter" && event.key !== ",") return;
                    event.preventDefault();
                    const cleaned = keywordDraft.trim().replace(/^,+|,+$/g, "");
                    if (!cleaned) return;
                    const existing = current.keywords ?? [];
                    if (!existing.some((item) => item.toLowerCase() === cleaned.toLowerCase())) {
                      onSaveKeywords(current.relativePath, [...existing, cleaned]);
                    }
                    setKeywordDraft("");
                  }}
                />
              </div>
            )}
          </section>
        )}
        {(onRevealInFileManager || onOpenExternalEditor) && (
          <section className="external-actions-summary" aria-label="外部檔案操作">
            {onRevealInFileManager && (
              <button type="button" onClick={onRevealInFileManager}>
                {isMacPlatform() ? "在 Finder 顯示" : "在檔案總管顯示"}
              </button>
            )}
            {onOpenExternalEditor && (
              <button type="button" onClick={onOpenExternalEditor}>
                外部編輯器開啟
              </button>
            )}
          </section>
        )}
        {history.length > 0 && (
          <section className="history-summary">
            <b>決策歷程</b>
            {history.slice(0, 4).map((entry) => (
              <div key={entry.id}>
                <span>{labels[entry.previousDecision]} → {labels[entry.nextDecision]} · {entry.previousRating}★ → {entry.nextRating}★</span>
                <button type="button" onClick={() => onRestoreHistory(entry)}>還原</button>
              </div>
            ))}
          </section>
        )}
        <p>
          單張檢視會先完整呈現構圖；按「1:1」或 {shortcutLabel(shortcuts["toggle-view"])} 以原始像素檢查細節。
          <br />可拖曳或用方向鍵平移
          <br />{shortcutLabel(shortcuts["compare-toggle"])}：加入比較　{shortcutLabel(shortcuts.previous)} {shortcutLabel(shortcuts.next)}：前後張　{shortcutLabel(shortcuts.grid)}：圖庫
        </p>
      </aside>
    </section>
  );
}
