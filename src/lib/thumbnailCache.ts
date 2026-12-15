import type { ThumbnailVariant } from "../types/photo";

const thumbnailSources: Record<ThumbnailVariant, Map<string, string>> = { grid: new Map(), detail: new Map(), original: new Map() };
const thumbnailSourceLimits: Record<ThumbnailVariant, number> = { grid: 512, detail: 32, original: 4 };
const thumbnailPriority: Record<ThumbnailVariant, number> = { original: 0, detail: 1, grid: 2 };
const MAX_CONCURRENT_THUMBNAILS = 6;
const QUEUE_DELAY_MS = 8;
type ThumbnailTask = {
  failure?: string;
  consumers: number;
  started: boolean;
  priority: number;
  generation: number;
  promise: Promise<string>;
  resolve: (source: string) => void;
  load: () => Promise<string>;
};
const thumbnailRequests = new Map<string, ThumbnailTask>();
const thumbnailQueue: string[] = [];
let activeThumbnailLoads = 0;
let queueTimer: number | null = null;
let cacheGeneration = 0;

export function getThumbnailCacheGeneration() {
  return cacheGeneration;
}

export function readThumbnailSource(variant: ThumbnailVariant, key: string) {
  const sources = thumbnailSources[variant];
  const source = sources.get(key);
  if (source) { sources.delete(key); sources.set(key, source); }
  return source;
}

export function rememberThumbnailSource(variant: ThumbnailVariant, key: string, source: string, expectedGeneration?: number) {
  if (!source) return;
  if (expectedGeneration !== undefined && expectedGeneration !== cacheGeneration) return;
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
    void Promise.resolve().then(task.load).catch((error: unknown) => {
      task.failure = error instanceof Error ? error.message : String(error);
      return "";
    }).then((source) => {
      activeThumbnailLoads -= 1;
      if (thumbnailRequests.get(requestKey) === task) {
        thumbnailRequests.delete(requestKey);
      }
      task.resolve(task.generation === cacheGeneration ? source : "");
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
    task = { consumers: 0, started: false, priority: thumbnailPriority[variant], generation: cacheGeneration, promise, resolve: resolvePromise, load };
    thumbnailRequests.set(requestKey, task);
    const insertAt = thumbnailQueue.findIndex((queuedKey) => (thumbnailRequests.get(queuedKey)?.priority ?? Infinity) > task!.priority);
    thumbnailQueue.splice(insertAt < 0 ? thumbnailQueue.length : insertAt, 0, requestKey);
    scheduleThumbnailQueue();
  }
  const boundTask = task;
  boundTask.consumers += 1;
  let released = false;
  return {
    get failure() { return boundTask.failure; },
    generation: boundTask.generation,
    promise: boundTask.promise,
    release: () => {
      if (released) return;
      released = true;
      if (thumbnailRequests.get(requestKey) !== boundTask) return;
      boundTask.consumers -= 1;
      if (!boundTask.started && boundTask.consumers <= 0) {
        removeQueuedRequest(requestKey);
        thumbnailRequests.delete(requestKey);
        boundTask.resolve("");
      }
    },
  };
}

/** Queue speculative loads with the same priority and concurrency limits as visible images. Returns a cancel handle. */
export function preloadThumbnail(requestKey: string, variant: ThumbnailVariant, cacheKey: string, load: () => Promise<string>) {
  if (readThumbnailSource(variant, cacheKey)) return () => undefined;
  const request = acquireThumbnail(requestKey, variant, load);
  let cancelled = false;
  void request.promise
    .then((source) => {
      if (!cancelled) rememberThumbnailSource(variant, cacheKey, source, request.generation);
    })
    .finally(request.release);
  return () => {
    cancelled = true;
    request.release();
  };
}

export function clearThumbnailRequests() {
  cacheGeneration += 1;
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
