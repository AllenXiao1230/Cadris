import { DeliveryProgress } from "./DeliveryProgress";
import { useMemo, useState } from "react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { useDialogFocus } from "../../hooks/useDialogFocus";
import { isVideoExtension } from "../../lib/format";
import { GLASS_DIALOG_OPTICS } from "../../lib/glassOptics";
import { tauriApi } from "../../lib/tauriApi";
import type { Photo, ProofingPackResult } from "../../types/photo";
import { Icon } from "../common/Icon";
import { GlassLayer } from "../liquid-glass/glass-layer";

type ProofingPackDialogProps = {
  open: boolean;
  root: string;
  photos: Photo[];
  selectedPaths: string[];
  visiblePhotos: Photo[];
  onNotify: (message: string) => void;
  onClose: () => void;
};

type ScopeOption = "keep" | "selected" | "visible";

export function ProofingPackDialog({
  open,
  root,
  photos,
  selectedPaths,
  visiblePhotos,
  onNotify,
  onClose,
}: ProofingPackDialogProps) {
  const defaultTitle = useMemo(() => {
    const clean = root.replace(/[\\/]+$/, "");
    const name = clean.split(/[\\/]/).pop();
    return name || "Cadris 客戶挑片包";
  }, [root]);

  const keepPhotos = useMemo(
    () => photos.filter((photo) => photo.decision === "keep" && !isVideoExtension(photo.extension)),
    [photos],
  );
  const selectedPhotos = useMemo(() => {
    const set = new Set(selectedPaths);
    return photos.filter((photo) => set.has(photo.relativePath) && !isVideoExtension(photo.extension));
  }, [photos, selectedPaths]);
  const visibleStillPhotos = useMemo(
    () => visiblePhotos.filter((photo) => !isVideoExtension(photo.extension)),
    [visiblePhotos],
  );

  const [scope, setScope] = useState<ScopeOption>(() => (keepPhotos.length > 0 ? "keep" : "visible"));
  const [title, setTitle] = useState(defaultTitle);
  const [watermarkText, setWatermarkText] = useState("PROOF · DO NOT PRINT");
  const [maxEdge, setMaxEdge] = useState(1200);
  const [modeOverride, setModeOverride] = useState<"auto" | "single-html" | "folder">("auto");
  const [exporting, setExporting] = useState(false);
  const [result, setResult] = useState<ProofingPackResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  if (!open) return null;

  const targetPhotos =
    scope === "keep"
      ? keepPhotos
      : scope === "selected"
        ? selectedPhotos
        : visibleStillPhotos;

  const recommendedMode: "single-html" | "folder" =
    targetPhotos.length > 150 ? "folder" : "single-html";
  const effectiveMode: "single-html" | "folder" =
    modeOverride === "auto" ? recommendedMode : modeOverride;

  const dialogRef = useDialogFocus(open, exporting ? undefined : onClose);
  const invalidWatermark = /[^A-Za-z0-9 .·\/:©-]/.test(watermarkText) || watermarkText.length > 48;

  async function handleExport() {
    if (invalidWatermark || exporting || targetPhotos.length === 0) return;
    setError(null);
    setResult(null);
    try {
      let destination: string | null = null;
      if (effectiveMode === "single-html") {
        const picked = await saveDialog({
          title: "儲存離線客戶挑片包（單檔 HTML）",
          defaultPath: `${(title.trim() || "cadris-proofing").replace(/[^a-zA-Z0-9\u4e00-\u9fff_-]/g, "_")}.html`,
          filters: [{ name: "HTML 挑片包", extensions: ["html"] }],
        });
        destination = typeof picked === "string" ? picked : null;
      } else {
        const picked = await openDialog({
          title: "選擇父資料夾，將建立新的挑片包子資料夾",
          directory: true,
          multiple: false,
        });
        destination = typeof picked === "string" ? picked : null;
      }
      if (!destination) return;

      setResult(null);
      setExporting(true);
      const res = await tauriApi.exportProofingPack(root, {
        relativePaths: targetPhotos.map((photo) => photo.relativePath),
        destination,
        title: title.trim() || defaultTitle,
        watermarkText: watermarkText.trim(),
        maxEdge,
        mode: effectiveMode,
      });
      setResult(res);
      onNotify(`已匯出離線客戶挑片包（${res.exported} 張）`);
    } catch (err) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setExporting(false);
    }
  }

  return (
    <div
      className="modal-backdrop"
      role="presentation"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget && !exporting) onClose();
      }}
    >
      <div
        data-glass-host=""
        className="modal-dialog proofing-dialog"
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby="proofing-pack-title"
      >
        <GlassLayer optics={GLASS_DIALOG_OPTICS} />
        <div className="modal-header">
          <div>
            <h2 id="proofing-pack-title">匯出離線客戶挑片包（HTML）</h2>
            <p className="modal-subtitle">
              100% 離線產生帶浮水印縮圖的互動網頁。客戶於瀏覽器精選、給星與留言後下載 .json，即可透過「交付 → 匯入客戶回覆（JSON）」預覽並另存回覆，保留原審片決定。
            </p>
          </div>
          <button type="button" className="icon-button" disabled={exporting} onClick={onClose} aria-label="關閉">
            <Icon name="close" />
          </button>
        </div>
        <div className="modal-body">
          <fieldset disabled={exporting} className="proofing-form-grid">
            <label>
              匯出範圍
              <select value={scope} onChange={(event) => setScope(event.target.value as ScopeOption)}>
                <option value="keep">僅保留（Keep）照片（{keepPhotos.length} 張）</option>
                <option value="selected">目前選取照片（{selectedPhotos.length} 張）</option>
                <option value="visible">目前篩選清單（{visibleStillPhotos.length} 張）</option>
              </select>
            </label>
            <label>
              挑片包標題
              <input
                type="text"
                value={title}
                maxLength={120}
                onChange={(event) => setTitle(event.target.value)}
                placeholder="例如：2026 婚禮精選挑片"
              />
            </label>
            <label>
              浮水印文字（空白則不壓印）
              <input
                type="text"
                value={watermarkText}
                aria-invalid={invalidWatermark}
                aria-describedby="watermark-hint"
                onChange={(event) => setWatermarkText(event.target.value)}
                placeholder="例如：PROOF · STUDIO NAME"
              />
              <small id="watermark-hint" role={invalidWatermark ? "alert" : undefined}>
                {invalidWatermark ? "無法壓印目前文字。請改用 48 字內的英文字母、數字、空格或 - . · / : ©" :
                  watermarkText.trim() ? "實際壓印文字：" + watermarkText.trim().toUpperCase() : "不壓印浮水印"}
              </small>
            </label>
            <label>
              縮圖最長邊
              <select value={maxEdge} onChange={(event) => setMaxEdge(Number(event.target.value))}>
                <option value={960}>960 px（輕量快速寄送）</option>
                <option value={1200}>1200 px（標準畫質推薦）</option>
                <option value={1600}>1600 px（細節檢視）</option>
              </select>
            </label>
            <label className="proofing-field-full">
              輸出封裝模式
              <select
                value={modeOverride}
                onChange={(event) => setModeOverride(event.target.value as "auto" | "single-html" | "folder")}
              >
                <option value="auto">
                  自動推薦（目前：{recommendedMode === "single-html" ? "單檔 HTML" : "資料夾套件（>150 張）"}）
                </option>
                <option value="single-html">單檔自包含 HTML（附圖內嵌，單檔直傳最方便）</option>
                <option value="folder">資料夾套件（建立獨立子資料夾）</option>
              </select>
            </label>
          </fieldset>

          {error && <p className="proofing-status error" role="alert">{error}</p>}
          {result && (
            <p className="proofing-status success" role="status">
              匯出完成：{result.exported} 張照片已產生至 <code>{result.outputPath}</code>
              {result.skipped > 0 ? `（略過 ${result.skipped} 項非靜態圖片或無法解碼項目）` : ""}。
            </p>
          )}

          <p className="modal-subtitle">暫停或中斷後，可從「交付 → 交付紀錄與續傳」繼續製作或重新輸出。</p>
          {exporting && <DeliveryProgress root={root} />}
          <div className="modal-actions">
            <button type="button" disabled={exporting} onClick={onClose}>
              關閉
            </button>
            <button
              type="button"
              className="primary-action"
              disabled={invalidWatermark || exporting || targetPhotos.length === 0}
              onClick={() => void handleExport()}
            >
              {exporting
                ? `正在壓印浮水印與封裝（${targetPhotos.length} 張）…`
                : `匯出 ${targetPhotos.length} 張至${effectiveMode === "single-html" ? "單檔 HTML" : "資料夾套件"}`}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
