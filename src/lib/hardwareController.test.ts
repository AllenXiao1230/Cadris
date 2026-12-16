import { describe, expect, it } from "vitest";
import {
  formatHardwareInputKey,
  HARDWARE_PRESETS,
  resolveHardwareAction,
} from "./hardwareController";

describe("hardwareController", () => {
  it("resolves gamepad and MIDI keys from bindings", () => {
    expect(resolveHardwareAction("gp:btn:0", HARDWARE_PRESETS["micro-handheld"])).toBe("keep");
    expect(resolveHardwareAction("gp:btn:5", HARDWARE_PRESETS["micro-handheld"])).toBe("toggle-af-overlay");
    expect(resolveHardwareAction("midi:ch1:cc:10:inc", { next: "midi:ch1:cc:10:inc" })).toBe("next");
    expect(resolveHardwareAction("gp:btn:99", HARDWARE_PRESETS["micro-handheld"])).toBeNull();
  });

  it("formats gamepad and MIDI keys into human-readable labels", () => {
    expect(formatHardwareInputKey("gp:btn:0")).toContain("A / ✕");
    expect(formatHardwareInputKey("midi:ch1:note:36")).toBe("MIDI Ch 1 Note 36");
    expect(formatHardwareInputKey("midi:ch2:cc:10:inc")).toBe("MIDI Ch 2 CC 10 順轉");
    expect(formatHardwareInputKey(undefined)).toBe("未綁定");
  });
});
