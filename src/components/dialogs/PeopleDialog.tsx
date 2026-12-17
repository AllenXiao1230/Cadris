import { useEffect, useState } from "react";
import { useDialogFocus } from "../../hooks/useDialogFocus";
import { GLASS_DIALOG_OPTICS } from "../../lib/glassOptics";
import { formatStorageBytes } from "../../lib/format";
import type {
  AiDownloadProgress,
  FaceIdModelStatus,
  PersonClusterSummary,
  Photo,
  PreviewProfile,
} from "../../types/photo";
import { CachedPhotoImage } from "../common/CachedPhotoImage";
import { GlassLayer } from "../liquid-glass/glass-layer";

type PeopleDialogProps = {
  open: boolean;
  root: string | null;
  photosByPath: Map<string, Photo>;
  profile: PreviewProfile;
  rawCacheOnly: boolean;
  people: PersonClusterSummary[];
  activePersonId: number | null;
  clustering: boolean;
  modelStatus: FaceIdModelStatus | null;
  downloadingModel: boolean;
  downloadProgress: AiDownloadProgress | null;
  onDownloadModel: () => void;
  onRunCluster: () => void;
  onSelectPerson: (personId: number | null) => void;
  onRenamePerson: (personId: number, name: string) => void;
  onToggleVip: (personId: number, isVip: boolean) => void;
  onMergePeople: (targetId: number, sourceIds: number[]) => void;
  onClose: () => void;
};

