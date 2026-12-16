import { useMemo, useState, type PointerEvent } from "react";
import { labels } from "../../lib/constants";
import { ratingLabel } from "../../lib/format";
import { GLASS_CONTROL_GROUP_OPTICS } from "../../lib/glassOptics";
import type { AssistanceResult, CompareRegion, FaceFocusMetric, Photo, PreviewProfile } from "../../types/photo";
import { CachedPhotoImage } from "../common/CachedPhotoImage";
import { GlassLayer } from "../liquid-glass/glass-layer";

type CompareViewProps = {
  root: string;
  previewProfile: PreviewProfile;
  rawCacheOnly: boolean;
  photos: Photo[];
  assistanceByPath?: Map<string, AssistanceResult>;
  zoom: boolean;
  pan: { x: number; y: number };
  onToggleZoom: () => void;
  onResetPan: () => void;
  onSetRegion: (region: CompareRegion) => void;
  onReturnToGrid: () => void;
  onRemove: (photo: Photo) => void;
  onPickWinner?: (photo: Photo) => void;
  onStartPan: (event: PointerEvent<HTMLDivElement>) => void;
  onMovePan: (event: PointerEvent<HTMLDivElement>) => void;
  onEndPan: (event: PointerEvent<HTMLDivElement>) => void;
  onNudgePan: (offset: { x: number; y: number }) => void;
};

