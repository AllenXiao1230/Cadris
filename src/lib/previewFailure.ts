import { RAW_EXTENSIONS } from "./constants";

export function previewFailure(extension: string, error?: string, cacheOnly = false) {
  if (error?.includes("影像過大")) return { reason: "預覽超過大小上限", detail: "請改用較小的影像或內嵌預覽。" };
  if (error && /找不到|不存在|無法讀取影像資料/.test(error)) {
    return { reason: "無法讀取檔案", detail: "請確認檔案仍在圖庫中，並檢查磁碟連線和讀取權限。" };
  }
  if (error && /圖庫內|可管理/.test(error)) return { reason: "路徑不在圖庫內", detail: "請重新整理圖庫，確認檔案位置。" };
  if (error && /快取|無法寫入|無法建立縮圖/.test(error)) {
    return { reason: "無法寫入預覽", detail: "請檢查磁碟空間和圖庫的寫入權限。" };
  }
  if (error === "display") return { reason: "預覽讀取失敗", detail: "預覽可能損毀或已失效，請重新載入此張照片。" };
  if (error) return { reason: "預覽處理失敗", detail: "請重試，或至設定查看縮圖快取的失敗紀錄。" };
  if (cacheOnly) return { reason: "尚無完整尺寸快取", detail: "已啟用僅讀快取。可單獨建立這張預覽，其他照片的設定不變。" };
  const format = RAW_EXTENSIONS.has(extension) ? "RAW" : extension;
  return { reason: `${format} 解碼失敗`, detail: "找不到可用的預覽，請確認檔案完整且系統支援此格式。" };
}

// Keep the opaque token intact, bypassing a stale HTTP cache entry on retry.
export function refreshedUrl(source: string) {
  if (!/^(cadris-photo:|https?:\/\/cadris-photo\.localhost\/)/.test(source)) return source;
  return `${source.split("?")[0]}?retry=${Date.now()}`;
}
