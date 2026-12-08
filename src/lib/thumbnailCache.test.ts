import { afterEach, describe, expect, it, vi } from "vitest";
import { acquireThumbnail, clearThumbnailCache, clearThumbnailRequests, evictThumbnailSource, preloadThumbnail, readThumbnailSource, rememberThumbnailSource } from "./thumbnailCache";

describe("thumbnail request queue", () => {
  afterEach(() => {
    clearThumbnailCache();
    vi.useRealTimers();
  });

  it("cancels queued work after its final consumer leaves", async () => {
    vi.useFakeTimers();
    const load = vi.fn().mockResolvedValue("thumbnail");
    const request = acquireThumbnail("queued-grid", "grid", load);
    request.release();
    await expect(request.promise).resolves.toBe("");
    await vi.advanceTimersByTimeAsync(32);
    expect(load).not.toHaveBeenCalled();
  });

  it("prioritises original previews ahead of queued grid previews", async () => {
    vi.useFakeTimers();
    const calls: string[] = [];
    const grid = acquireThumbnail("grid", "grid", async () => { calls.push("grid"); return "grid"; });
    const original = acquireThumbnail("original", "original", async () => { calls.push("original"); return "original"; });
    await vi.advanceTimersByTimeAsync(32);
    await Promise.all([grid.promise, original.promise]);
    expect(calls).toEqual(["original", "grid"]);
  });

  it("limits thumbnail work to four concurrent loads", async () => {
    vi.useFakeTimers();
    const complete: (() => void)[] = [];
    const requests = Array.from({ length: 5 }, (_, index) => acquireThumbnail(`grid-${index}`, "grid", () => new Promise<string>((resolve) => { complete.push(() => resolve("thumbnail")); })));
    await vi.advanceTimersByTimeAsync(32);
    expect(complete).toHaveLength(4);
    complete[0]();
    await Promise.resolve();
    await vi.advanceTimersByTimeAsync(32);
    expect(complete).toHaveLength(5);
    complete.slice(1).forEach((finish) => finish());
    await Promise.all(requests.map((request) => request.promise));
    clearThumbnailRequests();
  });

  it("routes speculative preloads through the shared scheduler", async () => {
    vi.useFakeTimers();
    const load = vi.fn().mockResolvedValue("thumbnail");
    preloadThumbnail("preload-grid", "grid", "grid-cache-key", load);
    await vi.advanceTimersByTimeAsync(32);
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("evicts a broken cached source when requested", () => {
    rememberThumbnailSource("grid", "broken-key", "cadris-photo://localhost/dead");
    expect(readThumbnailSource("grid", "broken-key")).toBe("cadris-photo://localhost/dead");
    evictThumbnailSource("grid", "broken-key");
    expect(readThumbnailSource("grid", "broken-key")).toBeUndefined();
  });
});
