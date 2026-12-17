import { describe, expect, it } from "vitest";
import {
  FOLDER_MODE_OPTIONS,
  formatEta,
  formatOffsetSeconds,
  formatSpeed,
  normalizeIngestConfig,
  RENAME_MODE_OPTIONS,
  RENAME_TOKENS,
  VERIFY_MODE_OPTIONS,
} from "./ingestPresets";

describe("ingestPresets helpers", () => {
  it("exposes all 6 rename modes including prefixSeq", () => {
    const values = RENAME_MODE_OPTIONS.map((item) => item.value);
    expect(values).toEqual([
      "timestampSubsec",
      "timestampOrigNum",
      "timestampSeq",
      "prefixSeq",
      "original",
      "custom",
    ]);
    expect(RENAME_TOKENS.some((t) => t.token === "{prefix}")).toBe(true);
    expect(FOLDER_MODE_OPTIONS.some((f) => f.value === "mediaTypeSplit")).toBe(true);
    expect(VERIFY_MODE_OPTIONS[0].value).toBe("readBack");
  });

  it("formats signed clock offsets accurately", () => {
    expect(formatOffsetSeconds(0)).toBe("0 秒");
    expect(formatOffsetSeconds(65)).toBe("+1 分 5 秒");
    expect(formatOffsetSeconds(-3661)).toBe("-1 時 1 分 1 秒");
  });

  it("formats throughput speed and ETA cleanly", () => {
    expect(formatSpeed(0)).toBe("0 MB/s");
    expect(formatSpeed(150 * 1024 * 1024)).toBe("150 MB/s");
    expect(formatSpeed(12.5 * 1024 * 1024)).toBe("12.5 MB/s");
    expect(formatEta(null)).toBe("計算中");
    expect(formatEta(45)).toBe("45 秒");
    expect(formatEta(125)).toBe("2 分 5 秒");
  });
});

it("normalizes malformed persisted settings without enabling automatic ejection", () => {
  const config = normalizeIngestConfig({ primaryDestination: null, secondaryDestination: 42,
    autoEject: "false", verifyMode: "unknown", renameMode: null, seqDigits: 3.5, startSeq: 1e30 });
  expect(config).toMatchObject({ primaryDestination: "", secondaryDestination: "", autoEject: false,
    verifyMode: "readBack", renameMode: "timestampSubsec", seqDigits: 3, startSeq: 4294967295 });
  expect(normalizeIngestConfig({ verifyMode: "streamHash", autoEject: true }).autoEject).toBe(false);
});
