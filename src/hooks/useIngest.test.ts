// @vitest-environment jsdom
import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { tauriApi } from "../lib/tauriApi";
import { useIngest } from "./useIngest";

vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  localStorage.clear();
});

it("rejects stale previews, pauses scans on results and prevents ejection after a card swap", async () => {
  vi.useFakeTimers();
  const card = { id: "a", path: "/a", name: "a", removable: true, hasDcim: true, totalBytes: 10, freeBytes: 0 };
  vi.spyOn(tauriApi, "listIngestVolumes").mockResolvedValue([card]);
  const scan = vi.spyOn(tauriApi, "scanIngestSources").mockResolvedValue({
    scanId: "scan", files: [{ sourceId: "a", relativePath: "one.jpg", fileName: "one.jpg", extension: "jpg",
      mediaKind: "photo", isRaw: false, capturedDisplay: "2026-12-17 12:00:00", capturedDate: "2026-12-17",
      size: 10, modifiedAt: 0, cameraKey: "cam", pairKey: "one" }], availableDates: [], sources: [], cameras: [], totalFiles: 1, totalBytes: 10, warnings: [],
  });
  type Summary = Awaited<ReturnType<typeof tauriApi.previewIngestPlan>>;
  const summary = (planId: string) => ({ planId, spaces: [], toCopyCount: 1, totalConsidered: 1 } as Summary);
  let finish!: (value: Summary) => void;
  vi.spyOn(tauriApi, "previewIngestPlan").mockResolvedValueOnce(summary("first"))
    .mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }))
    .mockResolvedValueOnce(summary("latest"));
  const start = vi.spyOn(tauriApi, "startIngestJob").mockRejectedValue("unexpected start");
  const { result } = renderHook(() => useIngest({
    active: true, notify: vi.fn(), onEnterCullWorkspace: vi.fn(), onOpenLibraryFolder: async () => {},
  }));
  const change = (primaryDestination: string) => act(async () => {
    result.current.setConfig(prev => ({ ...prev, primaryDestination }));
  });
  const tick = () => act(async () => { await vi.advanceTimersByTimeAsync(181); });
  await change("/first");
  await tick();
  expect(result.current.planSummary?.planId).toBe("first");
  await change("/obsolete");
  expect(result.current.planSummary).toBeNull();
  await act(() => result.current.startIngest());
  expect(start).not.toHaveBeenCalled();
  await tick();
  await change("/latest");
  await tick();
  await act(async () => finish(summary("obsolete")));
  expect(result.current.planSummary?.planId).toBe("latest");
  const before = scan.mock.calls.length;
  start.mockResolvedValueOnce({
    jobId: "job", primaryDestination: "/latest", secondaryDestination: null,
    totalFiles: 1, copiedFiles: 1, verifiedFiles: 1, skippedLedger: 0, skippedDualSlot: 0,
    failedEntries: [], warnings: [], verifyMode: "readBack", elapsedMs: 500, averageSpeedBps: 20,
    cancelled: false, partialVerifiedSources: {}, safeToEjectSources: ["a"], autoEjectedSources: [], logFilePath: null,
    cards: [], destinations: [],
  });
  await act(() => result.current.startIngest());
  expect(start).toHaveBeenCalledWith("latest");
  expect(result.current.showingActivity).toBe(true);
  expect(scan).toHaveBeenCalledTimes(before);
  vi.mocked(tauriApi.listIngestVolumes).mockResolvedValueOnce([{ ...card, id: "b" }]);
  await act(() => result.current.refreshVolumes());
  const eject = vi.spyOn(tauriApi, "ejectIngestVolume");
  await act(() => result.current.ejectCard("b"));
  expect(eject).not.toHaveBeenCalled();
  await act(async () => result.current.setViewMode("setup"));
  expect(scan).toHaveBeenCalledTimes(before + 1);
  expect(scan.mock.lastCall?.[0][0].id).toBe("b");
});

it("lists pending jobs before entering Backup, never writes without confirmation and discards stale previews", async () => {
  const job = { jobId: "ingest-test", createdAt: 1, sources: ["CARD A"], primaryDestination: "/main",
    totalFiles: 3, excluded: 1, error: null };
  const pending = vi.spyOn(tauriApi, "listPendingIngests").mockResolvedValue([job]);
  const scan = vi.spyOn(tauriApi, "scanIngestSources");
  const check = vi.spyOn(tauriApi, "previewIngestRecovery")
    .mockResolvedValueOnce({ jobId: "other", targets: [], token: "wrong", canResume: true })
    .mockResolvedValueOnce({ jobId: job.jobId, targets: [], token: "blocked", canResume: false })
    .mockResolvedValueOnce({ jobId: job.jobId, targets: [], token: "latest", canResume: true });
  const resume = vi.spyOn(tauriApi, "resumeIngestJob").mockRejectedValue("裝置已更換");
  const forget = vi.spyOn(tauriApi, "forgetPendingIngest").mockResolvedValue(undefined);
  const { result } = renderHook(() => useIngest({
    active: false, notify: vi.fn(), onEnterCullWorkspace: vi.fn(), onOpenLibraryFolder: async () => {},
  }));
  await act(async () => {});
  expect(result.current.pending).toEqual([job]);
  expect(check).not.toHaveBeenCalled();
  expect(scan).not.toHaveBeenCalled();
  await act(() => result.current.inspectJob(job));
  expect(result.current.recovery).toBeNull();
  await act(() => result.current.inspectJob(job));
  await act(() => result.current.resumeJob());
  await act(() => result.current.inspectJob(job));
  expect(resume).not.toHaveBeenCalled();
  await act(() => result.current.resumeJob());
  expect(resume).toHaveBeenCalledWith(job.jobId, "latest");
  expect(result.current.recoveryError).toBe("裝置已更換");
  expect(result.current.recovery).toBeNull();
  await act(() => result.current.resumeJob());
  expect(resume).toHaveBeenCalledTimes(1);
  pending.mockResolvedValue([]);
  await act(() => result.current.forgetJob(job.jobId));
  expect(forget).toHaveBeenCalledWith(job.jobId);
  expect(result.current.pending).toEqual([]);
});
