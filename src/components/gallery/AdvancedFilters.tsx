import { useMemo } from "react";
import { colorLabels, emptyAdvancedFilter } from "../../lib/constants";
import type { AdvancedFilter, ColorLabel, Photo } from "../../types/photo";
import { Icon } from "../common/Icon";

type Props = {
  value: AdvancedFilter;
  photos: Photo[];
  onChange: (value: AdvancedFilter) => void;
  onReset: () => void;
  onClose?: () => void;
  onSmartCollection: (value: string) => void;
};

const values = (photos: Photo[], key: "camera" | "lens" | "gpsPlace") => [...new Set(photos.map((photo) => photo[key]).filter((value): value is string => Boolean(value)))].sort();

export const activeFilterChips = (value: AdvancedFilter) => [
  value.camera && { key: "camera", label: `相機：${value.camera}` },
  value.lens && { key: "lens", label: `鏡頭：${value.lens}` },
  value.location && { key: "location", label: `地點：${value.location}` },
  value.focal && { key: "focal", label: `焦段：${value.focal}` },
  value.iso && { key: "iso", label: `ISO：${value.iso}` },
  value.aperture && { key: "aperture", label: `光圈：${value.aperture}` },
  value.dateFrom && { key: "dateFrom", label: `拍攝日自 ${value.dateFrom}` },
  value.dateTo && { key: "dateTo", label: `拍攝日至 ${value.dateTo}` },
  value.minRating && { key: "minRating", label: `至少 ${value.minRating} 星` },
  value.minSize && { key: "minSize", label: `最小 ${value.minSize} MB` },
  value.maxSize && { key: "maxSize", label: `最大 ${value.maxSize} MB` },
  value.burstOnly && { key: "burstOnly", label: "連拍" },
  value.pairedOnly && { key: "pairedOnly", label: "RAW 配對" },
  value.gpsOnly && { key: "gpsOnly", label: "含 GPS" },
  value.colorLabel !== "all" && { key: "colorLabel", label: `色標：${colorLabels[value.colorLabel]}` },
  value.preview !== "all" && { key: "preview", label: `預覽：${value.preview === "ready" ? "可用" : "失敗"}` },
  value.assistance !== "all" && {
    key: "assistance",
    label: `AI：${value.assistance === "best" ? "推薦最佳" : value.assistance === "blur" ? "模糊" : value.assistance === "blink" ? "疑似閉眼" : value.assistance === "exposure" ? "曝光異常" : "相似畫面"}`,
  },
].filter((chip): chip is { key: keyof AdvancedFilter; label: string } => Boolean(chip));

