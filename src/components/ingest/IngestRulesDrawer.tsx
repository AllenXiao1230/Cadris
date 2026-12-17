import { useState } from "react";
import type { IngestModel } from "../../hooks/useIngest";
import type { ClockSyncCompareResult, IngestExtCase, IngestFolderMode, IngestRenameMode, IngestVerifyMode } from "../../types/ingest";
import {
  FOLDER_MODE_OPTIONS,
  formatOffsetSeconds,
  sequenceNumber,
  RENAME_MODE_OPTIONS,
  RENAME_TOKENS,
  VERIFY_MODE_OPTIONS,
} from "../../lib/ingestPresets";

export function IngestRulesDrawer({ model }: { model: IngestModel }) {
  const { config, sources, planSummary, presets, scanResult, running, cameraOffsets,
    setConfig: onChangeConfig, saveCurrentAsPreset: onSavePreset, applyPreset: onApplyPreset,
    deletePreset: onDeletePreset, setSourceOffset: onSetSourceOffset, setCameraOffset: onSetCameraOffset,
    compareReferenceShots: onCompareReferenceShots } = model;
  const [presetName, setPresetName] = useState("");
  const [showPresetForm, setShowPresetForm] = useState(false);
  const [clockSyncOpen, setClockSyncOpen] = useState(false);
  const [clockCompare, setClockCompare] = useState<ClockSyncCompareResult | null>(null);
  const activeModeMeta = RENAME_MODE_OPTIONS.find((item) => item.value === config.renameMode);
  const needsSeqControls =
    config.renameMode === "prefixSeq" ||
    config.renameMode === "timestampSeq" ||
    config.renameMode === "custom";
  const needsPrefixInput =
    config.renameMode === "prefixSeq" || config.renameMode === "custom";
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

  return <>
    <section className="ingest-panel">
      <div className="ingest-panel-head">
        <h2>工作流預設集</h2>
        <button
          type="button"
          className="ingest-mini-btn"
          aria-expanded={showPresetForm}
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
    {/* Multi-Camera / Per-Card Clock Sync */}
    <section className="ingest-panel">
      <div className="ingest-panel-head">
        <h2>多機時差校正（Clock Sync）</h2>
        <button
          type="button"
          className="ingest-mini-btn"
          aria-expanded={clockSyncOpen}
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

          {scanResult && scanResult.cameras.length > 0 && (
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
          )}
          {sources.length > 0 && (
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
          )}
        </div>
      )}
    </section>
    {/* Rename & Folder Engine */}
    <section className="ingest-panel">
      <div className="ingest-panel-head">
        <h2>拍攝時間重命名與資料夾整理</h2>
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
                min={1} max={0xffff_ffff}
                value={config.startSeq}
                onChange={(e) =>
                  onChangeConfig((prev) => ({
                    ...prev,
                    startSeq: sequenceNumber(Number(e.target.value)),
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
        <h2>完整性校驗、檔案類型與安全選項</h2>
      </div>
      <label className="modal-select-field">
        <span>校驗等級</span>
        <select
          value={config.verifyMode}
          onChange={(e) =>
            onChangeConfig((prev) => ({
              ...prev,
              verifyMode: e.target.value as IngestVerifyMode,
              autoEject: e.target.value === "readBack" && prev.autoEject,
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
            disabled={model.partial || config.verifyMode !== "readBack"}
            checked={!model.partial && config.verifyMode === "readBack" && config.autoEject}
            onChange={(e) =>
              onChangeConfig((prev) => ({ ...prev, autoEject: e.target.checked }))
            }
          />
          <span>全批回讀校驗通過後自動退卡</span>
        </label>
      </div>
    </section>
    {model.partial && <p className="backup-warning">部分備份已停用自動退卡。</p>}
  </>;
}
