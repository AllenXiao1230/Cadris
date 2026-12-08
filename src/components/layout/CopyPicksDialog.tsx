import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { RAW_EXTENSIONS, RENDERED_EXTENSIONS } from "../../lib/constants";
import { GLASS_DIALOG_OPTICS } from "../../lib/glassOptics";
import { buildLibraryItems } from "../../lib/library";
import type { CopyPicksProgress, CopyPicksResult, Photo } from "../../types/photo";
import { GlassLayer } from "../liquid-glass/glass-layer";

type CopyScope = "keep" | "rated3" | "visible";
type CopyFormat = "pair" | "raw" | "rendered";

type CopyPicksDialogProps = {
  open: boolean;
  photos: Photo[];
  visiblePhotos: Photo[];
  copying: boolean;
  progress: CopyPicksProgress | null;
  lastResult: CopyPicksResult | null;
  onStartCopy: (params: { destination: string; relativePaths: string[]; preserveStructure: boolean }) => void;
  onClose: () => void;
};

export function CopyPicksDialog({
  open: isOpen,
  photos,
  visiblePhotos,
  copying,
  progress,
  lastResult,
  onStartCopy,
  onClose,
}: CopyPicksDialogProps) {
  const [scope, setScope] = useState<CopyScope>("keep");
  const [format, setFormat] = useState<CopyFormat>("pair");
  const [preserveStructure, setPreserveStructure] = useState(true);
  const [destination, setDestination] = useState("");

  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !copying) {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isOpen, copying, onClose]);

  const targetPaths = useMemo(() => {
    const base = scope === "keep"
      ? photos.filter((photo) => photo.decision === "keep")
      : scope === "rated3"
        ? photos.filter((photo) => photo.rating >= 3)
        : visiblePhotos;

    const baseSet = new Set(base.map((photo) => photo.relativePath));
    const expanded: Photo[] = [];
    const seen = new Set<string>();

    if (format === "pair") {
      for (const item of buildLibraryItems(photos)) {
        if (!item.photos.some((photo) => baseSet.has(photo.relativePath))) continue;
        for (const member of item.photos) {
          if (!seen.has(member.relativePath)) {
            seen.add(member.relativePath);
            expanded.push(member);
          }
        }
      }
    } else {
      for (const photo of base) {
        if (format === "raw" && !RAW_EXTENSIONS.has(photo.extension)) continue;
        if (format === "rendered" && !RENDERED_EXTENSIONS.has(photo.extension)) continue;
        if (!seen.has(photo.relativePath)) {
          seen.add(photo.relativePath);
          expanded.push(photo);
        }
      }
    }
    return expanded.map((photo) => photo.relativePath);
  }, [format, photos, scope, visiblePhotos]);

  if (!isOpen) return null;

  async function chooseDestination() {
    try {
      const folder = await open({ directory: true, multiple: false, title: "選擇精選檔複製目的地" });
      if (typeof folder === "string") setDestination(folder);
    } catch {
      /* Dialog cancelled or unavailable */
    }
  }

  return (
    <div
      className="modal-dialog-backdrop"
      role="presentation"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget && !copying) onClose();
      }}
    >
      <div
        className="modal-dialog-card"
        data-glass-host=""
        role="dialog"
        aria-modal="true"
        aria-labelledby="copy-picks-title"
      >
        <GlassLayer material="clear" blur={5} tint={0.76} swell={false} pull={false} optics={GLASS_DIALOG_OPTICS} />
        <div className="modal-dialog-header">
          <h2 id="copy-picks-title">複製精選照片至資料夾（非破壞）</h2>
          <p>只複製不移動原檔；目標已有相同檔案會安全略過，不同檔自動加序號尾碼避免覆蓋。</p>
        </div>

        <div className="modal-dialog-body">
          <label className="modal-select-field">
            <span>複製範圍</span>
            <select value={scope} disabled={copying} onChange={(event) => setScope(event.target.value as CopyScope)}>
              <option value="keep">所有「保留」照片</option>
              <option value="rated3">3 星以上照片</option>
              <option value="visible">目前篩選結果（{visiblePhotos.length} 張）</option>
            </select>
          </label>

          <label className="modal-select-field">
            <span>檔案格式</span>
            <select value={format} disabled={copying} onChange={(event) => setFormat(event.target.value as CopyFormat)}>
              <option value="pair">RAW + JPEG 成對完整複製</option>
              <option value="raw">僅複製 RAW 原始檔</option>
              <option value="rendered">僅複製 JPEG / HEIC / PNG 等已算圖格式</option>
            </select>
          </label>

          <label className="toggle">
            <input
              type="checkbox"
              checked={preserveStructure}
              disabled={copying}
              onChange={(event) => setPreserveStructure(event.target.checked)}
            />
            <span />
            保留原資料夾子目錄結構
          </label>

          <div className="copy-destination-row">
            <span className="copy-destination-path" title={destination || "尚未選擇目的地資料夾"}>
              {destination || "尚未選擇目的地資料夾"}
            </span>
            <button type="button" disabled={copying} onClick={() => void chooseDestination()}>
              選擇資料夾
            </button>
          </div>

          <div className="ai-batch-preview" role="status" aria-live="polite">
            <div>
              <strong>預計複製</strong>
              <span>{targetPaths.length} 個檔</span>
            </div>
            <div>
              <strong>已複製</strong>
              <span>{progress?.copied ?? lastResult?.copied ?? 0}</span>
            </div>
            <div>
              <strong>略過／改名</strong>
              <span>
                {(progress?.skipped ?? lastResult?.skipped ?? 0)} / {(progress?.renamed ?? lastResult?.renamed ?? 0)}
              </span>
            </div>
          </div>

          {copying && progress && progress.total > 0 && (
            <div className="ai-download-progress" role="status" aria-live="polite">
              <span>正在複製 {progress.processed} / {progress.total}…</span>
              <progress max={progress.total} value={progress.processed} />
            </div>
          )}

          {lastResult && lastResult.failed.length > 0 && (
            <p className="modal-sample-list">失敗項目（{lastResult.failed.length}）：{lastResult.failed.slice(0, 2).join("；")}</p>
          )}
        </div>

        <div className="modal-dialog-footer">
          <button type="button" disabled={copying} onClick={onClose}>關閉</button>
          <button
            type="button"
            className="primary"
            disabled={copying || !destination || targetPaths.length === 0}
            onClick={() => onStartCopy({ destination, relativePaths: targetPaths, preserveStructure })}
          >
            {copying ? "複製中…" : `開始複製 ${targetPaths.length} 個檔案`}
          </button>
        </div>
      </div>
    </div>
  );
}
