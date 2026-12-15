import { describe, expect, it } from "vitest";
import { previewFailure, refreshedUrl } from "./previewFailure";

describe("preview failures", () => {
  it("distinguishes missing files, storage, size, missing cache, and decode errors", () => {
    expect(previewFailure("RAF", "找不到目前圖庫中的影像", true).reason).toBe("無法讀取檔案");
    expect(previewFailure("JPG", "無法完成縮圖快取：存取遭拒").reason).toBe("無法寫入預覽");
    expect(previewFailure("PNG", "影像過大，無法載入預覽").reason).toContain("上限");
    expect(previewFailure("DNG", undefined, true).reason).toContain("快取");
    expect(previewFailure("CR3").reason).toBe("RAW 解碼失敗");
    expect(previewFailure("HEIC").reason).toBe("HEIC 解碼失敗");
    expect(previewFailure("JPG", "display").reason).toBe("預覽讀取失敗");
  });

  it("bypasses stale protocol responses without changing tokens or data URLs", () => {
    for (const prefix of ["cadris-photo://localhost/", "http://cadris-photo.localhost/"]) {
      const url = refreshedUrl(prefix + "opaque-token?retry=old");
      expect(url.startsWith(prefix + "opaque-token?retry=")).toBe(true);
      expect(url).not.toContain("old");
    }
    expect(refreshedUrl("data:image/png;base64,abc")).toBe("data:image/png;base64,abc");
  });
});
