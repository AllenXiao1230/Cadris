import { useMemo, useState } from "react";
import { useDialogFocus } from "../../hooks/useDialogFocus";
import { bytes } from "../../lib/format";
import {
  FOLDER_MODE_OPTIONS,
  formatEta,
  formatOffsetSeconds,
  formatSpeed,
  RENAME_MODE_OPTIONS,
  RENAME_TOKENS,
  VERIFY_MODE_OPTIONS,
} from "../../lib/ingestPresets";
import type {
  ClockSyncCompareResult,
  IngestConfig,
  IngestExtCase,
  IngestFolderMode,
  IngestJobResult,
  IngestPlanSummary,
  IngestPreset,
  IngestProgressEvent,
  IngestRenameMode,
  IngestScanResult,
  IngestSourceInput,
  IngestVerifyMode,
  IngestVolume,
} from "../../types/ingest";
import { Icon } from "../common/Icon";

type IngestDialogProps = {
  open: boolean;
  volumes: IngestVolume[];
  loadingVolumes: boolean;
  sources: IngestSourceInput[];
  selectedSourceIds: string[];
  cameraOffsets: Record<string, number>;
  config: IngestConfig;
  presets: IngestPreset[];
  scanningSources: boolean;
  scanResult: IngestScanResult | null;
  planning: boolean;
  planSummary: IngestPlanSummary | null;
  planError: string | null;
  running: boolean;
  progress: IngestProgressEvent | null;
  lastResult: IngestJobResult | null;
  ejectedIds: string[];
  onRefreshVolumes: () => void;
  onToggleSource: (id: string) => void;
  onAddManualFolder: () => void;
  onRemoveManualSource: (id: string) => void;
  onSetSourceOffset: (sourceId: string, seconds: number) => void;
  onSetCameraOffset: (cameraKey: string, seconds: number) => void;
  onCompareReferenceShots: () => Promise<ClockSyncCompareResult | null>;
  onChangeConfig: (updater: (prev: IngestConfig) => IngestConfig) => void;
  onChooseDestination: (role: "primary" | "secondary") => void;
  onSavePreset: (name: string) => void;
  onApplyPreset: (id: string) => void;
  onDeletePreset: (id: string) => void;
  onStartIngest: () => void;
  onRetryFailed: () => void;
  onCancelIngest: () => void;
  onEjectCard: (sourceId: string) => void;
  onExportReport: (format: "mhl" | "markdown") => void;
  onOpenPrimaryLibrary: () => void;
  onClose: () => void;
};

function statusBadgeText(status: string): string {
  switch (status) {
    case "copy":
      return "備份";
    case "conflict-renamed":
      return "防碰撞改名";
    case "skip-ledger":
      return "已備份略過";
    case "skip-dual-slot":
      return "雙卡槽去重";
    default:
      return status;
  }
}

