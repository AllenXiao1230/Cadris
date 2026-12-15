import { useCallback, useEffect, useRef, useState, type PointerEvent, type RefObject } from "react";
import { colorLabels, defaultShortcuts, labels, LOUPE_MAX_SCALE, LOUPE_MIN_SCALE } from "../../lib/constants";
import { bytes, isMacPlatform, photoFormats, ratingLabel, shortcutLabel } from "../../lib/format";
import { GLASS_LIVE_OVERLAY_OPTICS } from "../../lib/glassOptics";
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
  ShortcutMap,
} from "../../types/photo";
import { CachedPhotoImage } from "../common/CachedPhotoImage";
import { GlassLayer } from "../liquid-glass/glass-layer";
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
      className={active ? "face-crop-tile active" : "face-crop-tile"}
      onClick={onSelect}
      aria-label={`跳至第 ${index + 1} 張人臉，清晰度 ${face.sharpnessScore}${face.eyesClosed ? "，疑似閉眼" : ""}`}
      title={`點擊 1:1 聚焦人臉 #${index + 1}`}
    >
      <canvas ref={canvasRef} width={64} height={64} aria-hidden="true" />
      <span className="face-crop-score">{face.sharpnessScore}</span>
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
  interacting?: boolean;
  filmstripOpen?: boolean;
  showClipping?: boolean;
  showFocusPeaking?: boolean;
  activeFaceIndex?: number;
  stageRef: RefObject<HTMLDivElement | null>;
  onStartPan: (event: PointerEvent<HTMLDivElement>) => void;
  onMovePan: (event: PointerEvent<HTMLDivElement>) => void;
  onEndPan: (event: PointerEvent<HTMLDivElement>) => void;
  onNudgePan: (offset: { x: number; y: number }) => void;
  onScale: (scale: number) => void;
  onSetNativeScale: (scale: number) => void;
  onReset: () => void;
  onToggleFilmstrip?: () => void;
  onToggleClipping?: () => void;
  onToggleFocusPeaking?: () => void;
  onFocusFace?: (index: number, face: FaceFocusMetric) => void;
  onRememberRatio: (relativePath: string, image: HTMLImageElement) => void;
  onAddBurstToComparison: () => void;
  onMarkBurstBest: () => void;
  onRestoreHistory: (entry: DecisionHistoryEntry) => void;
  onColorLabel?: (color: ColorLabel) => void;
  onSaveNote?: (relativePath: string, note: string) => void;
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
  interacting = false,
  filmstripOpen = false,
  showClipping = false,
  showFocusPeaking = false,
  activeFaceIndex = -1,
  stageRef,
  onStartPan,
  onMovePan,
  onEndPan,
  onNudgePan,
  onScale,
  onSetNativeScale,
  onReset,
  onToggleFilmstrip,
  onToggleClipping,
  onToggleFocusPeaking,
  onFocusFace,
  onRememberRatio,
  onAddBurstToComparison,
  onMarkBurstBest,
  onRestoreHistory,
  onColorLabel,
  onSaveNote,
  onRevealInFileManager,
  onOpenExternalEditor,
}: LoupeViewProps) {
  const [fitScale, setFitScale] = useState(1);
  const [loadedImage, setLoadedImage] = useState<HTMLImageElement | null>(null);
  const [histogram, setHistogram] = useState<HistogramData | null>(null);
  const [noteDraft, setNoteDraft] = useState(current.note ?? "");
  const noteTimerRef = useRef<number | null>(null);
  const overlayCanvasRef = useRef<HTMLCanvasElement>(null);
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

  const updateFitScale = useCallback((image?: HTMLImageElement) => {
    const target = image ?? stageRef.current?.querySelector<HTMLImageElement>("img.loupe-image");
    if (!target?.naturalWidth || !target?.naturalHeight || !target.clientWidth || !target.clientHeight) return null;
    const nextScale = Math.min(target.clientWidth / target.naturalWidth, target.clientHeight / target.naturalHeight, 1);
    if (Number.isFinite(nextScale) && nextScale > 0) {
      setFitScale(nextScale);
      return nextScale;
    }
    return null;
  }, [stageRef]);

  useEffect(() => {
    setFitScale(1);
    setLoadedImage(null);
    setHistogram(null);
    sampleCacheRef.current = null;
    histogramKeyRef.current = null;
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
    const update = () => updateFitScale();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, [updateFitScale]);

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

  useEffect(() => {
    if (!loadedImage) return;
    let frame: number | null = null;
    const synchronizeFitScale = () => {
      if (frame !== null) window.cancelAnimationFrame(frame);
      frame = window.requestAnimationFrame(() => {
        frame = null;
        updateFitScale(loadedImage);
      });
    };
    synchronizeFitScale();
    if (typeof ResizeObserver === "undefined") return () => { if (frame !== null) window.cancelAnimationFrame(frame); };
    const observer = new ResizeObserver(synchronizeFitScale);
    observer.observe(loadedImage);
    if (stageRef.current) observer.observe(stageRef.current);
    return () => {
      if (frame !== null) window.cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [loadedImage, stageRef, updateFitScale]);

  const nudgeForKey = (key: string) => {
    if (key === "ArrowLeft") return { x: 48, y: 0 };
    if (key === "ArrowRight") return { x: -48, y: 0 };
    if (key === "ArrowUp") return { x: 0, y: 48 };
    if (key === "ArrowDown") return { x: 0, y: -48 };
    return null;
  };

  useEffect(() => {
    const needOverlay = showClipping || showFocusPeaking;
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
      needClipping: showClipping,
      needPeaking: showFocusPeaking,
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
  }, [loadedImage, current.relativePath, showClipping, showFocusPeaking]);

  const actualScale = fitScale * scale;
  const nativeScale = Math.min(LOUPE_MAX_SCALE, Math.max(LOUPE_MIN_SCALE, 1 / fitScale));
  const isAtNativeScale = Math.abs(actualScale - 1) < 0.02;
  const isZoomed = scale > LOUPE_MIN_SCALE + 0.001;

  function handleImageLoad(image: HTMLImageElement) {
    onRememberRatio(current.relativePath, image);
    setLoadedImage(image);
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
          style={{ transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${scale})` }}
        />
        {(showClipping || showFocusPeaking) && (
          <canvas
            ref={overlayCanvasRef}
            className="loupe-diagnostic-overlay"
            aria-hidden="true"
            style={{
              width: loadedImage?.clientWidth || undefined,
              height: loadedImage?.clientHeight || undefined,
              transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${scale})`,
            }}
          />
        )}
        <div data-glass-host="" className="loupe-controls" role="group" aria-label="照片縮放控制" onPointerDown={(event) => event.stopPropagation()}>
          <GlassLayer
            material="clear"
            blur={2}
            tint={0.52}
            live={interacting}
            backdrop=".stage"
            swell={false}
            pull={false}
            optics={GLASS_LIVE_OVERLAY_OPTICS}
          />
          <button type="button" onClick={() => onScale(scale - 0.2)}>縮小</button>
          <label>
            縮放{" "}
            <input
              aria-label="單張照片縮放比例"
              type="range"
              min={LOUPE_MIN_SCALE}
              max={LOUPE_MAX_SCALE}
              step="0.1"
              value={scale}
              onChange={(event) => onScale(Number(event.target.value))}
            />
          </label>
          <output aria-live="polite">{Math.round(actualScale * 100)}%</output>
          {isZoomed && !isAtNativeScale && (
            <button type="button" onClick={onReset} title="縮放至整張照片適合視窗">
              適合
            </button>
          )}
          <button type="button" onClick={() => (isAtNativeScale ? onReset() : onSetNativeScale(nativeScale))}>
            {isAtNativeScale ? "適合" : "1:1"}
          </button>
          <button type="button" onClick={() => onScale(scale + 0.2)}>放大</button>
          {onToggleClipping && (
            <button
              type="button"
              aria-pressed={showClipping}
              onClick={onToggleClipping}
              title={`過曝／死黑警示 (${shortcutLabel(shortcuts["toggle-clipping"])})`}
            >
              溢位
            </button>
          )}
          {onToggleFocusPeaking && (
            <button
              type="button"
              aria-pressed={showFocusPeaking}
              onClick={onToggleFocusPeaking}
              title={`對焦峰值 (${shortcutLabel(shortcuts["toggle-focus-peaking"])})`}
            >
              峰值
            </button>
          )}
          {onToggleFilmstrip && (
            <button
              type="button"
              aria-pressed={filmstripOpen}
              onClick={onToggleFilmstrip}
              title={`切換底片帶 (${shortcutLabel(shortcuts["toggle-filmstrip"])})`}
            >
              底片帶
            </button>
          )}
        </div>
      </div>
      <aside>
        <span className={`loupe-decision-pill ${current.decision}`}>{labels[current.decision]}</span>
        <h2>{current.name}</h2>
        <p>{current.relativePath}</p>
        <LoupeHistogram histogram={histogram} />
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
                  placeholder="輸入交片或修圖備註（會同步至 XMP 描述）…"
                  onChange={(event) => {
                    const next = event.target.value;
                    setNoteDraft(next);
                    if (noteTimerRef.current !== null) window.clearTimeout(noteTimerRef.current);
                    noteTimerRef.current = window.setTimeout(() => {
                      noteTimerRef.current = null;
                      onSaveNote(current.relativePath, next);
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
