import { moveTabFocus } from "../../lib/radioKeys";
import { useMemo, useState } from "react";
import { useDialogFocus } from "../../hooks/useDialogFocus";
import {
  DEFAULT_AUTO_TAG_VOCABULARY,
  expandCodeReplacements,
  parseCodeReplacementTable,
} from "../../lib/codeReplacement";
import { GLASS_DIALOG_OPTICS } from "../../lib/glassOptics";
import { tauriApi } from "../../lib/tauriApi";
import type { IptcTemplate, Photo, PhotoIptc, SemanticTagSuggestion } from "../../types/photo";
import { GlassLayer } from "../liquid-glass/glass-layer";

type IptcDialogProps = {
  open: boolean;
  root: string | null;
  targetPhotos: Photo[];
  templates: IptcTemplate[];
  onSaveTemplates: (templates: IptcTemplate[]) => void;
  codeReplacementRaw: string;
  onChangeCodeReplacementRaw: (raw: string) => void;
  codeReplacementDelimiter: string;
  onChangeCodeReplacementDelimiter: (delimiter: string) => void;
  autoTagVocabulary: string[];
  onChangeAutoTagVocabulary: (vocab: string[]) => void;
  includeNamedPeopleInXmp: boolean;
  onChangeIncludeNamedPeopleInXmp: (value: boolean) => void;
  semanticReady: boolean;
  onApplyIptcBatch: (params: {
    relativePaths: string[];
    iptc: PhotoIptc;
    keywords: string[];
    keywordMode: "add" | "replace" | "keep";
    includeNamedPeople: boolean;
  }) => Promise<void>;
  onApplyAutoTags: (suggestions: SemanticTagSuggestion[]) => Promise<void>;
  onSyncXmp: (includeNamedPeople: boolean) => Promise<void>;
  showToast: (message: string) => void;
  onClose: () => void;
};

type IptcTab = "template" | "code-replacement" | "auto-tag";

