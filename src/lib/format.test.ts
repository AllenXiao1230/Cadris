import { describe, expect, it } from "vitest";
import { bytes, captureDateKey, formatStorageBytes, optionId } from "./format";

describe("format utilities", () => {
  it("generates collision-free DOM option IDs for CJK relative paths", () => {
    const taipei = optionId("台北/照片1.JPG");
    const kaohsiung = optionId("高雄/照片1.JPG");
    expect(taipei).not.toBe(kaohsiung);
    expect(taipei).toMatch(/^photo-option-/);
    expect(optionId("台北/照片1.JPG")).toBe(taipei);
  });

  it("extracts YYYY-MM-DD consistently from both EXIF colon and ISO dates", () => {
    expect(captureDateKey("2026:09:09 12:34:56")).toBe("2026-09-09");
    expect(captureDateKey("2026-09-09T12:34:56Z")).toBe("2026-09-09");
    expect(captureDateKey("2026-09-09")).toBe("2026-09-09");
    expect(captureDateKey(undefined)).toBe("");
  });

  it("formats storage sizes with consistent binary units", () => {
    expect(bytes(2048)).toBe("2 KB");
    expect(bytes(2 * 1024 * 1024)).toBe("2.0 MB");
    expect(bytes(2 * 1024 * 1024 * 1024)).toBe("2.0 GB");
    expect(formatStorageBytes(128 * 1024 * 1024)).toBe("128 MB");
    expect(formatStorageBytes(240 * 1024 * 1024 * 1024)).toBe("240.0 GB");
    expect(formatStorageBytes(undefined)).toBe("無法讀取");
  });
});