export function PeopleDialog({
  open,
  root,
  photosByPath,
  profile,
  rawCacheOnly,
  people,
  activePersonId,
  clustering,
  modelStatus,
  downloadingModel,
  downloadProgress,
  onDownloadModel,
  onRunCluster,
  onSelectPerson,
  onRenamePerson,
  onToggleVip,
  onMergePeople,
  onClose,
}: PeopleDialogProps) {
  const dialogRef = useDialogFocus(open, onClose);
  const [editingId, setEditingId] = useState<number | null>(null);
  const [draftName, setDraftName] = useState("");
  const [mergeSelection, setMergeSelection] = useState<number[]>([]);

  useEffect(() => {
    if (!open) {
      setEditingId(null);
      setMergeSelection([]);
    }
  }, [open]);

  if (!open) return null;

  const toggleMergeSelect = (id: number) => {
    setMergeSelection((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  };

  const handleMerge = () => {
    if (mergeSelection.length < 2) return;
    const [targetId, ...sourceIds] = mergeSelection;
    onMergePeople(targetId, sourceIds);
    setMergeSelection([]);
  };

  return (
    <div className="modal-backdrop" role="presentation" onMouseDown={onClose}>
      <div
        ref={dialogRef}
        data-glass-host=""
        className="modal-dialog people-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="people-dialog-title"
        tabIndex={-1}
        onMouseDown={(event) => event.stopPropagation()}
      >
        <GlassLayer optics={GLASS_DIALOG_OPTICS} />
        <div className="modal-header">
          <div>
            <h2 id="people-dialog-title">人物與 VIP 主角</h2>
            <p className="modal-subtitle">
              標記 VIP ★ 後，AI 閉眼／模糊警告與 E 鍵跳臉會優先聚焦主角，自動忽略背景路人。
            </p>
          </div>
          <button type="button" className="secondary" onClick={onClose} aria-label="關閉人物視窗">
            關閉
          </button>
        </div>

        <div className="modal-body people-dialog-body">
          {!modelStatus?.installed ? (
            <div className="people-setup-card">
              <p>
                尚未安裝離線人物辨識模型（ArcFace MobileFaceNet，約{" "}
                {formatStorageBytes(modelStatus?.totalSizeBytes ?? 13_616_099)}）。安裝後可於本機自動聚類人物並啟用
                VIP 主角權重與 Compare 同臉並排。
              </p>
              <button
                type="button"
                className="primary"
                disabled={downloadingModel}
                onClick={onDownloadModel}
              >
                {downloadingModel && downloadProgress
                  ? `下載中 ${Math.round((downloadProgress.downloadedBytes / Math.max(1, downloadProgress.totalBytes)) * 100)}%…`
                  : downloadingModel
                    ? "下載並校驗模型中…"
                    : "下載人物辨識模型（~13 MB）"}
              </button>
            </div>
          ) : (
            <div className="people-toolbar">
              <button
                type="button"
                className="primary"
                disabled={!root || clustering}
                onClick={onRunCluster}
              >
                {clustering ? "正在建立人物聚類…" : people.length > 0 ? "更新人物聚類" : "建立人物聚類"}
              </button>
              {activePersonId !== null && (
                <button
                  type="button"
                  className="secondary"
                  onClick={() => {
                    onSelectPerson(null);
                    onClose();
                  }}
                >
                  清除人物篩選
                </button>
              )}
              {mergeSelection.length >= 2 && (
                <button type="button" className="secondary" onClick={handleMerge}>
                  合併已勾選的 {mergeSelection.length} 位人物
                </button>
              )}
            </div>
          )}

          {people.length === 0 ? (
            <div className="people-empty-state">
              <p>
                {modelStatus?.installed
                  ? "尚無人物群組。請先對圖庫執行 AI 品質分析，再按上方「建立人物聚類」。"
                  : "完成模型下載後即可在此管理人物與 VIP 主角。"}
              </p>
            </div>
          ) : (
            <div className="people-grid">
              {people.map((person) => {
                const isSelected = activePersonId === person.id;
                const isMergeChecked = mergeSelection.includes(person.id);
                const isEditing = editingId === person.id;
                const box = person.coverFaceBox;
                const facePosStyle = box
                  ? {
                      objectPosition: `${Math.round(((box[0] + box[2]) / 2) * 100)}% ${Math.round(((box[1] + box[3]) / 2) * 100)}%`,
                    }
                  : undefined;

                return (
                  <div
                    key={person.id}
                    className={`person-card${person.isVip ? " is-vip" : ""}${isSelected ? " is-active" : ""}`}
                  >
                    <div className="person-card-top">
                      <label className="person-merge-check" title="勾選以合併重複人物">
                        <input
                          type="checkbox"
                          checked={isMergeChecked}
                          onChange={() => toggleMergeSelect(person.id)}
                        />
                      </label>
                      <button
                        type="button"
                        className={`person-vip-btn${person.isVip ? " active" : ""}`}
                        onClick={() => onToggleVip(person.id, !person.isVip)}
                        title={person.isVip ? "取消 VIP 主角" : "設為 VIP 主角"}
                      >
                        {person.isVip ? "★ VIP" : "☆ 設 VIP"}
                      </button>
                    </div>

                    <button
                      type="button"
                      className="person-avatar-btn"
                      onClick={() => {
                        onSelectPerson(isSelected ? null : person.id);
                        onClose();
                      }}
                      title={`篩選 ${person.name} 的 ${person.photoCount} 張照片`}
                    >
                      {root && person.coverPath && photosByPath.get(person.coverPath) ? (
                        <CachedPhotoImage
                          root={root}
                          photo={photosByPath.get(person.coverPath)!}
                          variant="grid"
                          previewProfile={profile}
                          rawCacheOnly={rawCacheOnly}
                          alt={person.name}
                          className="person-avatar-img"
                          style={facePosStyle}
                        />
                      ) : (
                        <span className="person-avatar-placeholder">{person.name.slice(0, 2)}</span>
                      )}
                    </button>

                    <div className="person-card-meta">
                      {isEditing ? (
                        <form
                          className="person-rename-form"
                          onSubmit={(event) => {
                            event.preventDefault();
                            const trimmed = draftName.trim();
                            if (trimmed) onRenamePerson(person.id, trimmed);
                            setEditingId(null);
                          }}
                        >
                          <input
                            type="text"
                            value={draftName}
                            onChange={(event) => setDraftName(event.target.value)}
                            maxLength={80}
                            autoFocus
                            onBlur={() => {
                              const trimmed = draftName.trim();
                              if (trimmed && trimmed !== person.name) {
                                onRenamePerson(person.id, trimmed);
                              }
                              setEditingId(null);
                            }}
                          />
                        </form>
                      ) : (
                        <button
                          type="button"
                          className="person-name-btn"
                          onClick={() => {
                            setEditingId(person.id);
                            setDraftName(person.name);
                          }}
                          title="點擊重新命名人物"
                        >
                          {person.name}
                        </button>
                      )}
                      <span className="person-count">
                        {person.photoCount} 張照片 · {person.faceCount} 臉
                      </span>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