export function IptcDialog({
  open,
  root,
  targetPhotos,
  templates,
  onSaveTemplates,
  codeReplacementRaw,
  onChangeCodeReplacementRaw,
  codeReplacementDelimiter,
  onChangeCodeReplacementDelimiter,
  autoTagVocabulary,
  onChangeAutoTagVocabulary,
  includeNamedPeopleInXmp,
  onChangeIncludeNamedPeopleInXmp,
  semanticReady,
  onApplyIptcBatch,
  onApplyAutoTags,
  onSyncXmp,
  showToast,
  onClose,
}: IptcDialogProps) {
  const dialogRef = useDialogFocus(open, onClose);
  const [tab, setTab] = useState<IptcTab>("template");

  // Template / batch form state
  const [templateName, setTemplateName] = useState("");
  const [creator, setCreator] = useState("");
  const [copyright, setCopyright] = useState("");
  const [city, setCity] = useState("");
  const [country, setCountry] = useState("");
  const [keywordsText, setKeywordsText] = useState("");
  const [keywordMode, setKeywordMode] = useState<"add" | "replace" | "keep">("add");
  const [applying, setApplying] = useState(false);

  // Code replacement preview
  const [sampleInput, setSampleInput] = useState("");

  // Auto-tag state
  const [vocabText, setVocabText] = useState(() => autoTagVocabulary.join(", "));
  const [tagThreshold, setTagThreshold] = useState(0.09);
  const [maxTags, setMaxTags] = useState(5);
  const [runningAutoTag, setRunningAutoTag] = useState(false);
  const [suggestions, setSuggestions] = useState<SemanticTagSuggestion[]>([]);
  const [selectedSuggestionPaths, setSelectedSuggestionPaths] = useState<Set<string>>(new Set());

  const replacementTable = useMemo(
    () => parseCodeReplacementTable(codeReplacementRaw),
    [codeReplacementRaw],
  );
  const replacementCount = Object.keys(replacementTable).length;
  const samplePreview = useMemo(
    () => expandCodeReplacements(sampleInput, replacementTable, codeReplacementDelimiter),
    [codeReplacementDelimiter, replacementTable, sampleInput],
  );

  if (!open) return null;

  const parseKeywordList = (raw: string): string[] => {
    const expanded = expandCodeReplacements(raw, replacementTable, codeReplacementDelimiter).text;
    return expanded
      .split(/[,，\n]+/)
      .map((item) => item.trim())
      .filter(Boolean);
  };

  const handleLoadTemplate = (tpl: IptcTemplate) => {
    setTemplateName(tpl.name);
    setCreator(tpl.creator ?? "");
    setCopyright(tpl.copyright ?? "");
    setCity(tpl.city ?? "");
    setCountry(tpl.country ?? "");
    setKeywordsText(tpl.keywords.join(", "));
  };

  const handleSaveTemplate = () => {
    const name = templateName.trim();
    if (!name) {
      showToast("請先輸入範本名稱");
      return;
    }
    const nextTpl: IptcTemplate = {
      id: `tpl-${Date.now()}`,
      name,
      creator: creator.trim() || undefined,
      copyright: copyright.trim() || undefined,
      city: city.trim() || undefined,
      country: country.trim() || undefined,
      keywords: parseKeywordList(keywordsText),
    };
    const filtered = templates.filter((t) => t.name !== name);
    onSaveTemplates([nextTpl, ...filtered].slice(0, 40));
    showToast(`已儲存 IPTC 範本「${name}」`);
  };

  const handleApplyBatch = async () => {
    if (!root || targetPhotos.length === 0 || applying) return;
    setApplying(true);
    try {
      const expandField = (val: string) => {
        const out = expandCodeReplacements(val, replacementTable, codeReplacementDelimiter).text.trim();
        return out || undefined;
      };
      await onApplyIptcBatch({
        relativePaths: targetPhotos.map((p) => p.relativePath),
        iptc: {
          creator: expandField(creator),
          copyright: expandField(copyright),
          city: expandField(city),
          country: expandField(country),
        },
        keywords: parseKeywordList(keywordsText),
        keywordMode,
        includeNamedPeople: includeNamedPeopleInXmp,
      });
    } finally {
      setApplying(false);
    }
  };

  const handleImportReplacementFile = async (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    if (!file) return;
    if (file.size > 2 * 1024 * 1024) {
      showToast("Code Replacement 檔案不可超過 2 MB");
      return;
    }
    const text = await file.text();
    onChangeCodeReplacementRaw(text);
    const parsedCount = Object.keys(parseCodeReplacementTable(text)).length;
    showToast(`已匯入 ${parsedCount} 條 Code Replacement 對照規則`);
  };

  const handleRunAutoTag = async () => {
    if (!root || targetPhotos.length === 0 || runningAutoTag) return;
    const vocab = vocabText
      .split(/[,，\n]+/)
      .map((item) => item.trim())
      .filter(Boolean);
    if (vocab.length === 0) {
      showToast("請至少輸入一個分類詞彙");
      return;
    }
    onChangeAutoTagVocabulary(vocab);
    setRunningAutoTag(true);
    try {
      const result = await tauriApi.suggestSemanticTags({
        root,
        relativePaths: targetPhotos.map((p) => p.relativePath),
        vocabulary: vocab,
        threshold: tagThreshold,
        maxTags,
      });
      setSuggestions(result);
      setSelectedSuggestionPaths(new Set(result.map((entry) => entry.relativePath)));
      if (result.length === 0) {
        showToast("沒有照片達到目前門檻，請先建立 SigLIP 2 語意索引或調低門檻");
      }
    } catch (error) {
      showToast(`離線自動標籤失敗：${String(error)}`);
    } finally {
      setRunningAutoTag(false);
    }
  };

  const handleConfirmAutoTags = async () => {
    const chosen = suggestions.filter((s) => selectedSuggestionPaths.has(s.relativePath));
    if (chosen.length === 0) return;
    setApplying(true);
    try {
      await onApplyAutoTags(chosen);
      setSuggestions([]);
      setSelectedSuggestionPaths(new Set());
    } finally {
      setApplying(false);
    }
  };

  return (
    <div className="modal-backdrop" role="presentation" onMouseDown={onClose}>
      <div
        ref={dialogRef}
        data-glass-host=""
        className="modal-dialog iptc-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="iptc-dialog-title"
        tabIndex={-1}
        onMouseDown={(event) => event.stopPropagation()}
      >
        <GlassLayer optics={GLASS_DIALOG_OPTICS} />
        <div className="modal-header">
          <div>
            <h2 id="iptc-dialog-title">IPTC 關鍵字、速記代換與自動標籤</h2>
            <p className="modal-subtitle">
              目前套用目標：{targetPhotos.length} 張照片（完整保留 Lightroom／Capture One 調色參數）
            </p>
          </div>
          <button type="button" className="secondary" onClick={onClose}>
            關閉
          </button>
        </div>

        <div className="iptc-tabs" role="tablist" onKeyDown={moveTabFocus}>
          <button
            type="button"
            role="tab"
            id="iptc-template" aria-controls="iptc-panel"
            tabIndex={tab === "template" ? 0 : -1}
            aria-selected={tab === "template"}
            className={tab === "template" ? "active" : ""}
            onClick={() => setTab("template")}
          >
            批次關鍵字與範本
          </button>
          <button
            type="button"
            role="tab"
            id="iptc-code-replacement" aria-controls="iptc-panel"
            tabIndex={tab === "code-replacement" ? 0 : -1}
            aria-selected={tab === "code-replacement"}
            className={tab === "code-replacement" ? "active" : ""}
            onClick={() => setTab("code-replacement")}
          >
            Code Replacement（{replacementCount}）
          </button>
          <button
            type="button"
            role="tab"
            id="iptc-auto-tag" aria-controls="iptc-panel"
            tabIndex={tab === "auto-tag" ? 0 : -1}
            aria-selected={tab === "auto-tag"}
            className={tab === "auto-tag" ? "active" : ""}
            onClick={() => setTab("auto-tag")}
          >
            SigLIP 2 自動標籤
          </button>
        </div>

        <div className="modal-body iptc-dialog-body" role="tabpanel" id="iptc-panel" aria-labelledby={"iptc-" + tab}>
          {tab === "template" && (
            <div className="iptc-section">
              {templates.length > 0 && (
                <div className="iptc-template-strip">
                  {templates.map((tpl) => (
                    <div key={tpl.id} className="iptc-template-chip">
                      <button type="button" onClick={() => handleLoadTemplate(tpl)}>
                        {tpl.name}
                      </button>
                      <button
                        type="button"
                        className="chip-remove"
                        aria-label={`刪除範本 ${tpl.name}`}
                        onClick={() => onSaveTemplates(templates.filter((t) => t.id !== tpl.id))}
                      >
                        ×
                      </button>
                    </div>
                  ))}
                </div>
              )}

              <div className="iptc-form-grid">
                <label>
                  <span>攝影師（dc:creator）</span>
                  <input
                    type="text"
                    value={creator}
                    onChange={(e) => setCreator(e.target.value)}
                    placeholder="例如：Alex Studio（支援 \代碼\ 展開）"
                  />
                </label>
                <label>
                  <span>版權宣告（dc:rights）</span>
                  <input
                    type="text"
                    value={copyright}
                    onChange={(e) => setCopyright(e.target.value)}
                    placeholder="例如：© 2026 Alex Studio"
                  />
                </label>
                <label>
                  <span>城市（photoshop:City）</span>
                  <input
                    type="text"
                    value={city}
                    onChange={(e) => setCity(e.target.value)}
                    placeholder="例如：Taipei"
                  />
                </label>
                <label>
                  <span>國家（photoshop:Country）</span>
                  <input
                    type="text"
                    value={country}
                    onChange={(e) => setCountry(e.target.value)}
                    placeholder="例如：Taiwan"
                  />
                </label>
              </div>

              <label className="iptc-field-block">
                <span>關鍵字（以逗號分隔，支援階層 `活動|婚禮` 與 `\代碼\` 展開）</span>
                <textarea
                  rows={2}
                  value={keywordsText}
                  onChange={(e) => setKeywordsText(e.target.value)}
                  placeholder="人像, 活動|婚禮, 逆光"
                />
              </label>

              <div className="iptc-inline-options">
                <label className="iptc-radio-row">
                  <span>關鍵字套用方式：</span>
                  <select
                    value={keywordMode}
                    onChange={(e) => setKeywordMode(e.target.value as "add" | "replace" | "keep")}
                  >
                    <option value="add">附加至既有關鍵字</option>
                    <option value="replace">覆蓋既有關鍵字</option>
                    <option value="keep">不改動關鍵字（僅更新 IPTC）</option>
                  </select>
                </label>
                <label className="iptc-checkbox-row">
                  <input
                    type="checkbox"
                    checked={includeNamedPeopleInXmp}
                    onChange={(e) => onChangeIncludeNamedPeopleInXmp(e.target.checked)}
                  />
                  <span>同步時自動將已命名的人物名稱（如「新娘」）寫入關鍵字／XMP</span>
                </label>
              </div>

              <div className="iptc-save-template-row">
                <input
                  type="text"
                  value={templateName}
                  onChange={(e) => setTemplateName(e.target.value)}
                  placeholder="輸入範本名稱以重複使用…"
                />
                <button type="button" className="secondary" onClick={handleSaveTemplate}>
                  儲存為範本
                </button>
              </div>

              <div className="modal-actions">
                <button
                  type="button"
                  className="secondary"
                  disabled={!root}
                  onClick={() => void onSyncXmp(includeNamedPeopleInXmp)}
                >
                  立即原地合併寫入 .xmp
                </button>
                <button
                  type="button"
                  className="primary"
                  disabled={!root || targetPhotos.length === 0 || applying}
                  onClick={() => void handleApplyBatch()}
                >
                  {applying ? "套用中…" : `套用至 ${targetPhotos.length} 張照片`}
                </button>
              </div>
            </div>
          )}

          {tab === "code-replacement" && (
            <div className="iptc-section">
              <div className="iptc-cr-toolbar">
                <label className="iptc-cr-delim">
                  <span>觸發符號：</span>
                  <input
                    type="text"
                    maxLength={1}
                    value={codeReplacementDelimiter}
                    onChange={(e) => {
                      const val = e.target.value.slice(0, 1);
                      if (val) onChangeCodeReplacementDelimiter(val);
                    }}
                  />
                </label>
                <label className="secondary iptc-file-upload-btn">
                  匯入 .txt 對照表（Tab 分隔）
                  <input type="file" accept=".txt,text/plain" onChange={handleImportReplacementFile} />
                </label>
                <button
                  type="button"
                  className="secondary"
                  onClick={() =>
                    onChangeCodeReplacementRaw(
                      "# 格式：代碼[Tab]展開文字\nbr\t新娘林小姐\ngr\t新郎陳先生\n23\tMichael Jordan",
                    )
                  }
                >
                  載入範例
                </button>
              </div>

              <label className="iptc-field-block">
                <span>對照表內容（每行一筆，使用 Tab 鍵分隔代碼與展開文字）</span>
                <textarea
                  rows={7}
                  value={codeReplacementRaw}
                  onChange={(e) => onChangeCodeReplacementRaw(e.target.value)}
                  placeholder={"br\t新娘林小姐\ngr\t新郎陳先生"}
                />
              </label>

              <label className="iptc-field-block">
                <span>即時測試輸入（於單張備註與關鍵字輸入框皆適用）</span>
                <input
                  type="text"
                  value={sampleInput}
                  onChange={(e) => setSampleInput(e.target.value)}
                  placeholder={`輸入 ${codeReplacementDelimiter}br${codeReplacementDelimiter} 測試展開…`}
                />
                {sampleInput && (
                  <p className="iptc-cr-preview">
                    展開結果：{samplePreview.text}
                  </p>
                )}
              </label>
            </div>
          )}

          {tab === "auto-tag" && (
            <div className="iptc-section">
              {!semanticReady && (
                <p className="iptc-warning">
                  尚未安裝 SigLIP 2 語意模型或尚未建立索引；請先至「設定 → 離線多語語意搜尋」下載並索引圖庫。
                </p>
              )}
              <label className="iptc-field-block">
                <span>候選標籤詞表（以逗號分隔，支援繁簡中文／日文／英文，上限 128 詞）</span>
                <textarea
                  rows={4}
                  value={vocabText}
                  onChange={(e) => setVocabText(e.target.value)}
                />
              </label>
              <div className="iptc-autotag-controls">
                <label>
                  <span>相似度門檻：{Math.round(tagThreshold * 100)}%</span>
                  <input
                    type="range"
                    min={0.05}
                    max={0.25}
                    step={0.01}
                    value={tagThreshold}
                    onChange={(e) => setTagThreshold(Number(e.target.value))}
                  />
                </label>
                <label>
                  <span>每張上限：{maxTags} 詞</span>
                  <input
                    type="number"
                    min={1}
                    max={12}
                    value={maxTags}
                    onChange={(e) => setMaxTags(Math.max(1, Math.min(12, Number(e.target.value) || 5)))}
                  />
                </label>
                <button
                  type="button"
                  className="secondary"
                  onClick={() => setVocabText(DEFAULT_AUTO_TAG_VOCABULARY.join(", "))}
                >
                  重設預設詞表
                </button>
                <button
                  type="button"
                  className="primary"
                  disabled={!root || targetPhotos.length === 0 || runningAutoTag}
                  onClick={() => void handleRunAutoTag()}
                >
                  {runningAutoTag ? "分析詞表中…" : `預覽建議標籤（${targetPhotos.length} 張）`}
                </button>
              </div>

              {suggestions.length > 0 && (
                <div className="iptc-suggestions-list">
                  <div className="iptc-suggestions-header">
                    <span>
                      已為 {suggestions.length} 張照片找到建議標籤（已勾選 {selectedSuggestionPaths.size} 張）
                    </span>
                    <button
                      type="button"
                      className="primary"
                      disabled={selectedSuggestionPaths.size === 0 || applying}
                      onClick={() => void handleConfirmAutoTags()}
                    >
                      {applying ? "寫入中…" : "確認附加至關鍵字"}
                    </button>
                  </div>
                  <ul>
                    {suggestions.slice(0, 40).map((item) => {
                      const checked = selectedSuggestionPaths.has(item.relativePath);
                      return (
                        <li key={item.relativePath}>
                          <label>
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={() => {
                                setSelectedSuggestionPaths((prev) => {
                                  const next = new Set(prev);
                                  if (next.has(item.relativePath)) next.delete(item.relativePath);
                                  else next.add(item.relativePath);
                                  return next;
                                });
                              }}
                            />
                            <span className="suggestion-path">{item.relativePath}</span>
                            <span className="suggestion-tags">{item.tags.join(" · ")}</span>
                          </label>
                        </li>
                      );
                    })}
                  </ul>
                </div>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