export function CompareView({
  root,
  previewProfile,
  rawCacheOnly,
  photos,
  assistanceByPath,
  zoom,
  pan,
  onToggleZoom,
  onResetPan,
  onSetRegion,
  onReturnToGrid,
  onRemove,
  onPickWinner,
  onStartPan,
  onMovePan,
  onEndPan,
  onNudgePan,
}: CompareViewProps) {
  const [region, setRegion] = useState<CompareRegion>("center");
  const [faceAlignMode, setFaceAlignMode] = useState(false);

  // Resolve the best shared person (preferring VIPs) across compared photos for side-by-side face comparison.
  const faceTargets = useMemo(() => {
    if (!assistanceByPath) return { available: false, targetPersonName: null as string | null, byPath: new Map<string, FaceFocusMetric>() };
    const personFreq = new Map<number, { count: number; isVip: boolean; name: string }>();
    let photosWithFace = 0;
    for (const photo of photos) {
      const faces = assistanceByPath.get(photo.relativePath)?.faces ?? [];
      if (faces.length > 0) photosWithFace += 1;
      const seenInPhoto = new Set<number>();
      for (const face of faces) {
        if (face.personId !== undefined && !seenInPhoto.has(face.personId)) {
          seenInPhoto.add(face.personId);
          const prev = personFreq.get(face.personId);
          personFreq.set(face.personId, {
            count: (prev?.count ?? 0) + 1,
            isVip: Boolean(prev?.isVip || face.isVip),
            name: face.personName ?? prev?.name ?? `人物 ${face.personId}`,
          });
        }
      }
    }
    let chosenPersonId: number | null = null;
    let chosenName: string | null = null;
    let bestScore = -1;
    for (const [pid, meta] of personFreq.entries()) {
      if (meta.count < 2) continue;
      const score = (meta.isVip ? 1000 : 0) + meta.count;
      if (score > bestScore) {
        bestScore = score;
        chosenPersonId = pid;
        chosenName = meta.name;
      }
    }
    const byPath = new Map<string, FaceFocusMetric>();
    for (const photo of photos) {
      const faces = assistanceByPath.get(photo.relativePath)?.faces ?? [];
      if (faces.length === 0) continue;
      const matched =
        (chosenPersonId !== null ? faces.find((f) => f.personId === chosenPersonId) : undefined)
        ?? faces.find((f) => f.isVip)
        ?? faces[0];
      if (matched) byPath.set(photo.relativePath, matched);
    }
    return {
      available: photosWithFace >= 2,
      targetPersonName: chosenName,
      byPath,
    };
  }, [assistanceByPath, photos]);

  const nudgeForKey = (key: string) => {
    if (key === "ArrowLeft") return { x: 48, y: 0 };
    if (key === "ArrowRight") return { x: -48, y: 0 };
    if (key === "ArrowUp") return { x: 0, y: 48 };
    if (key === "ArrowDown") return { x: 0, y: -48 };
    return null;
  };

  return (
    <section className="compare" aria-label={`${photos.length} 張照片的比較檢視`}>
      <div data-glass-host="" className="compare-toolbar">
        <GlassLayer material="clear" blur={3} tint={0.56} swell={false} pull={false} optics={GLASS_CONTROL_GROUP_OPTICS} />
        <div>
          <strong>比較 {photos.length} 張</strong>
          <span>放大預覽後，拖曳或用方向鍵同步平移</span>
        </div>
        <div>
          {faceTargets.available && (
            <button
              type="button"
              aria-pressed={faceAlignMode}
              onClick={() => setFaceAlignMode((prev) => !prev)}
              title="自動鎖定每張照片同一位主角（優先 VIP）的臉部裁切並列對比"
            >
              {faceAlignMode
                ? `取消同臉並排${faceTargets.targetPersonName ? `（${faceTargets.targetPersonName}）` : ""}`
                : `同臉並排${faceTargets.targetPersonName ? `（${faceTargets.targetPersonName}）` : ""}`}
            </button>
          )}
          <button type="button" aria-pressed={zoom} onClick={onToggleZoom}>
            {zoom ? "整張檢視" : "放大預覽 1.8×"}
          </button>
          <select
            aria-label="同步檢查區域"
            value={region}
            onChange={(event) => {
              const next = event.target.value as CompareRegion;
              setRegion(next);
              onSetRegion(next);
            }}
          >
            <option value="center">中央</option>
            <option value="top-left">左上</option>
            <option value="top-right">右上</option>
            <option value="bottom-left">左下</option>
            <option value="bottom-right">右下</option>
          </select>
          <button
            type="button"
            onClick={() => {
              setRegion("center");
              onResetPan();
            }}
          >
            置中
          </button>
          <button type="button" onClick={onReturnToGrid}>回到圖庫</button>
        </div>
      </div>
      <div className={`compare-grid count-${photos.length}`}>
        {photos.map((photo, index) => (
          <article className="compare-pane" key={photo.relativePath}>
            <header>
              <span title={photo.name}>{photo.name}</span>
              <div className="compare-pane-actions">
                {onPickWinner && (
                  <button
                    type="button"
                    className="compare-pick-winner"
                    onClick={() => onPickWinner(photo)}
                    aria-label={`保留 ${photo.name} 並淘汰其餘 ${photos.length - 1} 張`}
                    title="保留此張並將其餘比較照片標記為淘汰（可復原）"
                  >
                    留這張，淘汰其餘
                  </button>
                )}
                <button type="button" aria-label={`移出 ${photo.name}`} onClick={() => onRemove(photo)}>移出</button>
              </div>
            </header>
            <div
              className={zoom ? "compare-stage zoomed" : "compare-stage"}
              tabIndex={zoom && index === 0 ? 0 : -1}
              aria-label={zoom && index === 0 ? "同步比較照片；使用方向鍵平移" : undefined}
              aria-keyshortcuts={zoom && index === 0 ? "ArrowLeft ArrowRight ArrowUp ArrowDown" : undefined}
              onKeyDown={(event) => {
                if (!zoom) return;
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
                root={root}
                photo={photo}
                variant="detail"
                previewProfile={previewProfile}
                rawCacheOnly={rawCacheOnly}
                alt={photo.name}
                draggable={false}
                style={(() => {
                  if (faceAlignMode) {
                    const face = faceTargets.byPath.get(photo.relativePath);
                    if (face) {
                      const cx = ((face.x1 + face.x2) / 2) * 100;
                      const cy = ((face.y1 + face.y2) / 2) * 100;
                      const faceSpan = Math.max(face.x2 - face.x1, face.y2 - face.y1, 0.08);
                      const faceScale = Math.min(5.5, Math.max(1.8, 0.52 / faceSpan));
                      return {
                        transformOrigin: `${cx.toFixed(1)}% ${cy.toFixed(1)}%`,
                        transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${faceScale.toFixed(2)})`,
                      };
                    }
                  }
                  return { transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${zoom ? 1.8 : 1})` };
                })()}
              />
            </div>
            <footer>
              <span>
                {photo.extension} · {ratingLabel(photo.rating)}
                {faceAlignMode && faceTargets.byPath.get(photo.relativePath) && (
                  <>
                    {" · "}
                    {faceTargets.byPath.get(photo.relativePath)!.isVip ? "★ " : ""}
                    {faceTargets.byPath.get(photo.relativePath)!.personName ?? "人臉"} 清晰{" "}
                    {faceTargets.byPath.get(photo.relativePath)!.sharpnessScore}
                    {faceTargets.byPath.get(photo.relativePath)!.eyesClosed ? "（閉眼）" : ""}
                  </>
                )}
              </span>
              <span className={`compare-decision ${photo.decision}`}>{labels[photo.decision]}</span>
            </footer>
          </article>
        ))}
      </div>
    </section>
  );
}
