import type { CommandItem } from "../dialogs/CommandPalette";
import packageMeta from "../../../package.json";
import {
  formatHardwareInputKey,
  HARDWARE_ACTION_LABELS,
  HARDWARE_PRESET_LABELS,
  HARDWARE_PRESETS,
} from "../../lib/hardwareController";
import { moveRadioFocus } from "../../lib/radioKeys";
import type { Dispatch, SetStateAction } from "react";
import { shortcutGroups, themeLabels } from "../../lib/constants";
import { formatStorageBytes, shortcutLabel, isMacPlatform } from "../../lib/format";
import type {
  AiDownloadProgress,
  AiModelStatus,
  AiTier,
  AppUpdateInfo,
  CacheStatus,
  DecisionMigrationConflict,
  FaceIdModelStatus,
  HardwareAction,
  HardwareBindings,
  HardwarePresetId,
  MidiPortInfo,
  NativeSyncStatus,
  PreviewProfile,
  ReviewSession,
  ReviewSnapshot,
  SemanticIndexProgress,
  SemanticModelStatus,
  ShortcutAction,
  ShortcutMap,
  Theme,
} from "../../types/photo";
import { Icon } from "../common/Icon";
import { SettingsHelp } from "./SettingsHelp";
import { SettingsLayout } from "./SettingsLayout";

type SettingsPageProps = {
  root: string;
  theme: Theme;
  setTheme: Dispatch<SetStateAction<Theme>>;
  gridSize: number;
  setGridSize: Dispatch<SetStateAction<number>>;
  autoAdvance: boolean;
  setAutoAdvance: Dispatch<SetStateAction<boolean>>;
  shortcuts: ShortcutMap;
  editingShortcut: ShortcutAction | null;
  shortcutStatus: string;
  onClose: () => void;
  onStartShortcutEdit: (action: ShortcutAction) => void;
  onRestoreShortcuts: () => void;
  burstGapMs: number;
  setBurstGapMs: Dispatch<SetStateAction<number>>;
  previewProfile: PreviewProfile;
  setPreviewProfile: Dispatch<SetStateAction<PreviewProfile>>;
  preloadCount: number;
  setPreloadCount: Dispatch<SetStateAction<number>>;
  rawCacheOnly: boolean;
  setRawCacheOnly: Dispatch<SetStateAction<boolean>>;
  cacheStatus: CacheStatus | null;
  syncStatus: NativeSyncStatus | null;
  migrationConflicts: DecisionMigrationConflict[];
  reviewSession: ReviewSession | null;
  reviewSnapshots: ReviewSnapshot[];
  onUpdateCacheLimit: (limitMb: number) => void;
  onClearDerivedCache: () => void;
  onRetrySync: (repair?: boolean) => void;
  onResolveMigration: (oldPath: string, action: "keep" | "ignore" | "apply", targetPath?: string) => void;
  onUpdateSession: (mode: "save" | "pause" | "resume") => void;
  onSnapshot: () => void;
  onMergeSnapshot: (id: string) => void;
  aiTier?: AiTier;
  onChangeAiTier?: (tier: AiTier) => void;
  autoAnalyzeOnOpen?: boolean;
  setAutoAnalyzeOnOpen?: Dispatch<SetStateAction<boolean>>;
  aiModelStatus: AiModelStatus | null;
  aiDownloadProgress: AiDownloadProgress | null;
  downloadingAiModels?: boolean;
  aiDownloadError?: string | null;
  analyzingAi: boolean;
  onDownloadAiModels: () => void;
  onDeleteAiModels: () => void;
  onRunAssistance: () => void;
  autoSyncXmp: boolean;
  setAutoSyncXmp: Dispatch<SetStateAction<boolean>>;
  externalEditorPath: string;
  onChooseExternalEditor: () => void;
  onClearExternalEditor: () => void;
  reviewSync?: CommandItem;
  onOpenCopyPicks: () => void;
  onSyncInplaceXmp: () => void;
  onImportDecisions: (source: "xmp" | "finder" | "json") => void;
  onExport: (format: "csv" | "json" | "xmp") => void;
  semanticModelStatus?: SemanticModelStatus | null;
  semanticDownloadProgress?: AiDownloadProgress | null;
  downloadingSemantic?: boolean;
  semanticError?: string | null;
  semanticIndexProgress?: SemanticIndexProgress | null;
  indexingSemantic?: boolean;
  semanticIndexedCount?: number;
  semanticLegacyCount?: number;
  totalPhotosCount?: number;
  onDownloadSemanticModels?: () => void;
  onDeleteSemanticModels?: () => void;
  onIndexSemanticLibrary?: () => void;
  faceIdModelStatus?: FaceIdModelStatus | null;
  downloadingFaceId?: boolean;
  faceIdDownloadProgress?: AiDownloadProgress | null;
  onDownloadFaceIdModel?: () => void;
  onDeleteFaceIdModel?: () => void;
  onOpenPeopleDialog?: () => void;
  hardwareEnabled?: boolean;
  setHardwareEnabled?: Dispatch<SetStateAction<boolean>>;
  hardwarePreset?: HardwarePresetId;
  onSelectHardwarePreset?: (preset: HardwarePresetId) => void;
  hardwareBindings?: HardwareBindings;
  onClearHardwareBinding?: (action: HardwareAction) => void;
  recordingHardwareAction?: HardwareAction | null;
  onStartHardwareRecord?: (action: HardwareAction | null) => void;
  connectedGamepads?: string[];
  midiPorts?: MidiPortInfo[];
  connectedMidiPort?: string | null;
  onRefreshMidiPorts?: () => void;
  onConnectMidiPort?: (portName: string) => void;
  onDisconnectMidiPort?: () => void;
  updateInfo?: AppUpdateInfo | null;
  checkingUpdate?: boolean;
  installingUpdate?: boolean;
  updateError?: string | null;
  onCheckUpdate?: () => void;
  onInstallUpdate?: () => void;
  onOpenReleasePage?: (url: string) => void;
};

