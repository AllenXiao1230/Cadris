import { moveRadioFocus } from "../../lib/radioKeys";
import type { Dispatch, SetStateAction } from "react";
import { shortcutGroups, themeLabels } from "../../lib/constants";
import { formatStorageBytes, shortcutLabel } from "../../lib/format";
import type {
  AiDownloadProgress,
  AiModelStatus,
  AiTier,
  AppUpdateInfo,
  CacheStatus,
  DecisionMigrationConflict,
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
  totalPhotosCount?: number;
  onDownloadSemanticModels?: () => void;
  onDeleteSemanticModels?: () => void;
  onIndexSemanticLibrary?: () => void;
  updateInfo?: AppUpdateInfo | null;
  checkingUpdate?: boolean;
  updateError?: string | null;
  onCheckUpdate?: () => void;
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
  totalPhotosCount = 0,
  onDownloadSemanticModels,
  onDeleteSemanticModels,
  onIndexSemanticLibrary,
  updateInfo = null,
  checkingUpdate = false,
  updateError = null,
  onCheckUpdate,
  onOpenReleasePage,
}: SettingsPageProps) {
  return <section className="settings-page" aria-labelledby="settings-title"><div className="settings-card">
    <div className="settings-header">
      <h1 id="settings-title">設定</h1>
      <select aria-label="跳至設定區段" value="" onChange={(event) => {
        const section = document.getElementById(event.target.value);
        section?.focus({ preventScroll: true });
        section?.scrollIntoView({ block: "start" });
      }}>
        <option disabled value="">跳至區段…</option>
        <option value="settings-appearance">外觀與操作</option>
        <option value="settings-ai">AI 模型與分析</option>
        {onDownloadSemanticModels && <option value="settings-semantic">語意搜尋</option>}
        {root && <>
          <option value="settings-session">工作階段</option>
          <option value="settings-preview">連拍與預覽</option>
          <option value="settings-sync">同步</option>
          {migrationConflicts.length > 0 && <option value="settings-migration">路徑變更</option>}
          <option value="settings-cache">縮圖快取</option>
          <option value="settings-delivery">交付與匯出</option>
          <option value="settings-import">匯入決定</option>
        </>}
        <option value="settings-editor">外部修圖軟體</option>
        <option value="settings-shortcuts">快捷鍵</option>
        {onCheckUpdate && <option value="settings-version">版本與更新</option>}
      </select>
      <button type="button" className="icon-button" onClick={onClose} aria-label="返回圖庫" title="返回圖庫"><Icon name="close" /></button></div>
    <section id="settings-appearance" tabIndex={-1}><h2>外觀</h2><label>主題<select value={theme} onChange={(event) => setTheme(event.target.value as Theme)}>{(Object.keys(themeLabels) as Theme[]).map((value) => <option key={value} value={value}>{themeLabels[value]}</option>)}</select></label><label>縮圖 <output>{gridSize}px</output><input type="range" min="120" max="340" step="10" value={gridSize} onChange={(event) => setGridSize(Number(event.target.value))} /></label>
      <label className="toggle"><input type="checkbox" checked={autoAdvance} onChange={(event) => setAutoAdvance(event.target.checked)} /><span />旗標後自動下一張</label></section>
    <section id="settings-ai" tabIndex={-1}>
      <div className="settings-section-heading">
        <h2>本機 AI 模型與品質分析</h2>
        <div>
          {!aiModelStatus?.allInstalled ? (
            <button type="button" disabled={downloadingAiModels || Boolean(aiDownloadProgress)} onClick={onDownloadAiModels}>
              {downloadingAiModels || aiDownloadProgress
                ? "下載模型中…"
                : `下載${aiTier === "pro" ? "專業高階" : "標準"}模型${aiModelStatus ? `（${formatBytes(aiModelStatus.totalSizeBytes)}）` : ""}`}
            </button>
          ) : (
            <button type="button" disabled={downloadingAiModels || Boolean(aiDownloadProgress) || analyzingAi} onClick={onDeleteAiModels}>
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
          {([
            { value: "standard", title: "標準輕量", size: "約 15.8 MB", installed: aiModelStatus?.standardInstalled, note: "NIMA · UltraFace · OCEC-M" },
            { value: "pro", title: "專業高階 Pro", size: "約 176 MB", installed: aiModelStatus?.proInstalled, note: "CLIP-IQA+ · SCRFD-10G 眼部定位 · OCEC-L" },
          ] as const).map((tier) => (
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
              <span>{tier.size} · {tier.installed ? "已安裝" : "尚未下載"}</span>
              <small>{tier.note}</small>
            </button>
          ))}
        </div>
      )}
      {aiTier === "pro" && (
        <p className="settings-note">
          Pro 以五點人臉特徵直接量測雙眼對焦，按 E 鍵會直接放大到最清晰的眼睛；若尚未下載 Pro 模型，分析會暫時使用已安裝的標準模型。切換等級會依各自模型重新計算快取。
        </p>
      )}
      <p className="settings-note">
        完全在本機離線推論（ONNX Runtime · {aiModelStatus?.accelerator ?? "CPU"}），無需 API 金鑰或上傳照片；僅提供清晰度、美學評分與最佳照片推薦，不會自動更改旗標。
      </p>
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
      {aiModelStatus && (
        <div className="ai-model-list">
          {aiModelStatus.models.map((model) => (
            <p className="issue" key={model.id}>
              <strong>{model.name}</strong>（{formatBytes(model.sizeBytes)}）· {model.installed ? "已安裝" : "尚未下載"} — {model.description}
            </p>
          ))}
        </div>
      )}
    </section>
    {onDownloadSemanticModels && (
      <section id="settings-semantic" tabIndex={-1}>
        <div className="settings-section-heading">
          <h2>離線語意搜尋（選配 · CLIP）</h2>
          <div>
            {!semanticModelStatus?.allInstalled ? (
              <button
                type="button"
                disabled={downloadingSemantic || Boolean(semanticDownloadProgress)}
                onClick={onDownloadSemanticModels}
              >
                {downloadingSemantic || semanticDownloadProgress
                  ? "下載語意模型中…"
                  : `下載語意模型（${formatBytes(semanticModelStatus?.totalSizeBytes ?? 154_943_787)}）`}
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
        <p className="settings-note">
          獨立選配下載（不影響核心 ~15.8 MB AI 套件）。安裝並建立向量快取後，可在工具列切換「語意」模式以中英文自然語言搜尋畫面內容（如「夕陽」、「海邊微笑」、「sunset」）。
        </p>
        {root && semanticModelStatus?.allInstalled && (
          <p className="settings-note">
            目前圖庫語意向量快取：{semanticIndexedCount} / {totalPhotosCount} 張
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
              {semanticDownloadProgress.totalBytes ? ` / ${formatBytes(semanticDownloadProgress.totalBytes)}` : ""}
            </output>
          </div>
        )}
        {semanticIndexProgress && !semanticIndexProgress.done && (
          <div className="ai-download-progress" role="status" aria-live="polite">
            <span>正在建立本機語意向量…</span>
            <progress max={semanticIndexProgress.total || undefined} value={semanticIndexProgress.processed} />
            <output>{semanticIndexProgress.processed} / {semanticIndexProgress.total}</output>
          </div>
        )}
        {semanticModelStatus && (
          <div className="ai-model-list">
            {semanticModelStatus.models.map((model) => (
              <p className="issue" key={model.id}>
                <strong>{model.name}</strong>（{formatBytes(model.sizeBytes)}）· {model.installed ? "已安裝" : "尚未下載"} — {model.description}
              </p>
            ))}
          </div>
        )}
      </section>
    )}
    {root && <>
      <section id="settings-session" tabIndex={-1}><div className="settings-section-heading"><h2>工作階段</h2><div><button type="button" onClick={() => onUpdateSession("save")}>儲存進度</button><button type="button" onClick={() => onUpdateSession(reviewSession?.pausedAt ? "resume" : "pause")}>{reviewSession?.pausedAt ? "繼續" : "暫停"}</button></div></div><p className="settings-note">{reviewSession ? `${reviewSession.reviewedCount} / ${reviewSession.totalCount} 已審${reviewSession.pausedAt ? " · 已暫停" : ""}` : "尚未建立工作階段"}</p><button type="button" onClick={onSnapshot}>建立目前決定快照</button><p className="settings-note">合併快照只補回較舊的決定，不會覆寫後來的變更。</p>{reviewSnapshots.slice(0, 3).map((snapshot) => <p className="issue" key={snapshot.id}>{snapshot.label} · {new Date(snapshot.createdAt * 1000).toLocaleString()} <button type="button" onClick={() => onMergeSnapshot(snapshot.id)}>合併快照</button></p>)}</section>
      <section id="settings-preview" tabIndex={-1}><h2>連拍與預覽</h2><label>連拍間隔 <output>{(burstGapMs / 1000).toFixed(1)} 秒</output><input type="range" min="500" max="5000" step="250" value={burstGapMs} onChange={(event) => setBurstGapMs(Number(event.target.value))} /></label><label>預覽模式<select value={previewProfile} onChange={(event) => setPreviewProfile(event.target.value as "speed" | "balanced" | "quality")}><option value="speed">速度優先</option><option value="balanced">平衡</option><option value="quality">品質優先</option></select></label><label>預先載入照片數<select value={preloadCount} onChange={(event) => setPreloadCount(Number(event.target.value))}>{[0, 6, 12, 24, 48].map((value) => <option key={value} value={value}>{value} 張</option>)}</select></label><label className="toggle"><input type="checkbox" checked={rawCacheOnly} onChange={(event) => setRawCacheOnly(event.target.checked)} /><span />RAW 僅使用已建立的預覽</label></section>
      <section id="settings-sync" tabIndex={-1}><div className="settings-section-heading"><h2>同步</h2><div>{syncStatus?.available ? <><button type="button" onClick={() => onRetrySync(false)}>重試等待中的同步</button><button type="button" onClick={() => onRetrySync(true)}>重新同步所有照片</button></> : <span className="settings-note">此平台未啟用原生標籤</span>}</div></div><p className="settings-note">{syncStatus?.available ? syncStatus.pending ? `${syncStatus.pending} 項等待 Finder 同步` : "沒有等待中的 Finder 同步" : "Windows 原生中繼資料保持停用，直到完成驗證。"}</p>{syncStatus?.issues.slice(0, 3).map((issue) => <p className="issue" key={issue.relativePath}>{issue.relativePath} · {issue.lastError ?? `已重試 ${issue.attempts} 次`}</p>)}</section>
      {migrationConflicts.length > 0 && <section id="settings-migration" tabIndex={-1}><h2>路徑變更</h2><p className="settings-note">這些已決定的照片在外部重新命名或移動後，出現多個相同候選。Cadris 不會自動覆寫，請選擇處理方式。</p>{migrationConflicts.map((conflict) => <div className="migration-conflict" key={conflict.oldPath}><div className="migration-conflict-paths"><span>原始：{conflict.oldPath}</span><span>既有決定：{conflict.decision === "keep" ? "保留" : conflict.decision === "reject" ? "淘汰" : "未審"}{conflict.rating ? ` · ${conflict.rating} 星` : ""}</span></div><div className="migration-conflict-actions">{conflict.candidatePaths.map((path) => <button type="button" key={path} onClick={() => onResolveMigration(conflict.oldPath, "apply", path)}>套用至 {path}</button>)}</div><div className="migration-conflict-actions"><button type="button" onClick={() => onResolveMigration(conflict.oldPath, "keep")}>保留舊記錄</button><button type="button" onClick={() => onResolveMigration(conflict.oldPath, "ignore")}>捨棄舊決定</button></div></div>)}</section>}
      <section id="settings-cache" tabIndex={-1}><div className="settings-section-heading"><h2>縮圖快取</h2><button type="button" disabled={!cacheStatus || cacheStatus.bytes === 0} onClick={onClearDerivedCache}>清除縮圖快取</button></div>{cacheStatus ? <><dl className="cache-metrics"><div><dt>縮圖快取佔用</dt><dd>{formatBytes(cacheStatus.bytes)}</dd><small>{cacheStatus.files} 個預覽</small></div><div><dt>可用空間</dt><dd>{formatBytes(cacheStatus.availableBytes)}</dd><small>目前圖庫所在磁碟</small></div></dl><p className="settings-note">清除只會移除可重新建立的縮圖快取，不會變更原始照片。</p></> : <p className="settings-note">讀取快取狀態中…</p>}<label>縮圖快取上限<select value={cacheStatus?.limitMb ?? 2048} onChange={(event) => onUpdateCacheLimit(Number(event.target.value))}>{[512, 1024, 2048, 4096, 8192].map((value) => <option key={value} value={value}>{value >= 1024 ? `${value / 1024} GB` : `${value} MB`}</option>)}</select></label>{cacheStatus?.failures.slice(0, 3).map((failure) => <p className="issue" key={failure.relativePath}>{failure.relativePath} · {failure.error}</p>)}</section>
      <section id="settings-delivery" tabIndex={-1}>
        <div className="settings-section-heading">
          <h2>交付、原地 XMP 與匯出</h2>
          <div>
            <button type="button" onClick={onOpenCopyPicks}>複製精選檔…</button>
            <button type="button" onClick={onSyncInplaceXmp}>寫入同目錄 .xmp</button>
            <button type="button" onClick={() => onExport("csv")}>CSV</button>
            <button type="button" onClick={() => onExport("json")}>JSON</button>
            <button type="button" onClick={() => onExport("xmp")}>另存 XMP</button>
          </div>
        </div>
        <p className="settings-note">
          「寫入同目錄 .xmp」會安全合併既有 Lightroom／Capture One 調色參數與關鍵字，絕不修改原始照片。
        </p>
        <label className="toggle">
          <input type="checkbox" checked={autoSyncXmp} onChange={(event) => setAutoSyncXmp(event.target.checked)} />
          <span />
          每次決定時自動同步同目錄 .xmp（預設關閉）
        </label>
      </section>
      <section id="settings-import" tabIndex={-1}>
        <div className="settings-section-heading">
          <h2>匯入既有決定</h2>
          <div>
            <button type="button" onClick={() => onImportDecisions("xmp")}>從同目錄 .xmp 匯入</button>
            <button type="button" onClick={() => onImportDecisions("finder")}>從 Finder 標籤匯入</button>
            <button type="button" onClick={() => onImportDecisions("json")}>從 JSON 匯入</button>
          </div>
        </div>
        <p className="settings-note">預設僅補齊目前「未審」的照片，不會覆蓋你在 Cadris 裡已做的決定。</p>
      </section>
    </>}
    <section id="settings-editor" tabIndex={-1}>
      <div className="settings-section-heading">
        <h2>外部修圖軟體</h2>
        <div>
          <button type="button" onClick={onChooseExternalEditor}>選擇應用程式</button>
          {externalEditorPath && <button type="button" onClick={onClearExternalEditor}>恢復系統預設</button>}
        </div>
      </div>
      <p className="settings-note">
        目前設定：{externalEditorPath || "系統預設應用程式"}（在圖庫或單張檢視按 ⌘E / Ctrl+E 開啟目前照片）
      </p>
    </section>
    <section id="settings-shortcuts" tabIndex={-1} className="shortcut-settings"><div className="settings-section-heading"><h2>快捷鍵</h2><button type="button" onClick={onRestoreShortcuts}>還原預設快捷鍵</button></div>{shortcutGroups.map((group) => <div className="shortcut-group" key={group.title}><h3>{group.title}</h3><div className="shortcut-list">{group.actions.map((item) => <div className="shortcut-row" key={item.action}><span>{item.label}</span><button type="button" className={editingShortcut === item.action ? "shortcut-capture active" : "shortcut-capture"} aria-pressed={editingShortcut === item.action} onClick={() => onStartShortcutEdit(item.action)}>{editingShortcut === item.action ? "按鍵…" : <kbd>{shortcutLabel(shortcuts[item.action])}</kbd>}</button></div>)}</div></div>)}{shortcutStatus && <p className="shortcut-status" role="status" aria-live="polite">{shortcutStatus}</p>}</section>
    {onCheckUpdate && (
      <section id="settings-version" tabIndex={-1}>
        <div className="settings-section-heading">
          <h2>版本與更新</h2>
          <div>
            <button type="button" disabled={checkingUpdate} onClick={onCheckUpdate}>
              {checkingUpdate ? "檢查中…" : "檢查更新"}
            </button>
            {updateInfo?.hasUpdate && onOpenReleasePage && (
              <button
                type="button"
                className="primary"
                onClick={() => onOpenReleasePage(updateInfo.releaseUrl)}
              >
                前往下載 v{updateInfo.latestVersion}
              </button>
            )}
          </div>
        </div>
        <p className="settings-note">
          目前版本：v{updateInfo?.currentVersion ?? "0.5.0"}。Cadris 預設完全離線，僅在點擊「檢查更新」時查詢 GitHub Releases。
        </p>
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
  </div></section>;
}
