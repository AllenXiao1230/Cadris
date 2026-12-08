import type { ThumbnailVariant } from "../types/photo";

const thumbnailSources: Record<ThumbnailVariant, Map<string, string>> = { grid: new Map(), detail: new Map(), original: new Map() };
const thumbnailSourceLimits: Record<ThumbnailVariant, number> = { grid: 512, detail: 32, original: 4 };
const thumbnailPriority: Record<ThumbnailVariant, number> = { original: 0, detail: 1, grid: 2 };
const MAX_CONCURRENT_THUMBNAILS = 4;
const QUEUE_DELAY_MS = 16;
type ThumbnailTask = { consumers: number; started: boolean; priority: number; promise: Promise<string>; resolve: (source: string) => void; load: () => Promise<string> };
const thumbnailRequests = new Map<string, ThumbnailTask>();
const thumbnailQueue: string[] = [];
let activeThumbnailLoads = 0;
let queueTimer: number | null = null;

export function readThumbnailSource(variant: ThumbnailVariant, key: string) {
  const sources = thumbnailSources[variant];
  const source = sources.get(key);
  if (source) { sources.delete(key); sources.set(key, source); }
  return source;
}

export function rememberThumbnailSource(variant: ThumbnailVariant, key: string, source: string) {
  if (!source) return;
  const sources = thumbnailSources[variant];
  sources.delete(key);
  sources.set(key, source);
  while (sources.size > thumbnailSourceLimits[variant]) sources.delete(sources.keys().next().value!);
}

export function evictThumbnailSource(variant: ThumbnailVariant, key: string) {
  thumbnailSources[variant].delete(key);
}

function runThumbnailQueue() {
  queueTimer = null;
  while (activeThumbnailLoads < MAX_CONCURRENT_THUMBNAILS && thumbnailQueue.length) {
    const requestKey = thumbnailQueue.shift()!;
    const task = thumbnailRequests.get(requestKey);
    if (!task || task.started || task.consumers <= 0) continue;
    task.started = true;
    activeThumbnailLoads += 1;
    void task.load().catch(() => "").then((source) => {
      activeThumbnailLoads -= 1;
      thumbnailRequests.delete(requestKey);
      task.resolve(source);
      scheduleThumbnailQueue();
    });
  }
}

function scheduleThumbnailQueue() {
  if (queueTimer !== null || !thumbnailQueue.length) return;
  queueTimer = globalThis.setTimeout(runThumbnailQueue, QUEUE_DELAY_MS);
}

function removeQueuedRequest(requestKey: string) {
  const index = thumbnailQueue.indexOf(requestKey);
  if (index >= 0) thumbnailQueue.splice(index, 1);
}

export function acquireThumbnail(requestKey: string, variant: ThumbnailVariant, load: () => Promise<string>) {
  let task = thumbnailRequests.get(requestKey);
  if (!task) {
    let resolvePromise: (source: string) => void = () => undefined;
    const promise = new Promise<string>((resolve) => { resolvePromise = resolve; });
    task = { consumers: 0, started: false, priority: thumbnailPriority[variant], promise, resolve: resolvePromise, load };
    thumbnailRequests.set(requestKey, task);
    const insertAt = thumbnailQueue.findIndex((queuedKey) => (thumbnailRequests.get(queuedKey)?.priority ?? Infinity) > task!.priority);
    thumbnailQueue.splice(insertAt < 0 ? thumbnailQueue.length : insertAt, 0, requestKey);
    scheduleThumbnailQueue();
  }
  task.consumers += 1;
  return {
    promise: task.promise,
    release: () => {
      const current = thumbnailRequests.get(requestKey);
      if (!current) return;
      current.consumers -= 1;
      if (!current.started && current.consumers <= 0) {
        removeQueuedRequest(requestKey);
        thumbnailRequests.delete(requestKey);
        current.resolve("");
      }
    },
  };
}

/** Queue speculative loads with the same priority and concurrency limits as visible images. */
export function preloadThumbnail(requestKey: string, variant: ThumbnailVariant, cacheKey: string, load: () => Promise<string>) {
  if (readThumbnailSource(variant, cacheKey)) return;
  const request = acquireThumbnail(requestKey, variant, load);
  void request.promise.then((source) => rememberThumbnailSource(variant, cacheKey, source)).finally(request.release);
}

export function clearThumbnailRequests() {
  if (queueTimer !== null) globalThis.clearTimeout(queueTimer);
  queueTimer = null;
  thumbnailRequests.forEach((task) => {
    if (!task.started) task.resolve("");
  });
  thumbnailRequests.clear();
  thumbnailQueue.length = 0;
}

export function clearThumbnailCache() {
  clearThumbnailRequests();
  Object.values(thumbnailSources).forEach((sources) => sources.clear());
}