export function IngestDialog({
  open: isOpen,
  volumes,
  loadingVolumes,
  sources,
  selectedSourceIds,
  cameraOffsets,
  config,
  presets,
  scanningSources,
  scanResult,
  planning,
  planSummary,
  planError,
  running,
  progress,
  lastResult,
  ejectedIds,
  onRefreshVolumes,
  onToggleSource,
  onAddManualFolder,
  onRemoveManualSource,
  onSetSourceOffset,
  onSetCameraOffset,
  onCompareReferenceShots,
  onChangeConfig,
  onChooseDestination,
  onSavePreset,
  onApplyPreset,
  onDeletePreset,
  onStartIngest,
  onRetryFailed,
  onCancelIngest,
  onEjectCard,
  onExportReport,
  onOpenPrimaryLibrary,
  onClose,
}: IngestDialogProps) {
  const [presetName, setPresetName] = useState("");
  const [showPresetForm, setShowPresetForm] = useState(false);
  const [clockSyncOpen, setClockSyncOpen] = useState(false);
  const [clockCompare, setClockCompare] = useState<ClockSyncCompareResult | null>(null);
  const [viewMode, setViewMode] = useState<"setup" | "activity">("setup");

  const dialogRef = useDialogFocus(isOpen, onClose);

  const volumeById = useMemo(
    () => new Map(volumes.map((v) => [v.id, v])),
    [volumes],
  );
  const scanBySourceId = useMemo(
    () => new Map((scanResult?.sources ?? []).map((s) => [s.sourceId, s])),
    [scanResult],
  );

  if (!isOpen) return null;

  const showingActivity = running || (lastResult !== null && viewMode === "activity");
  const activeModeMeta = RENAME_MODE_OPTIONS.find((item) => item.value === config.renameMode);
  const needsSeqControls =
    config.renameMode === "prefixSeq" ||
    config.renameMode === "timestampSeq" ||
    config.renameMode === "custom";
  const needsPrefixInput =
    config.renameMode === "prefixSeq" || config.renameMode === "custom";
  const spaceBlocked = Boolean(planSummary?.spaces.some((s) => !s.sufficient));
  const canStart =
    !running &&
    !scanningSources &&
    !planning &&
    Boolean(planSummary) &&
    !spaceBlocked &&
    (planSummary?.toCopyCount ?? 0) > 0;

  async function handleCompareShots() {
    const res = await onCompareReferenceShots();
    if (res) {
      setClockCompare(res);
      setClockSyncOpen(true);
    }
  }

  function insertCustomToken(token: string) {
    onChangeConfig((prev) => ({
      ...prev,
      renameMode: "custom",
      customTemplate: `${prev.customTemplate}${token}`,
    }));
  }

  function handleStartClick() {
    setViewMode("activity");
    onStartIngest();
  }

  return (
    <div
      className="dialog-backdrop"
      role="presentation"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className="dialog-card ingest-dialog-card"
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby="ingest-dialog-title"
      >
        <div className="dialog-header">
          <div>
            <h2 id="ingest-dialog-title">多卡讀取備份與拍攝時間重命名</h2>
            <p className="dialog-subtitle">
              記憶卡全程唯讀；單次讀卡同步寫入主／副目的地，支援 RAW+JPG 同號配對、BLAKE3 回讀校驗與智慧去重。
            </p>
          </div>
          <div className="ingest-header-controls">
            {lastResult && !running && (
              <div className="analytics-scope-row" role="tablist" aria-label="備份檢視切換">
                <button
                  type="button"
                  role="tab"
                  aria-selected={!showingActivity}
                  className={!showingActivity ? "active" : ""}
                  onClick={() => setViewMode("setup")}
                >
                  規則與預覽
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={showingActivity}
                  className={showingActivity ? "active" : ""}
                  onClick={() => setViewMode("activity")}
                >
                  本次結果
                </button>
              </div>
            )}
            {running && (
              <button type="button" className="toolbar-action-button" onClick={onClose}>
                縮到背景繼續選片
              </button>
            )}
            <button
              type="button"
              className="icon-button"
              onClick={onClose}
              aria-label={running ? "縮到背景" : "關閉多卡備份視窗"}
              title={running ? "縮到背景繼續執行" : "關閉"}
            >
              <Icon name="close" />
            </button>
          </div>
        </div>

        <div className="ingest-workbench">
          {/* LEFT PANE: Cards, Presets & Multi-Camera Clock Sync */}
          <aside className="ingest-sidebar" aria-label="來源記憶卡與預設集">
            <section className="ingest-panel">
              <div className="ingest-panel-head">
                <h3>工作流預設集</h3>
                <button
                  type="button"
                  className="ingest-mini-btn"
                  disabled={running}
                  onClick={() => setShowPresetForm((v) => !v)}
                >
                  {showPresetForm ? "取消" : "+ 儲存目前設定"}
                </button>
              </div>
              {showPresetForm && (
                <div className="ingest-inline-form">
                  <input
                    type="text"
                    value={presetName}
                    onChange={(e) => setPresetName(e.target.value)}
                    placeholder="例如：婚禮雙機雙碟備份"
                    aria-label="預設集名稱"
                  />
                  <button
                    type="button"
                    className="ingest-mini-btn active"
                    disabled={!presetName.trim()}
                    onClick={() => {
                      onSavePreset(presetName);
                      setPresetName("");
                      setShowPresetForm(false);
                    }}
                  >
                    儲存
                  </button>
                </div>
              )}
              {presets.length > 0 ? (
                <div className="ingest-preset-chips">
                  {presets.map((preset) => (
                    <div key={preset.id} className="ingest-preset-chip">
                      <button
                        type="button"
                        disabled={running}
                        onClick={() => onApplyPreset(preset.id)}
                        title="套用此備份預設集"
                      >
                        {preset.name}
                      </button>
                      <button
                        type="button"
                        className="ingest-preset-del"
                        disabled={running}
                        aria-label={`刪除預設集 ${preset.name}`}
                        onClick={() => onDeletePreset(preset.id)}
                      >
                        ×
                      </button>
                    </div>
                  ))}
                </div>
              ) : (
                <p className="ingest-muted-note">尚未建立預設集；設定好目的地與命名規則後可一鍵保存。</p>
              )}
            </section>

            <section className="ingest-panel">
              <div className="ingest-panel-head">
                <h3>來源記憶卡（{selectedSourceIds.length} / {sources.length}）</h3>
                <div className="ingest-panel-actions">
                  <button
                    type="button"
                    className="ingest-mini-btn"
                    disabled={running || loadingVolumes}
                    onClick={onRefreshVolumes}
                  >
                    {loadingVolumes ? "偵測中…" : "重新偵測"}
                  </button>
                  <button
                    type="button"
                    className="ingest-mini-btn"
                    disabled={running}
                    onClick={onAddManualFolder}
                  >
                    + 加入資料夾
                  </button>
                </div>
              </div>

              {sources.length === 0 ? (
                <div className="ingest-empty-box">
                  <p>未偵測到外接記憶卡</p>
                  <small>插入 SD / CFexpress 記憶卡後按「重新偵測」，或點擊「+ 加入資料夾」手動選取來源。</small>
                </div>
              ) : (
                <ul className="ingest-source-list">
                  {sources.map((src) => {
                    const checked = selectedSourceIds.includes(src.id);
                    const vol = volumeById.get(src.id);
                    const summary = scanBySourceId.get(src.id);
                    const isManual = src.id.startsWith("manual:");
                    const isEjected = ejectedIds.includes(src.id);
                    return (
                      <li key={src.id} className={checked ? "ingest-source-card selected" : "ingest-source-card"}>
                        <label className="ingest-source-toggle">
                          <input
                            type="checkbox"
                            checked={checked}
                            disabled={running}
                            onChange={() => onToggleSource(src.id)}
                          />
                          <div className="ingest-source-meta">
                            <div className="ingest-source-title">
                              <strong>{src.label}</strong>
                              {vol?.hasDcim && <span className="ingest-tag">DCIM</span>}
                              {src.removable && <span className="ingest-tag">可退卡</span>}
                              {isEjected && <span className="ingest-tag ok">已退出</span>}
                            </div>
                            <span className="ingest-source-path" title={src.path}>{src.path}</span>
                            <div className="ingest-source-stats">
                              {summary ? (
                                <span>
                                  照片 {summary.photoCount}
                                  {summary.videoCount > 0 ? ` · 影片 ${summary.videoCount}` : ""}
                                  {summary.sidecarCount > 0 ? ` · 附屬 ${summary.sidecarCount}` : ""}
                                  {" · "}
                                  {bytes(summary.totalBytes)}
                                </span>
                              ) : vol ? (
                                <span>容量 {bytes(vol.totalBytes)}（可用 {bytes(vol.freeBytes)}）</span>
                              ) : (
                                <span>勾選以掃描</span>
                              )}
                              {src.offsetSeconds !== 0 && (
                                <span className="ingest-tag warn">時差 {formatOffsetSeconds(src.offsetSeconds)}</span>
                              )}
                            </div>
                          </div>
                        </label>
                        {isManual && !running && (
                          <button
                            type="button"
                            className="ingest-source-remove"
                            aria-label={`移除來源 ${src.label}`}
                            onClick={() => onRemoveManualSource(src.id)}
                          >
                            ×
                          </button>
                        )}
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>

            {/* Multi-Camera / Per-Card Clock Sync */}
            <section className="ingest-panel">
              <div className="ingest-panel-head">
                <h3>多機時差校正（Clock Sync）</h3>
                <button
                  type="button"
                  className="ingest-mini-btn"
                  disabled={running}
                  onClick={() => setClockSyncOpen((v) => !v)}
                >
                  {clockSyncOpen ? "收合" : "展開設定"}
                </button>
              </div>
              {!clockSyncOpen ? (
                <p className="ingest-muted-note">
                  雙機忘記對時？展開可依記憶卡／相機機身微調時間偏移，或挑兩張參考照自動計算（不修改原檔 EXIF）。
                </p>
              ) : (
                <div className="ingest-clock-box">
                  <button
                    type="button"
                    className="ingest-mini-btn full"
                    disabled={running}
                    onClick={() => void handleCompareShots()}
                  >
                    從 A / B 機參考照自動計算時差…
                  </button>
                  {clockCompare && (
                    <div className="ingest-compare-result">
                      <div>
                        <small>參考 A：{clockCompare.fileACaptured}</small>
                        <small>參考 B：{clockCompare.fileBCaptured}</small>
                        <strong>建議 B 機偏移：{formatOffsetSeconds(clockCompare.offsetSeconds)}</strong>
                      </div>
                      <div className="ingest-compare-apply">
                        {(scanResult?.cameras.length ? scanResult.cameras.map((c) => ({
                          key: `cam:${c.cameraKey}`,
                          label: `套用至 ${c.displayName}`,
                          apply: () => onSetCameraOffset(c.cameraKey, clockCompare.offsetSeconds),
                        })) : sources.map((s) => ({
                          key: `src:${s.id}`,
                          label: `套用至 ${s.label}`,
                          apply: () => onSetSourceOffset(s.id, clockCompare.offsetSeconds),
                        }))).map((target) => (
                          <button
                            key={target.key}
                            type="button"
                            className="ingest-mini-btn"
                            disabled={running}
                            onClick={target.apply}
                          >
                            {target.label}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {scanResult && scanResult.cameras.length > 0 ? (
                    <div className="ingest-offset-list">
                      <span className="ingest-sub-label">依偵測機身校正</span>
                      {scanResult.cameras.map((cam) => {
                        const val = cameraOffsets[cam.cameraKey] ?? 0;
                        return (
                          <div key={cam.cameraKey} className="ingest-offset-row">
                            <div className="ingest-offset-name">
                              <strong title={cam.displayName}>{cam.displayName}</strong>
                              <small>{cam.fileCount} 張 · 偏移 {formatOffsetSeconds(val)}</small>
                            </div>
                            <div className="ingest-offset-controls">
                              <button type="button" disabled={running} onClick={() => onSetCameraOffset(cam.cameraKey, val - 3600)}>-1時</button>
                              <button type="button" disabled={running} onClick={() => onSetCameraOffset(cam.cameraKey, val - 60)}>-1分</button>
                              <input
                                type="number"
                                value={val}
                                disabled={running}
                                aria-label={`${cam.displayName} 偏移秒數`}
                                onChange={(e) => onSetCameraOffset(cam.cameraKey, Number(e.target.value) || 0)}
                              />
                              <button type="button" disabled={running} onClick={() => onSetCameraOffset(cam.cameraKey, val + 60)}>+1分</button>
                              <button type="button" disabled={running} onClick={() => onSetCameraOffset(cam.cameraKey, val + 3600)}>+1時</button>
                              {val !== 0 && (
                                <button type="button" disabled={running} onClick={() => onSetCameraOffset(cam.cameraKey, 0)}>歸零</button>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  ) : (
                    sources.length > 0 && (
                      <div className="ingest-offset-list">
                        <span className="ingest-sub-label">依來源卡片校正</span>
                        {sources.map((src) => (
                          <div key={src.id} className="ingest-offset-row">
                            <div className="ingest-offset-name">
                              <strong>{src.label}</strong>
                              <small>偏移 {formatOffsetSeconds(src.offsetSeconds)}</small>
                            </div>
                            <div className="ingest-offset-controls">
                              <button type="button" disabled={running} onClick={() => onSetSourceOffset(src.id, src.offsetSeconds - 60)}>-1分</button>
                              <input
                                type="number"
                                value={src.offsetSeconds}
                                disabled={running}
                                aria-label={`${src.label} 偏移秒數`}
                                onChange={(e) => onSetSourceOffset(src.id, Number(e.target.value) || 0)}
                              />
                              <button type="button" disabled={running} onClick={() => onSetSourceOffset(src.id, src.offsetSeconds + 60)}>+1分</button>
                            </div>
                          </div>
                        ))}
                      </div>
                    )
                  )}
                </div>
              )}
            </section>
          </aside>

          {/* RIGHT PANE: Setup & Preview OR Live Execution & Completion Summary */}
          <main className="ingest-main">
            {showingActivity ? (
              <div className="ingest-activity-view">
                {running && progress && (
                  <section className="ingest-panel">
                    <div className="ingest-panel-head">
                      <h3>正在並行讀取備份…</h3>
                      <span className="ingest-live-rate">
                        {formatSpeed(progress.speedBps)} · 預估剩餘 {formatEta(progress.etaSeconds)}
                      </span>
                    </div>
                    <progress
                      className="ingest-main-progress"
                      value={progress.copiedBytes}
                      max={Math.max(1, progress.totalBytes)}
                      aria-label="整體備份進度"
                    />
                    <div className="ingest-progress-meta">
                      <span>已完成 {progress.processedFiles} / {progress.totalFiles} 檔</span>
                      <span>{bytes(progress.copiedBytes)} / {bytes(progress.totalBytes)}</span>
                    </div>

                    <div className="ingest-card-progress-grid">
                      {progress.cards.map((card) => (
                        <div key={card.sourceId} className="ingest-card-prog">
                          <div className="ingest-card-prog-head">
                            <strong>{card.label}</strong>
                            <span>{formatSpeed(card.speedBps)} · {card.phase === "verifying" ? "回讀校驗中" : card.phase === "done" ? "完成" : "讀取中"}</span>
                          </div>
                          <progress value={card.copiedBytes} max={Math.max(1, card.totalBytes)} />
                          <small>
                            完成 {card.completedFiles}/{card.totalFiles}
                            {card.skippedFiles > 0 ? ` · 略過 ${card.skippedFiles}` : ""}
                            {card.failedFiles > 0 ? ` · 失敗 ${card.failedFiles}` : ""}
                          </small>
                        </div>
                      ))}
                    </div>
                  </section>
                )}

                {!running && lastResult && (
                  <>
                    <div className="analytics-kpi-grid">
                      <div className="analytics-kpi">
                        <span>成功備份</span>
                        <strong>{lastResult.copiedFiles}</strong>
                        <small>總計 {lastResult.totalFiles} 待傳</small>
                      </div>
                      <div className="analytics-kpi">
                        <span>校驗通過</span>
                        <strong>{lastResult.verifiedFiles}</strong>
                        <small>平均 {formatSpeed(lastResult.averageSpeedBps)}</small>
                      </div>
                      <div className="analytics-kpi">
                        <span>去重略過</span>
                        <strong>{lastResult.skippedLedger + lastResult.skippedDualSlot}</strong>
                        <small>帳本 {lastResult.skippedLedger} · 雙卡槽 {lastResult.skippedDualSlot}</small>
                      </div>
                      <div className="analytics-kpi">
                        <span>失敗項目</span>
                        <strong className={lastResult.failedEntries.length > 0 ? "ingest-danger-text" : ""}>
                          {lastResult.failedEntries.length}
                        </strong>
                        <small>{lastResult.cancelled ? "任務已取消" : `耗時 ${(lastResult.elapsedMs / 1000).toFixed(1)} 秒`}</small>
                      </div>
                    </div>

                    <section className="ingest-panel">
                      <div className="ingest-panel-head">
                        <h3>各目的地結果</h3>
                      </div>
                      <div className="ingest-dest-results">
                        {lastResult.destinations.map((dest) => (
                          <div key={dest.role} className="ingest-dest-result-row">
                            <div>
                              <strong>{dest.role === "primary" ? "主目的地" : "副目的地"}</strong>
                              <span title={dest.path}>{dest.path}</span>
                            </div>
                            <small>
                              完成 {dest.completedFiles} · 校驗 {dest.verifiedFiles}
                              {dest.failedFiles > 0 ? ` · 失敗 ${dest.failedFiles}` : ""}
                            </small>
                          </div>
                        ))}
                      </div>
                    </section>

                    {lastResult.failedEntries.length > 0 && (
                      <section className="ingest-panel ingest-error-panel">
                        <div className="ingest-panel-head">
                          <h3>失敗清單（安全退卡已鎖定）</h3>
                          <button type="button" className="ingest-mini-btn active" onClick={onRetryFailed}>
                            僅補傳失敗目的地（{lastResult.failedEntries.length}）
                          </button>
                        </div>
                        <ul className="ingest-failure-list">
                          {lastResult.failedEntries.slice(0, 20).map((fail, i) => (
                            <li key={`${fail.destinationRole}-${fail.targetRelative}-${i}`}>
                              <strong>[{fail.destinationRole === "primary" ? "主碟" : "副碟"}] {fail.targetRelative}</strong>
                              <span>{fail.error}</span>
                            </li>
                          ))}
                        </ul>
                      </section>
                    )}

                    <section className="ingest-panel">
                      <div className="ingest-panel-head">
                        <h3>安全退出記憶卡與報表匯出</h3>
                      </div>
                      <div className="ingest-post-actions">
                        {sources
                          .filter((s) => s.removable && selectedSourceIds.includes(s.id))
                          .map((src) => {
                            const safe = lastResult.safeToEjectSources.includes(src.id);
                            const ejected = ejectedIds.includes(src.id);
                            return (
                              <button
                                key={src.id}
                                type="button"
                                className="ingest-mini-btn"
                                disabled={!safe || ejected}
                                onClick={() => onEjectCard(src.id)}
                                title={safe ? "所有目的地已通過校驗，可安全退卡" : "尚有未通過校驗項目或已取消，鎖定退卡"}
                              >
                                {ejected
                                  ? `✓ 已退出 ${src.label}`
                                  : safe
                                    ? `安全退出 ${src.label}`
                                    : `🔒 鎖定退卡 ${src.label}`}
                              </button>
                            );
                          })}
                        <button type="button" className="ingest-mini-btn" onClick={() => onExportReport("mhl")}>
                          匯出 ASC MHL 校驗清單
                        </button>
                        <button type="button" className="ingest-mini-btn" onClick={() => onExportReport("markdown")}>
                          匯出 Markdown 交接報告
                        </button>
                      </div>
                    </section>
                  </>
                )}
              </div>
            ) : (
              <div className="ingest-setup-view">
                {/* Destinations */}
                <section className="ingest-panel">
                  <div className="ingest-panel-head">
                    <h3>備份目的地（單次讀卡、雙向寫入）</h3>
                  </div>
                  <div className="ingest-dest-grid">
                    <div className="ingest-dest-field">
                      <span className="ingest-sub-label">主目的地（工作碟 · 必填）</span>
                      <div className="copy-destination-row">
                        <span className="copy-destination-path" title={config.primaryDestination || "尚未選擇主目的地"}>
                          {config.primaryDestination || "尚未選擇主目的地資料夾"}
                        </span>
                        <button type="button" onClick={() => onChooseDestination("primary")}>選擇…</button>
                      </div>
                      {planSummary?.spaces
                        .filter((s) => s.role === "primary")
                        .map((s) => (
                          <small key="p-space" className={s.sufficient ? "ingest-space-ok" : "ingest-danger-text"}>
                            {s.error
                              ? s.error
                              : `需寫入 ${bytes(s.requiredBytes)} ／ 可用 ${s.availableBytes !== null ? bytes(s.availableBytes) : "未知"}`}
                          </small>
                        ))}
                    </div>

                    <div className="ingest-dest-field">
                      <span className="ingest-sub-label">副目的地（異地備份 SSD / NAS · 選配）</span>
                      <div className="copy-destination-row">
                        <span className="copy-destination-path" title={config.secondaryDestination || "未啟用副備份目的地"}>
                          {config.secondaryDestination || "未啟用（僅備份至主目的地）"}
                        </span>
                        {config.secondaryDestination && (
                          <button
                            type="button"
                            onClick={() => onChangeConfig((prev) => ({ ...prev, secondaryDestination: "" }))}
                          >
                            清除
                          </button>
                        )}
                        <button type="button" onClick={() => onChooseDestination("secondary")}>選擇…</button>
                      </div>
                      {planSummary?.spaces
                        .filter((s) => s.role === "secondary")
                        .map((s) => (
                          <small key="s-space" className={s.sufficient ? "ingest-space-ok" : "ingest-danger-text"}>
                            {s.error
                              ? s.error
                              : `需寫入 ${bytes(s.requiredBytes)} ／ 可用 ${s.availableBytes !== null ? bytes(s.availableBytes) : "未知"}`}
                          </small>
                        ))}
                    </div>
                  </div>
                </section>

                {/* Rename & Folder Engine */}
                <section className="ingest-panel">
                  <div className="ingest-panel-head">
                    <h3>拍攝時間重命名與資料夾整理</h3>
                    <span className="ingest-tag">RAW + JPG + XMP 同號配對保護</span>
                  </div>

                  <div className="ingest-form-grid">
                    <label className="modal-select-field">
                      <span>重新命名模式</span>
                      <select
                        value={config.renameMode}
                        onChange={(e) =>
                          onChangeConfig((prev) => ({
                            ...prev,
                            renameMode: e.target.value as IngestRenameMode,
                          }))
                        }
                      >
                        {RENAME_MODE_OPTIONS.map((opt) => (
                          <option key={opt.value} value={opt.value}>
                            {opt.label}（{opt.example}）
                          </option>
                        ))}
                      </select>
                      {activeModeMeta && <small className="ingest-field-hint">{activeModeMeta.hint}</small>}
                    </label>

                    <label className="modal-select-field">
                      <span>子資料夾分類</span>
                      <select
                        value={config.folderMode}
                        onChange={(e) =>
                          onChangeConfig((prev) => ({
                            ...prev,
                            folderMode: e.target.value as IngestFolderMode,
                          }))
                        }
                      >
                        {FOLDER_MODE_OPTIONS.map((opt) => (
                          <option key={opt.value} value={opt.value}>
                            {opt.label}（{opt.example}）
                          </option>
                        ))}
                      </select>
                    </label>
                  </div>

                  <div className="ingest-form-row-3">
                    {needsPrefixInput && (
                      <label className="ingest-text-field">
                        <span>自定義檔頭 &#123;prefix&#125;</span>
                        <input
                          type="text"
                          value={config.prefix}
                          onChange={(e) => onChangeConfig((prev) => ({ ...prev, prefix: e.target.value }))}
                          placeholder="例如：TaipeiWedding"
                        />
                      </label>
                    )}

                    {(config.folderMode === "dateJob" ||
                      config.folderMode === "custom" ||
                      config.renameMode === "custom") && (
                      <label className="ingest-text-field">
                        <span>案名 / 活動代號 &#123;job&#125;</span>
                        <input
                          type="text"
                          value={config.jobName}
                          onChange={(e) => onChangeConfig((prev) => ({ ...prev, jobName: e.target.value }))}
                          placeholder="例如：2026_婚禮外拍"
                        />
                      </label>
                    )}

                    {needsSeqControls && (
                      <>
                        <label className="ingest-text-field">
                          <span>流水號位數</span>
                          <select
                            value={config.seqDigits}
                            onChange={(e) =>
                              onChangeConfig((prev) => ({ ...prev, seqDigits: Number(e.target.value) || 4 }))
                            }
                          >
                            <option value={3}>3 碼（001）</option>
                            <option value={4}>4 碼（0001）</option>
                            <option value={5}>5 碼（00001）</option>
                          </select>
                        </label>
                        <label className="ingest-text-field">
                          <span>起始編號{planSummary ? `（實際由 ${planSummary.effectiveStartSeq} 起）` : ""}</span>
                          <input
                            type="number"
                            min={1}
                            value={config.startSeq}
                            onChange={(e) =>
                              onChangeConfig((prev) => ({
                                ...prev,
                                startSeq: Math.max(1, Number(e.target.value) || 1),
                              }))
                            }
                          />
                        </label>
                      </>
                    )}

                    <label className="ingest-text-field">
                      <span>副檔名大小寫</span>
                      <select
                        value={config.extCase}
                        onChange={(e) =>
                          onChangeConfig((prev) => ({ ...prev, extCase: e.target.value as IngestExtCase }))
                        }
                      >
                        <option value="keep">保留原始大小寫</option>
                        <option value="lower">全部小寫（.arw / .jpg）</option>
                        <option value="upper">全部大寫（.ARW / .JPG）</option>
                      </select>
                    </label>
                  </div>

                  {config.renameMode === "custom" && (
                    <div className="ingest-custom-template">
                      <label className="ingest-text-field">
                        <span>自訂檔名樣板</span>
                        <input
                          type="text"
                          value={config.customTemplate}
                          onChange={(e) =>
                            onChangeConfig((prev) => ({ ...prev, customTemplate: e.target.value }))
                          }
                        />
                      </label>
                      <div className="ingest-token-row">
                        {RENAME_TOKENS.map((item) => (
                          <button
                            key={item.token}
                            type="button"
                            className="ingest-token-chip"
                            onClick={() => insertCustomToken(item.token)}
                            title={`插入 ${item.label}`}
                          >
                            {item.token} <small>{item.label}</small>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  {config.folderMode === "custom" && (
                    <label className="ingest-text-field">
                      <span>自訂子資料夾樣板（可用 / 分層，支援 &#123;ext_group&#125; 分流）</span>
                      <input
                        type="text"
                        value={config.customFolderTemplate}
                        onChange={(e) =>
                          onChangeConfig((prev) => ({ ...prev, customFolderTemplate: e.target.value }))
                        }
                      />
                    </label>
                  )}
                </section>

                {/* Safety, Verification & Media Toggles */}
                <section className="ingest-panel">
                  <div className="ingest-panel-head">
                    <h3>完整性校驗、檔案類型與安全選項</h3>
                  </div>
                  <label className="modal-select-field">
                    <span>校驗等級</span>
                    <select
                      value={config.verifyMode}
                      onChange={(e) =>
                        onChangeConfig((prev) => ({
                          ...prev,
                          verifyMode: e.target.value as IngestVerifyMode,
                        }))
                      }
                    >
                      {VERIFY_MODE_OPTIONS.map((opt) => (
                        <option key={opt.value} value={opt.value}>
                          {opt.label}
                        </option>
                      ))}
                    </select>
                    <small className="ingest-field-hint">
                      {VERIFY_MODE_OPTIONS.find((o) => o.value === config.verifyMode)?.detail}
                    </small>
                  </label>

                  <div className="ingest-toggle-grid">
                    <label className="ingest-check">
                      <input
                        type="checkbox"
                        checked={config.includeVideos}
                        onChange={(e) =>
                          onChangeConfig((prev) => ({ ...prev, includeVideos: e.target.checked }))
                        }
                      />
                      <span>一併備份影片（MP4 / MOV / MXF）</span>
                    </label>
                    <label className="ingest-check">
                      <input
                        type="checkbox"
                        checked={config.includeSidecars}
                        onChange={(e) =>
                          onChangeConfig((prev) => ({ ...prev, includeSidecars: e.target.checked }))
                        }
                      />
                      <span>一併備份附屬檔（XMP / WAV / SRT）</span>
                    </label>
                    <label className="ingest-check">
                      <input
                        type="checkbox"
                        checked={config.skipDuplicates}
                        onChange={(e) =>
                          onChangeConfig((prev) => ({ ...prev, skipDuplicates: e.target.checked }))
                        }
                      />
                      <span>智慧去重略過（增量續傳＋雙卡槽去重）</span>
                    </label>
                    {needsSeqControls && (
                      <label className="ingest-check">
                        <input
                          type="checkbox"
                          checked={config.continueSeqFromLedger}
                          onChange={(e) =>
                            onChangeConfig((prev) => ({
                              ...prev,
                              continueSeqFromLedger: e.target.checked,
                            }))
                          }
                        />
                        <span>增量備份時自動接續上次最大流水號</span>
                      </label>
                    )}
                    <label className="ingest-check">
                      <input
                        type="checkbox"
                        checked={config.hddSerialWrite}
                        onChange={(e) =>
                          onChangeConfig((prev) => ({ ...prev, hddSerialWrite: e.target.checked }))
                        }
                      />
                      <span>傳統機械硬碟模式（序列化寫入防降速）</span>
                    </label>
                    <label className="ingest-check">
                      <input
                        type="checkbox"
                        checked={config.autoEject}
                        onChange={(e) =>
                          onChangeConfig((prev) => ({ ...prev, autoEject: e.target.checked }))
                        }
                      />
                      <span>100% 校驗無誤後自動安全退出記憶卡</span>
                    </label>
                  </div>
                </section>

                {/* Live Dry-Run Rename Preview */}
                <section className="ingest-panel">
                  <div className="ingest-panel-head">
                    <h3>即時改名預覽（Dry-Run）</h3>
                    <div className="ingest-preview-badges">
                      {scanningSources && <span className="ingest-tag">掃描記憶卡中…</span>}
                      {planning && <span className="ingest-tag">計算預覽中…</span>}
                      {planSummary && (
                        <>
                          <span className="ingest-tag">待備份 {planSummary.toCopyCount} 檔（{bytes(planSummary.toCopyBytes)}）</span>
                          {planSummary.skippedLedgerCount > 0 && (
                            <span className="ingest-tag">已備份略過 {planSummary.skippedLedgerCount}</span>
                          )}
                          {planSummary.skippedDualSlotCount > 0 && (
                            <span className="ingest-tag">雙卡槽去重 {planSummary.skippedDualSlotCount}</span>
                          )}
                          {planSummary.warningCount > 0 && (
                            <span className="ingest-tag warn">健康警示 {planSummary.warningCount}</span>
                          )}
                        </>
                      )}
                    </div>
                  </div>

                  {planError && <p className="ingest-danger-text">{planError}</p>}

                  {planSummary && planSummary.warnings.length > 0 && (
                    <div className="ingest-warning-box">
                      <strong>偵測到 {planSummary.warningCount} 項拍攝時間或檔案健康提醒：</strong>
                      <ul>
                        {planSummary.warnings.slice(0, 4).map((warn, i) => (
                          <li key={i}>{warn}</li>
                        ))}
                      </ul>
                    </div>
                  )}

                  {planSummary && planSummary.previewItems.length > 0 ? (
                    <div className="ingest-preview-table-wrap">
                      <table className="ingest-preview-table">
                        <thead>
                          <tr>
                            <th>來源卡</th>
                            <th>原檔 → 新路徑</th>
                            <th>校正時間</th>
                            <th>狀態</th>
                          </tr>
                        </thead>
                        <tbody>
                          {planSummary.previewItems.slice(0, 60).map((item, idx) => (
                            <tr key={`${item.sourceId}-${item.sourceRelative}-${idx}`} className={item.status.startsWith("skip") ? "skipped" : ""}>
                              <td>{item.sourceLabel}</td>
                              <td>
                                <span className="ingest-path-old">{item.sourceRelative}</span>
                                <span className="ingest-path-arrow"> → </span>
                                <strong className="ingest-path-new">{item.targetRelative}</strong>
                              </td>
                              <td className="ingest-time-cell">{item.adjustedDisplay}</td>
                              <td>
                                <span className={`ingest-status-pill ${item.status}`}>
                                  {statusBadgeText(item.status)}
                                </span>
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                      {planSummary.previewItems.length > 60 && (
                        <small className="ingest-muted-note">
                          預覽顯示前 60 筆，完整本次規劃共 {planSummary.totalConsidered} 檔。
                        </small>
                      )}
                    </div>
                  ) : (
                    <p className="ingest-muted-note">
                      {!selectedSourceIds.length
                        ? "請先於左側勾選記憶卡或加入來源資料夾。"
                        : !config.primaryDestination.trim()
                          ? "請選擇「主目的地資料夾」以即時預覽拍攝時間重命名結果與磁碟空間檢查。"
                          : "目前篩選條件下沒有符合的媒體檔案。"}
                    </p>
                  )}
                </section>
              </div>
            )}
          </main>
        </div>

        <div className="dialog-actions ingest-footer">
          <div className="ingest-footer-status">
            {running
              ? "正在讀取備份中，可隨時點「縮到背景」繼續審片。"
              : lastResult && showingActivity
                ? `批次 ${lastResult.jobId} 已結束`
                : planSummary
                  ? `預計備份 ${planSummary.toCopyCount} 檔（${bytes(planSummary.toCopyBytes)}）至 ${config.secondaryDestination ? "主＋副雙目的地" : "主目的地"}`
                  : "記憶卡唯讀保護啟用中"}
          </div>
          <div className="ingest-footer-buttons">
            {running ? (
              <>
                <button type="button" onClick={onClose}>縮到背景</button>
                <button type="button" onClick={onCancelIngest}>安全取消</button>
              </>
            ) : showingActivity && lastResult ? (
              <>
                <button type="button" onClick={() => setViewMode("setup")}>規劃下一批</button>
                <button type="button" className="primary" onClick={onOpenPrimaryLibrary}>
                  開啟主目的地開始選片
                </button>
              </>
            ) : (
              <>
                <button type="button" onClick={onClose}>關閉</button>
                <button
                  type="button"
                  className="primary"
                  disabled={!canStart}
                  onClick={handleStartClick}
                >
                  {planSummary && planSummary.toCopyCount > 0
                    ? `開始多卡備份（${planSummary.toCopyCount} 檔 · ${bytes(planSummary.toCopyBytes)}）`
                    : "開始多卡備份"}
                </button>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
