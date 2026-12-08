import { useCallback, useEffect, useRef, useState, type PointerEvent, type RefObject } from "react";
import { defaultShortcuts, labels, LOUPE_MAX_SCALE, LOUPE_MIN_SCALE } from "../../lib/constants";
import { bytes, ratingLabel, shortcutLabel } from "../../lib/format";
import { GLASS_LIVE_OVERLAY_OPTICS } from "../../lib/glassOptics";
import type {
  AssistanceResult,
  BurstInfo,
  DecisionHistoryEntry,
  LibraryItem,
  Photo,
  PreviewProfile,
  ShortcutMap,
} from "../../types/photo";
import { CachedPhotoImage } from "../common/CachedPhotoImage";
import { GlassLayer } from "../liquid-glass/glass-layer";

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
  stageRef: RefObject<HTMLDivElement | null>;
  onStartPan: (event: PointerEvent<HTMLDivElement>) => void;
  onMovePan: (event: PointerEvent<HTMLDivElement>) => void;
  onEndPan: (event: PointerEvent<HTMLDivElement>) => void;
  onNudgePan: (offset: { x: number; y: number }) => void;
  onScale: (scale: number) => void;
  onSetNativeScale: (scale: number) => void;
  onReset: () => void;
  onToggleFilmstrip?: () => void;
  onRememberRatio: (relativePath: string, image: HTMLImageElement) => void;
  onAddBurstToComparison: () => void;
  onMarkBurstBest: () => void;
  onRestoreHistory: (entry: DecisionHistoryEntry) => void;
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
  stageRef,
  onStartPan,
  onMovePan,
  onEndPan,
  onNudgePan,
  onScale,
  onSetNativeScale,
  onReset,
  onToggleFilmstrip,
  onRememberRatio,
  onAddBurstToComparison,
  onMarkBurstBest,
  onRestoreHistory,
}: LoupeViewProps) {
  const [fitScale, setFitScale] = useState(1);
  const [loadedImage, setLoadedImage] = useState<HTMLImageElement | null>(null);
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
  }, [current.relativePath]);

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

  const actualScale = fitScale * scale;
  const nativeScale = Math.min(LOUPE_MAX_SCALE, Math.max(LOUPE_MIN_SCALE, 1 / fitScale));
  const isAtNativeScale = Math.abs(actualScale - 1) < 0.02;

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
          <button type="button" onClick={() => (isAtNativeScale ? onReset() : onSetNativeScale(nativeScale))}>
            {isAtNativeScale ? "適合" : "1:1"}
          </button>
          <button type="button" onClick={() => onScale(scale + 0.2)}>放大</button>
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
        {currentItem?.kind === "pair" && (
          <section className="pair-summary">
            <b>RAW + JPEG 配對 · {currentItem.photos.length} 個檔案</b>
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
          <dt>星等</dt><dd>{ratingLabel(current.rating)}</dd>
        </dl>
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