export function AdvancedFilters({ value, photos, onChange, onReset, onClose, onSmartCollection }: Props) {
  const update = <K extends keyof AdvancedFilter>(key: K, next: AdvancedFilter[K]) => onChange({ ...value, [key]: next });
  const activeChips = activeFilterChips(value);
  const clear = (key: keyof AdvancedFilter) => update(key, emptyAdvancedFilter[key]);
  const cameras = useMemo(() => values(photos, "camera"), [photos]);
  const lenses = useMemo(() => values(photos, "lens"), [photos]);
  const locations = useMemo(() => values(photos, "gpsPlace"), [photos]);
  return (
    <section id="advanced-filters" className="advanced-filters" aria-label="進階篩選">
      <div className="advanced-filter-heading">
        <strong>篩選條件</strong>
        <div className="advanced-filter-actions">
          {activeChips.length > 0 && <button type="button" onClick={onReset}>清除全部</button>}
          {onClose && (
            <button type="button" className="icon-button advanced-filter-close" onClick={onClose} aria-label="關閉進階篩選">
              <Icon name="close" />
            </button>
          )}
        </div>
      </div>
      {activeChips.length > 0 && (
        <div className="active-filter-chips" aria-label="作用中的篩選條件">
          {activeChips.map((chip) => (
            <button type="button" key={chip.key} onClick={() => clear(chip.key)} aria-label={`移除篩選：${chip.label}`}>
              {chip.label}<span aria-hidden="true">×</span>
            </button>
          ))}
        </div>
      )}
      <div className="advanced-filter-grid">
        <label>
          智慧集合
          <select defaultValue="" onChange={(event) => { onSmartCollection(event.target.value); event.currentTarget.value = ""; }}>
            <option value="">套用…</option>
            <option value="unreviewed">待審照片</option>
            <option value="keep">保留照片</option>
            <option value="reject">淘汰照片</option>
            <option value="burst">連拍</option>
            <option value="pair">RAW 配對</option>
            <option value="rated">已評等</option>
            <option value="ai-best">AI 推薦最佳</option>
            <option value="assistance">AI 疑似模糊</option>
            <option value="ai-blink">AI 疑似閉眼</option>
          </select>
        </label>
        <label>
          最低星等
          <select value={value.minRating} onChange={(event) => update("minRating", event.target.value)}>
            <option value="">不限</option>
            {[1, 2, 3, 4, 5].map((rating) => <option key={rating} value={rating}>{rating}★</option>)}
          </select>
        </label>
        <label>
          色彩標籤
          <select value={value.colorLabel} onChange={(event) => update("colorLabel", event.target.value as "all" | ColorLabel)}>
            <option value="all">全部</option>
            <option value="red">紅色</option>
            <option value="yellow">黃色</option>
            <option value="blue">藍色</option>
            <option value="purple">紫色</option>
            <option value="none">無色標</option>
          </select>
        </label>
        <label>
          AI 評估
          <select value={value.assistance} onChange={(event) => update("assistance", event.target.value as AdvancedFilter["assistance"])}>
            <option value="all">全部</option>
            <option value="best">推薦最佳</option>
            <option value="blur">模糊</option>
            <option value="blink">疑似閉眼</option>
            <option value="exposure">曝光異常</option>
            <option value="similar">相似畫面</option>
          </select>
        </label>
        <label>
          預覽狀態
          <select value={value.preview} onChange={(event) => update("preview", event.target.value as AdvancedFilter["preview"])}>
            <option value="all">全部</option>
            <option value="ready">可用</option>
            <option value="failed">失敗</option>
          </select>
        </label>
        <div className="advanced-filter-toggles">
          <label className="compact-toggle"><input type="checkbox" checked={value.burstOnly} onChange={(event) => update("burstOnly", event.target.checked)} />連拍</label>
          <label className="compact-toggle"><input type="checkbox" checked={value.pairedOnly} onChange={(event) => update("pairedOnly", event.target.checked)} />RAW 配對</label>
          <label className="compact-toggle"><input type="checkbox" checked={Boolean(value.gpsOnly)} onChange={(event) => update("gpsOnly", event.target.checked)} />含 GPS</label>
        </div>
      </div>
      <details className="advanced-filter-disclosure">
        <summary>拍攝資訊與檔案</summary>
        <div className="advanced-filter-grid">
          <label>相機<select value={value.camera} onChange={(event) => update("camera", event.target.value)}><option value="">全部</option>{cameras.map((camera) => <option key={camera}>{camera}</option>)}</select></label>
          <label>鏡頭<select value={value.lens} onChange={(event) => update("lens", event.target.value)}><option value="">全部</option>{lenses.map((lens) => <option key={lens}>{lens}</option>)}</select></label>
          <label>地點（離線 GPS）<select value={value.location ?? ""} onChange={(event) => update("location", event.target.value)}><option value="">全部</option>{locations.map((place) => <option key={place}>{place}</option>)}</select></label>
          <label>焦段<input value={value.focal} onChange={(event) => update("focal", event.target.value)} placeholder="例如 35" /></label>
          <label>光圈<input value={value.aperture} onChange={(event) => update("aperture", event.target.value)} placeholder="例如 F2" /></label>
          <label>ISO<input value={value.iso} onChange={(event) => update("iso", event.target.value)} placeholder="例如 800" /></label>
          <div className="filter-range" role="group" aria-label="拍攝日期範圍">
            <label>拍攝日期<input type="date" value={value.dateFrom} onChange={(event) => update("dateFrom", event.target.value)} /></label>
            <span>至</span>
            <input type="date" value={value.dateTo} onChange={(event) => update("dateTo", event.target.value)} aria-label="拍攝結束日期" />
          </div>
          <div className="filter-range" role="group" aria-label="檔案大小範圍">
            <label>大小 MB<input inputMode="decimal" value={value.minSize} onChange={(event) => update("minSize", event.target.value)} placeholder="最小" /></label>
            <span>至</span>
            <input inputMode="decimal" value={value.maxSize} onChange={(event) => update("maxSize", event.target.value)} placeholder="最大" aria-label="最大大小 MB" />
          </div>
        </div>
      </details>
    </section>
  );
}