const formatBytes = formatStorageBytes;

export function SettingsPage({
  root,
  theme,
  setTheme,
  gridSize,
  setGridSize,
  autoAdvance,
  setAutoAdvance,
  shortcuts,
  editingShortcut,
  shortcutStatus,
  onClose,
  onStartShortcutEdit,
  onRestoreShortcuts,
  burstGapMs,
  setBurstGapMs,
  previewProfile,
  setPreviewProfile,
  preloadCount,
  setPreloadCount,
  rawCacheOnly,
  setRawCacheOnly,
  cacheStatus,
  syncStatus,
  migrationConflicts,
  reviewSession,
  reviewSnapshots,
  onUpdateCacheLimit,
  onClearDerivedCache,
  onRetrySync,
  onResolveMigration,
  onUpdateSession,
  onSnapshot,
  onMergeSnapshot,
  aiTier = "standard",
  onChangeAiTier,
  autoAnalyzeOnOpen = false,
  setAutoAnalyzeOnOpen,
  aiModelStatus,
  aiDownloadProgress,
  downloadingAiModels = false,
  aiDownloadError = null,
  analyzingAi,
  onDownloadAiModels,
  onDeleteAiModels,
  onRunAssistance,
  autoSyncXmp,
  setAutoSyncXmp,
  externalEditorPath,
  onChooseExternalEditor,
  onClearExternalEditor,
  reviewSync,
  onOpenCopyPicks,
  onSyncInplaceXmp,
  onImportDecisions,
  onExport,
  semanticModelStatus = null,
  semanticDownloadProgress = null,
  downloadingSemantic = false,
  semanticError = null,
  semanticIndexProgress = null,
  indexingSemantic = false,
  semanticIndexedCount = 0,
  semanticLegacyCount = 0,
  totalPhotosCount = 0,
  onDownloadSemanticModels,
  onDeleteSemanticModels,
  onIndexSemanticLibrary,
  faceIdModelStatus = null,
  downloadingFaceId = false,
  faceIdDownloadProgress = null,
  onDownloadFaceIdModel,
  onDeleteFaceIdModel,
  onOpenPeopleDialog,
  hardwareEnabled = true,
  setHardwareEnabled,
  hardwarePreset = "micro-handheld",
  onSelectHardwarePreset,
  hardwareBindings = {},
  onClearHardwareBinding,
  recordingHardwareAction = null,
  onStartHardwareRecord,
  connectedGamepads = [],
  midiPorts = [],
  connectedMidiPort = null,
  onRefreshMidiPorts,
  onConnectMidiPort,
  onDisconnectMidiPort,
  updateInfo = null,
  checkingUpdate = false,
  installingUpdate = false,
  updateError = null,
  onCheckUpdate,
  onInstallUpdate,
  onOpenReleasePage,
}: SettingsPageProps) {
  return (
    <SettingsLayout
      library={Boolean(root)}
      migration={migrationConflicts.length > 0}
      semantic={Boolean(onDownloadSemanticModels)}
      updates={Boolean(onCheckUpdate)}
      onClose={onClose}
    >
      <section id="settings-appearance" tabIndex={-1}>
        <h2>外觀與操作</h2>
        <div className="theme-choices" role="radiogroup" aria-label="主題" onKeyDown={moveRadioFocus}>
          {(Object.keys(themeLabels) as Theme[]).map((value) => (
            <button
              type="button"
              key={value}
              role="radio"
              aria-checked={theme === value}
              tabIndex={theme === value ? 0 : -1}
              onClick={() => setTheme(value)}
            >
              <span className="theme-sample" data-swatch={value} aria-hidden="true">
                {theme === value && <Icon name="check" />}
              </span>
              {themeLabels[value]}
            </button>
          ))}
        </div>
        <label>
          縮圖大小 <output>{gridSize}px</output>
          <input
            type="range"
            min="120"
            max="340"
            step="10"
            value={gridSize}
            onChange={(event) => setGridSize(Number(event.target.value))}
          />
        </label>
        <label className="toggle">
          <input
            type="checkbox"
            checked={autoAdvance}
            onChange={(event) => setAutoAdvance(event.target.checked)}
          />
          <span />
          旗標後自動下一張
        </label>
      </section>
      <section id="settings-ai" tabIndex={-1}>
        <div className="settings-section-heading">
          <SettingsHelp title="AI 模型與分析">
            {aiTier === "pro" && (
              <p className="settings-note">
                Pro 會比對雙眼的清晰度，按 E
                可放大到較清晰的眼睛。下載前會暫用已安裝的標準模型。切換等級會重新計算快取。
              </p>
            )}
            <p className="settings-note">
              Cadris 在本機分析清晰度與構圖，推薦最佳照片。照片不會上傳，旗標也不會自動變更。
            </p>
            <p>
              推論引擎為 ONNX Runtime · {aiModelStatus?.accelerator ?? "CPU"}。標準版使用 NIMA、UltraFace 和
              OCEC-M，Pro 版使用 CLIP-IQA+、SCRFD-10G 和 OCEC-L。
            </p>
            {aiModelStatus && (
              <div className="ai-model-list">
                {aiModelStatus.models.map((model) => (
                  <p className="issue" key={model.id}>
                    <strong>{model.name}</strong>（{formatBytes(model.sizeBytes)}）·{" "}
                    {model.installed ? "已安裝" : "尚未下載"} — {model.description}
                  </p>
                ))}
              </div>
            )}
          </SettingsHelp>
          <div>
            {!aiModelStatus?.allInstalled ? (
              <button
                type="button"
                disabled={downloadingAiModels || Boolean(aiDownloadProgress)}
                onClick={onDownloadAiModels}
              >
                {downloadingAiModels || aiDownloadProgress
                  ? "下載模型中…"
                  : `下載${aiTier === "pro" ? "專業高階" : "標準"}模型${aiModelStatus ? `（${formatBytes(aiModelStatus.totalSizeBytes)}）` : ""}`}
              </button>
            ) : (
              <button
                type="button"
                disabled={downloadingAiModels || Boolean(aiDownloadProgress) || analyzingAi}
                onClick={onDeleteAiModels}
              >
                移除模型
              </button>
            )}
            {root && (
              <button type="button" disabled={analyzingAi} onClick={onRunAssistance}>
                {analyzingAi ? "分析中…" : "AI 分析照片"}
              </button>
            )}
          </div>
        </div>
        {onChangeAiTier && (
          <div className="ai-tier-switch" role="radiogroup" onKeyDown={moveRadioFocus} aria-label="AI 模型等級">
            {(
              [
                {
                  value: "standard",
                  title: "標準輕量",
                  size: "約 15.8 MB",
                  installed: aiModelStatus?.standardInstalled,
                },
                { value: "pro", title: "專業高階 Pro", size: "約 176 MB", installed: aiModelStatus?.proInstalled },
              ] as const
            ).map((tier) => (
              <button
                key={tier.value}
                type="button"
                role="radio"
                aria-checked={aiTier === tier.value}
                tabIndex={aiTier === tier.value ? 0 : -1}
                className={aiTier === tier.value ? "active" : ""}
                disabled={downloadingAiModels || Boolean(aiDownloadProgress) || analyzingAi}
                onClick={() => onChangeAiTier(tier.value)}
              >
                <strong>{tier.title}</strong>
                <span>
                  {tier.size} · {tier.installed ? "已安裝" : "尚未下載"}
                </span>
              </button>
            ))}
          </div>
        )}
        {setAutoAnalyzeOnOpen && (
          <label className="toggle">
            <input
              type="checkbox"
              checked={autoAnalyzeOnOpen}
              onChange={(event) => setAutoAnalyzeOnOpen(event.target.checked)}
            />
            <span />
            開啟圖庫時自動於背景執行 AI 分析與語意索引（僅對未快取照片增量分析）
          </label>
        )}
        {aiDownloadError && (
          <p className="settings-error" role="alert">
            下載失敗：{aiDownloadError}
          </p>
        )}
        {aiDownloadProgress && !aiDownloadProgress.done && (
          <div className="ai-download-progress" role="status" aria-live="polite">
            <span>正在下載 {aiDownloadProgress.modelName}…</span>
            <progress
              max={aiDownloadProgress.totalBytes || undefined}
              value={aiDownloadProgress.totalBytes ? aiDownloadProgress.downloadedBytes : undefined}
            />
            <output>
              {formatBytes(aiDownloadProgress.downloadedBytes)}
              {aiDownloadProgress.totalBytes ? ` / ${formatBytes(aiDownloadProgress.totalBytes)}` : ""}
            </output>
          </div>
        )}
        {onDownloadFaceIdModel && (
          <div className="settings-subcard">
            <div className="settings-section-heading">
              <div>
                <h3>人物辨識與 VIP 聚類模型（選配，~13 MB）</h3>
                <p className="settings-note">
                  獨立下載 ArcFace MobileFaceNet（Standard 框裁即可運作，Pro 自動升級為 SCRFD 5 點精準對齊）。
                </p>
              </div>
              <div>
                {!faceIdModelStatus?.installed ? (
                  <button
                    type="button"
                    disabled={downloadingFaceId || Boolean(faceIdDownloadProgress)}
                    onClick={onDownloadFaceIdModel}
                  >
                    {downloadingFaceId ? "下載中…" : "下載人物辨識模型"}
                  </button>
                ) : (
                  <>
                    {root && onOpenPeopleDialog && (
                      <button type="button" onClick={onOpenPeopleDialog}>
                        管理人物與 VIP
                      </button>
                    )}
                    {onDeleteFaceIdModel && (
                      <button type="button" onClick={onDeleteFaceIdModel}>
                        移除人物模型
                      </button>
                    )}
                  </>
                )}
              </div>
            </div>
            {faceIdDownloadProgress && !faceIdDownloadProgress.done && (
              <div className="ai-download-progress" role="status" aria-live="polite">
                <span>正在下載 {faceIdDownloadProgress.modelName}…</span>
                <progress
                  max={faceIdDownloadProgress.totalBytes || undefined}
                  value={faceIdDownloadProgress.totalBytes ? faceIdDownloadProgress.downloadedBytes : undefined}
                />
                <output>{formatBytes(faceIdDownloadProgress.downloadedBytes)}</output>
              </div>
            )}
          </div>
        )}
      </section>
      {onDownloadSemanticModels && (
        <section id="settings-semantic" tabIndex={-1}>
          <div className="settings-section-heading">
            <SettingsHelp title="離線語意搜尋">
              <p className="settings-note">
                語意搜尋使用獨立下載的 SigLIP 2 Base 多語模型（Apache 2.0），以精簡 f16 向量快取於圖庫
                SQLite。安裝並建立索引後，可離線以繁簡中文、日文或英文描述搜尋照片，並啟用「視覺相似場景滑桿」與「找相似照片」。
              </p>
              {semanticModelStatus && (
                <div className="ai-model-list">
                  {semanticModelStatus.models.map((model) => (
                    <p className="issue" key={model.id}>
                      <strong>{model.name}</strong>（{formatBytes(model.sizeBytes)}）·{" "}
                      {model.installed ? "已安裝" : "尚未下載"} — {model.description}
                    </p>
                  ))}
                </div>
              )}
            </SettingsHelp>
            <div>
              {!semanticModelStatus?.allInstalled ? (
                <button
                  type="button"
                  disabled={downloadingSemantic || Boolean(semanticDownloadProgress)}
                  onClick={onDownloadSemanticModels}
                >
                  {downloadingSemantic || semanticDownloadProgress
                    ? "下載語意模型中…"
                    : `下載語意模型（${formatBytes(semanticModelStatus?.totalSizeBytes ?? 412_354_647)}）`}
                </button>
              ) : (
                <>
                  {root && onIndexSemanticLibrary && (
                    <button
                      type="button"
                      disabled={indexingSemantic || totalPhotosCount === 0}
                      onClick={onIndexSemanticLibrary}
                    >
                      {indexingSemantic ? "建立索引中…" : "建立圖庫語意索引"}
                    </button>
                  )}
                  {onDeleteSemanticModels && (
                    <button
                      type="button"
                      disabled={downloadingSemantic || indexingSemantic}
                      onClick={onDeleteSemanticModels}
                    >
                      移除語意模型
                    </button>
                  )}
                </>
              )}
            </div>
          </div>
          {root && semanticModelStatus?.allInstalled && (
            <p className="settings-note">
              目前圖庫 SigLIP 2 語意向量快取：{semanticIndexedCount} / {totalPhotosCount} 張
              {semanticIndexedCount > 100000 && "。文字搜尋與找相似會逐筆比對全部向量，堆疊及標籤建議只涵蓋路徑排序前 100,000 張。"}
              {semanticIndexedCount > 12000 && "。相似堆疊使用近似比對，每張檢查後續 512 張。"}
            </p>
          )}
          {root && semanticLegacyCount > 0 && (
            <p className="settings-note" role="status">
              偵測到 {semanticLegacyCount} 筆舊版 CLIP 索引；按下「建立圖庫語意索引」即可無痛重建為多語 SigLIP 2（f16）向量。
            </p>
          )}
          {semanticError && (
            <p className="settings-error" role="alert">
              {semanticError}
            </p>
          )}
          {semanticDownloadProgress && !semanticDownloadProgress.done && (
            <div className="ai-download-progress" role="status" aria-live="polite">
              <span>正在下載 {semanticDownloadProgress.modelName}…</span>
              <progress
                max={semanticDownloadProgress.totalBytes || undefined}
                value={semanticDownloadProgress.totalBytes ? semanticDownloadProgress.downloadedBytes : undefined}
              />
              <output>
                {formatBytes(semanticDownloadProgress.downloadedBytes)}
                {semanticDownloadProgress.totalBytes
                  ? ` / ${formatBytes(semanticDownloadProgress.totalBytes)}`
                  : ""}
              </output>
            </div>
          )}
          {semanticIndexProgress && !semanticIndexProgress.done && (
            <div className="ai-download-progress" role="status" aria-live="polite">
              <span>正在建立本機語意向量…</span>
              <progress max={semanticIndexProgress.total || undefined} value={semanticIndexProgress.processed} />
              <output>
                {semanticIndexProgress.processed} / {semanticIndexProgress.total}
              </output>
            </div>
          )}
        </section>
      )}
      {root && (
        <>
          <section id="settings-session" tabIndex={-1}>
            <div className="settings-section-heading">
              <SettingsHelp title="工作階段">
                <p>合併快照只補回較舊的決定，不會覆寫後來的變更。</p>
              </SettingsHelp>
              <div>
                <button type="button" onClick={() => onUpdateSession("save")}>
                  儲存進度
                </button>
                <button
                  type="button"
                  onClick={() => onUpdateSession(reviewSession?.pausedAt ? "resume" : "pause")}
                >
                  {reviewSession?.pausedAt ? "繼續" : "暫停"}
                </button>
              </div>
            </div>
            <p className="settings-note">
              {reviewSession
                ? `${reviewSession.reviewedCount} / ${reviewSession.totalCount} 已審${reviewSession.pausedAt ? " · 已暫停" : ""}`
                : "尚未建立工作階段"}
            </p>
            <button type="button" onClick={onSnapshot}>
              建立目前決定快照
            </button>
            {reviewSnapshots.slice(0, 3).map((snapshot) => (
              <p className="issue" key={snapshot.id}>
                {snapshot.label} · {new Date(snapshot.createdAt * 1000).toLocaleString()}{" "}
                <button type="button" onClick={() => onMergeSnapshot(snapshot.id)}>
                  合併快照
                </button>
              </p>
            ))}
          </section>
          <section id="settings-preview" tabIndex={-1}>
            <h2>連拍與預覽</h2>
            <label>
              連拍間隔 <output>{(burstGapMs / 1000).toFixed(1)} 秒</output>
              <input
                type="range"
                min="500"
                max="5000"
                step="250"
                value={burstGapMs}
                onChange={(event) => setBurstGapMs(Number(event.target.value))}
              />
            </label>
            <label>
              預覽模式
              <select
                value={previewProfile}
                onChange={(event) => setPreviewProfile(event.target.value as "speed" | "balanced" | "quality")}
              >
                <option value="speed">速度優先</option>
                <option value="balanced">平衡</option>
                <option value="quality">品質優先</option>
              </select>
            </label>
            <label>
              預先載入照片數
              <select value={preloadCount} onChange={(event) => setPreloadCount(Number(event.target.value))}>
                {[0, 6, 12, 24, 48].map((value) => (
                  <option key={value} value={value}>
                    {value} 張
                  </option>
                ))}
              </select>
            </label>
            <label className="toggle">
              <input
                type="checkbox"
                checked={rawCacheOnly}
                onChange={(event) => setRawCacheOnly(event.target.checked)}
              />
              <span />
              RAW 僅使用已建立的預覽
            </label>
          </section>
          <section id="settings-sync" tabIndex={-1}>
            <div className="settings-section-heading">
              <SettingsHelp title="同步">
                <p>原生標籤同步適用於 macOS Finder。Windows 可在「交付與匯出」建立已審照片的捷徑，原檔不變。</p>
              </SettingsHelp>
              <div>
                {syncStatus?.available ? (
                  <>
                    <button type="button" onClick={() => onRetrySync(false)}>
                      重試等待中的同步
                    </button>
                    <button type="button" onClick={() => onRetrySync(true)}>
                      重新同步所有照片
                    </button>
                  </>
                ) : (
                  <span className="settings-note">此平台未啟用原生標籤</span>
                )}
              </div>
            </div>
            {syncStatus?.available && (
              <p className="settings-note">
                {syncStatus.pending ? `${syncStatus.pending} 項等待 Finder 同步` : "沒有等待中的 Finder 同步"}
              </p>
            )}
            {syncStatus?.issues.slice(0, 3).map((issue) => (
              <p className="issue" key={issue.relativePath}>
                {issue.relativePath} · {issue.lastError ?? `已重試 ${issue.attempts} 次`}
              </p>
            ))}
          </section>
          {migrationConflicts.length > 0 && (
            <section id="settings-migration" tabIndex={-1}>
              <h2>路徑變更</h2>
              <p className="settings-note">
                這些已決定的照片在外部重新命名或移動後，出現多個相同候選。Cadris 不會自動覆寫，請選擇處理方式。
              </p>
              {migrationConflicts.map((conflict) => (
                <div className="migration-conflict" key={conflict.oldPath}>
                  <div className="migration-conflict-paths">
                    <span>原始：{conflict.oldPath}</span>
                    <span>
                      既有決定：
                      {conflict.decision === "keep" ? "保留" : conflict.decision === "reject" ? "淘汰" : "未審"}
                      {conflict.rating ? ` · ${conflict.rating} 星` : ""}
                    </span>
                  </div>
                  <div className="migration-conflict-actions">
                    {conflict.candidatePaths.map((path) => (
                      <button
                        type="button"
                        key={path}
                        onClick={() => onResolveMigration(conflict.oldPath, "apply", path)}
                      >
                        套用至 {path}
                      </button>
                    ))}
                  </div>
                  <div className="migration-conflict-actions">
                    <button type="button" onClick={() => onResolveMigration(conflict.oldPath, "keep")}>
                      保留舊記錄
                    </button>
                    <button type="button" onClick={() => onResolveMigration(conflict.oldPath, "ignore")}>
                      捨棄舊決定
                    </button>
                  </div>
                </div>
              ))}
            </section>
          )}
          <section id="settings-cache" tabIndex={-1}>
            <div className="settings-section-heading">
              <SettingsHelp title="縮圖快取">
                <p>清除只會移除可重新建立的縮圖快取，不會變更原始照片。</p>
              </SettingsHelp>
              <button
                type="button"
                disabled={!cacheStatus || cacheStatus.bytes === 0}
                onClick={onClearDerivedCache}
              >
                清除縮圖快取
              </button>
            </div>
            {cacheStatus ? (
              <>
                <dl className="cache-metrics">
                  <div>
                    <dt>縮圖快取佔用</dt>
                    <dd>{formatBytes(cacheStatus.bytes)}</dd>
                    <small>{cacheStatus.files} 個預覽</small>
                  </div>
                  <div>
                    <dt>可用空間</dt>
                    <dd>{formatBytes(cacheStatus.availableBytes)}</dd>
                    <small>目前圖庫所在磁碟</small>
                  </div>
                </dl>
              </>
            ) : (
              <p className="settings-note">讀取快取狀態中…</p>
            )}
            <label>
              縮圖快取上限
              <select
                value={cacheStatus?.limitMb ?? 2048}
                onChange={(event) => onUpdateCacheLimit(Number(event.target.value))}
              >
                {[512, 1024, 2048, 4096, 8192].map((value) => (
                  <option key={value} value={value}>
                    {value >= 1024 ? `${value / 1024} GB` : `${value} MB`}
                  </option>
                ))}
              </select>
            </label>
            {cacheStatus?.failures.slice(0, 3).map((failure) => (
              <p className="issue" key={failure.relativePath}>
                {failure.relativePath} · {failure.error}
              </p>
            ))}
          </section>
          <section id="settings-delivery" tabIndex={-1}>
            <div className="settings-section-heading">
              <SettingsHelp title="交付與匯出">
                <p>
                  「寫入同目錄 .xmp」會於原照片旁安全合併既有 Lightroom／Capture One
                  調色參數與關鍵字，絕不修改原始照片（自動同步預設關閉）。「另存 XMP」則會在所選父資料夾新建獨立
                  Cadris XMP/ 目錄匯出副本，不改動原圖庫資料夾。
                </p>
              </SettingsHelp>
              <div>
                {reviewSync && (
                  <button type="button" disabled={reviewSync.disabled} onClick={reviewSync.onSelect}>
                    {reviewSync.label}
                  </button>
                )}
                <button type="button" onClick={onOpenCopyPicks}>
                  複製精選檔…
                </button>
                <button type="button" onClick={onSyncInplaceXmp}>
                  寫入同目錄 .xmp
                </button>
                <button type="button" onClick={() => onExport("csv")}>
                  CSV
                </button>
                <button type="button" onClick={() => onExport("json")}>
                  JSON
                </button>
                <button type="button" onClick={() => onExport("xmp")}>
                  另存 XMP
                </button>
              </div>
            </div>

            <label className="toggle">
              <input
                type="checkbox"
                checked={autoSyncXmp}
                onChange={(event) => setAutoSyncXmp(event.target.checked)}
              />
              <span />
              每次決定時自動同步同目錄 .xmp
            </label>
          </section>
          <section id="settings-import" tabIndex={-1}>
            <div className="settings-section-heading">
              <SettingsHelp title="匯入既有決定">
                <p>預設僅補齊目前「未審」的照片，不會覆蓋你在 Cadris 裡已做的決定。</p>
              </SettingsHelp>
              <div>
                <button type="button" onClick={() => onImportDecisions("xmp")}>
                  從同目錄 .xmp 匯入
                </button>
                {isMacPlatform() && syncStatus?.available && <button type="button" onClick={() => onImportDecisions("finder")}>
                  從 Finder 標籤匯入
                </button>}
                <button type="button" onClick={() => onImportDecisions("json")}>
                  從 JSON 匯入
                </button>
              </div>
            </div>
          </section>
        </>
      )}
      <section id="settings-editor" tabIndex={-1}>
        <div className="settings-section-heading">
          <SettingsHelp title="外部修圖軟體">
            <p>在圖庫或單張檢視按 ⌘E 或 Ctrl+E，即可用選定的修圖軟體開啟目前照片。</p>
          </SettingsHelp>
          <div>
            <button type="button" onClick={onChooseExternalEditor}>
              選擇應用程式
            </button>
            {externalEditorPath && (
              <button type="button" onClick={onClearExternalEditor}>
                恢復系統預設
              </button>
            )}
          </div>
        </div>
        <p className="settings-note">{externalEditorPath || "系統預設應用程式"}</p>
      </section>
      <section id="settings-shortcuts" tabIndex={-1} className="shortcut-settings">
        <div className="settings-section-heading">
          <h2>快捷鍵</h2>
          <button type="button" onClick={onRestoreShortcuts}>
            還原預設快捷鍵
          </button>
        </div>
        {shortcutGroups.map((group) => (
          <div className="shortcut-group" key={group.title}>
            <h3>{group.title}</h3>
            <div className="shortcut-list">
              {group.actions.map((item) => (
                <div className="shortcut-row" key={item.action}>
                  <span>{item.label}</span>
                  <button
                    type="button"
                    className={editingShortcut === item.action ? "shortcut-capture active" : "shortcut-capture"}
                    aria-pressed={editingShortcut === item.action}
                    onClick={() => onStartShortcutEdit(item.action)}
                  >
                    {editingShortcut === item.action ? (
                      "按鍵…"
                    ) : (
                      <kbd>{shortcutLabel(shortcuts[item.action])}</kbd>
                    )}
                  </button>
                </div>
              ))}
            </div>
          </div>
        ))}
        {shortcutStatus && (
          <p className="shortcut-status" role="status" aria-live="polite">
            {shortcutStatus}
          </p>
        )}
      </section>
      <section id="settings-hardware" tabIndex={-1}>
        <div className="settings-section-heading">
          <SettingsHelp title="硬體控制器（手把 / MIDI）">
            <p className="settings-note">
              支援藍牙手把（8BitDo Micro、單支 Joy-Con、Xbox／DualSense，透過 Web Gamepad API，雙平台即插即用）與原生 MIDI 控制器（macOS CoreMIDI／Windows WinMM）。點擊下方任一指令即可按下手把鍵或轉動 MIDI 旋鈕直接錄製映射。
            </p>
          </SettingsHelp>
          {setHardwareEnabled && (
            <label className="toggle">
              <input
                type="checkbox"
                checked={hardwareEnabled}
                onChange={(event) => setHardwareEnabled(event.target.checked)}
              />
              <span />
              啟用硬體控制器審片
            </label>
          )}
        </div>

        <div className="hardware-status-grid">
          <div className="hardware-device-box">
            <strong>手把控制器（Gamepad）</strong>
            {connectedGamepads.length > 0 ? (
              <p className="settings-note">已連線：{connectedGamepads.join("、")}</p>
            ) : (
              <p className="settings-note">尚未偵測到手把（接上藍牙或 USB 手把後按任意鍵即可喚醒）</p>
            )}
          </div>
          <div className="hardware-device-box">
            <div className="hardware-midi-header">
              <strong>MIDI 控制器（CoreMIDI / WinMM）</strong>
              {onRefreshMidiPorts && (
                <button type="button" onClick={onRefreshMidiPorts}>
                  重新掃描 MIDI
                </button>
              )}
            </div>
            {connectedMidiPort ? (
              <div className="hardware-midi-connected">
                <span className="settings-note">已連線：{connectedMidiPort}</span>
                {onDisconnectMidiPort && (
                  <button type="button" onClick={onDisconnectMidiPort}>
                    中斷連線
                  </button>
                )}
              </div>
            ) : midiPorts.length > 0 ? (
              <div className="hardware-midi-ports">
                {midiPorts.map((port) => (
                  <button
                    key={port.id}
                    type="button"
                    onClick={() => onConnectMidiPort?.(port.name)}
                  >
                    連線 {port.name}
                  </button>
                ))}
              </div>
            ) : (
              <p className="settings-note">目前未偵測到 MIDI 輸入裝置</p>
            )}
          </div>
        </div>

        {onSelectHardwarePreset && (
          <div className="hardware-preset-row" role="radiogroup" aria-label="硬體映射預設" onKeyDown={moveRadioFocus}>
            {(["micro-handheld", "standard-gamepad", "custom"] as const).map((presetId) => (
              <button
                key={presetId}
                type="button"
                role="radio"
                aria-checked={hardwarePreset === presetId}
                tabIndex={hardwarePreset === presetId ? 0 : -1}
                className={hardwarePreset === presetId ? "active" : ""}
                onClick={() => onSelectHardwarePreset(presetId)}
              >
                {HARDWARE_PRESET_LABELS[presetId]}
              </button>
            ))}
          </div>
        )}

        <div className="shortcut-list hardware-binding-list">
          {HARDWARE_ACTION_LABELS.map((item) => {
            const bound = hardwareBindings[item.action];
            const isRecording = recordingHardwareAction === item.action;
            return (
              <div className="shortcut-row" key={item.action}>
                <span>{item.label}</span>
                <div className="hardware-binding-controls">
                  <button
                    type="button"
                    className={isRecording ? "shortcut-capture active" : "shortcut-capture"}
                    aria-pressed={isRecording}
                    onClick={() => onStartHardwareRecord?.(isRecording ? null : item.action)}
                  >
                    {isRecording ? "請按手把鍵或轉 MIDI 旋鈕…" : formatHardwareInputKey(bound)}
                  </button>
                  {bound && onClearHardwareBinding && (
                    <button
                      type="button"
                      className="hardware-clear-btn"
                      aria-label={`清除 ${item.label} 綁定`}
                      onClick={() => onClearHardwareBinding(item.action)}
                    >
                      ×
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
        {Object.keys(HARDWARE_PRESETS).length > 0 && recordingHardwareAction && (
          <p className="shortcut-status" role="status" aria-live="polite">
            正在錄製「{HARDWARE_ACTION_LABELS.find((a) => a.action === recordingHardwareAction)?.label}」— 請按下手把按鍵或操作 MIDI 控制器（再次點擊按鈕可取消）。
          </p>
        )}
      </section>
      {onCheckUpdate && (
        <section id="settings-version" tabIndex={-1}>
          <div className="settings-section-heading">
            <SettingsHelp title="版本與更新">
              <p>每次啟動時，Cadris 會在背景向 GitHub Releases 檢查正式版。有新版本時才會提醒。檢查不會上傳照片、圖庫或備份紀錄，也不會自動安裝。</p>
            </SettingsHelp>
            <div>
              <button type="button" disabled={checkingUpdate || installingUpdate} onClick={onCheckUpdate}>
                {checkingUpdate ? "檢查中…" : "檢查更新"}
              </button>
              {updateInfo?.hasUpdate && updateInfo.canInstallInApp && onInstallUpdate && (
                <button type="button" className="primary" disabled={installingUpdate} onClick={onInstallUpdate}>
                  {installingUpdate ? "下載驗證中…" : `立即安裝 v${updateInfo.latestVersion}`}
                </button>
              )}
              {updateInfo?.hasUpdate && onOpenReleasePage && (
                <button
                  type="button"
                  className={updateInfo.canInstallInApp ? "" : "primary"}
                  onClick={() => onOpenReleasePage(updateInfo.releaseUrl)}
                >
                  前往下載 v{updateInfo.latestVersion}
                </button>
              )}
            </div>
          </div>
          <p className="settings-note">目前版本：v{updateInfo?.currentVersion ?? packageMeta.version}</p>
          {updateInfo && (
            <p className="settings-note" role="status">
              {updateInfo.message}
            </p>
          )}
          {updateError && (
            <p className="settings-error" role="alert">
              {updateError}
            </p>
          )}
        </section>
      )}
    </SettingsLayout>
  );
}
