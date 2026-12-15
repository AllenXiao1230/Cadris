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

  it("preserves per-variant order when a shared request loses a consumer", async () => {
    vi.useFakeTimers();
    const calls: string[] = [];
    const load = (key: string) => async () => { calls.push(key); return key; };
    const first = acquireThumbnail("a", "grid", load("a"));
    const second = acquireThumbnail("b", "grid", load("b"));
    const shared = acquireThumbnail("a", "grid", load("duplicate"));
    const cancelled = acquireThumbnail("c", "detail", load("cancelled"));
    const detail = acquireThumbnail("d", "detail", load("d"));
    const original = acquireThumbnail("e", "original", load("e"));
    first.release();
    cancelled.release();
    await vi.advanceTimersByTimeAsync(32);
    expect(calls).toEqual(["e", "d", "a", "b"]);
    await expect(Promise.all([shared.promise, second.promise, detail.promise, original.promise, cancelled.promise]))
      .resolves.toEqual(["a", "b", "d", "e", ""]);
  });

  it("limits thumbnail work to six concurrent loads", async () => {
    vi.useFakeTimers();
    const complete: (() => void)[] = [];
    const requests = Array.from({ length: 7 }, (_, index) => acquireThumbnail(`grid-${index}`, "grid", () => new Promise<string>((resolve) => { complete.push(() => resolve("thumbnail")); })));
    await vi.advanceTimersByTimeAsync(16);
    expect(complete).toHaveLength(6);
    complete[0]();
    await Promise.resolve();
    await vi.advanceTimersByTimeAsync(16);
    expect(complete).toHaveLength(7);
    complete.slice(1).forEach((finish) => finish());
    await Promise.all(requests.map((request) => request.promise));
    clearThumbnailRequests();
  });

  it("shares a failed request with its cause and releases its queue slot for retry", async () => {
    vi.useFakeTimers();
    const failed = acquireThumbnail("item", "grid", async () => { throw new Error("無法讀取影像資料"); });
    const joined = acquireThumbnail("item", "grid", async () => "not dispatched");
    await vi.advanceTimersByTimeAsync(32);
    await expect(failed.promise).resolves.toBe("");
    expect(joined.failure).toBe("無法讀取影像資料");
    const retry = acquireThumbnail("item", "grid", async () => "new url");
    await vi.advanceTimersByTimeAsync(32);
    await expect(retry.promise).resolves.toBe("new url");
    expect(retry.failure).toBeUndefined();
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

  it("does not hang or poison a new request when an older in-flight task settles after cache clear", async () => {
    vi.useFakeTimers();
    let resolveOld: ((value: string) => void) | null = null;
    const oldReq = acquireThumbnail("same-key", "grid", () => new Promise<string>((resolve) => { resolveOld = resolve; }));
    await vi.advanceTimersByTimeAsync(16);
    expect(resolveOld).not.toBeNull();

    // Clear cache while old request is in flight, then queue a fresh request under the same key.
    clearThumbnailCache();
    const newReq = acquireThumbnail("same-key", "grid", async () => "fresh-source");
    // Old request finishes now: it must NOT delete the new task or repopulate the cache.
    resolveOld!("stale-source");
    await expect(oldReq.promise).resolves.toBe("");
    rememberThumbnailSource("grid", "same-key", "stale-source", oldReq.generation);
    expect(readThumbnailSource("grid", "same-key")).toBeUndefined();

    await vi.advanceTimersByTimeAsync(32);
    await expect(newReq.promise).resolves.toBe("fresh-source");
  });

  it("supports cancelling a queued preload before it starts", async () => {
    vi.useFakeTimers();
    const load = vi.fn().mockResolvedValue("thumbnail");
    const cancel = preloadThumbnail("cancel-preload", "grid", "cancel-cache-key", load);
    cancel();
    await vi.advanceTimersByTimeAsync(32);
    expect(load).not.toHaveBeenCalled();
  });
});
