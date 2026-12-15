import {
  buildClippingOverlay,
  buildFocusPeakingOverlay,
  computeHistogram,
  type HistogramData,
} from "./imageDiagnostics";
import type {
  DiagnosticsWorkerRequest,
  DiagnosticsWorkerResponse,
} from "../workers/diagnostics.worker";

export type DiagnosticsResult = {
  width: number;
  height: number;
  histogram: HistogramData | null;
  overlay: Uint8ClampedArray | null;
};

type PendingEntry = {
  resolve: (result: DiagnosticsResult) => void;
  fallback: () => DiagnosticsResult;
};

let workerInstance: Worker | null | undefined;
let requestSeq = 0;
const pending = new Map<number, PendingEntry>();

function failWorker(worker: Worker) {
  if (workerInstance === worker) workerInstance = null;
  try {
    worker.terminate();
  } catch {
    // Ignore termination errors on failed workers.
  }
  const entries = [...pending.values()];
  pending.clear();
  for (const entry of entries) {
    entry.resolve(entry.fallback());
  }
}

function getWorker(): Worker | null {
  if (workerInstance !== undefined) return workerInstance;
  if (typeof Worker === "undefined") {
    workerInstance = null;
    return null;
  }
  try {
    const worker = new Worker(new URL("../workers/diagnostics.worker.ts", import.meta.url), {
      type: "module",
    });
    worker.onmessage = (event: MessageEvent<DiagnosticsWorkerResponse>) => {
      const { id, width, height, histogram, overlay } = event.data;
      const entry = pending.get(id);
      if (!entry) return;
      pending.delete(id);
      entry.resolve({
        width,
        height,
        histogram,
        overlay: overlay ? new Uint8ClampedArray(overlay) : null,
      });
    };
    worker.onerror = () => failWorker(worker);
    worker.onmessageerror = () => failWorker(worker);
    workerInstance = worker;
    return worker;
  } catch {
    workerInstance = null;
    return null;
  }
}

function runOnMainThread(
  source: Uint8ClampedArray,
  width: number,
  height: number,
  needHistogram: boolean,
  needClipping: boolean,
  needPeaking: boolean,
): DiagnosticsResult {
  const histogram = needHistogram ? computeHistogram(source) : null;
  let overlay: Uint8ClampedArray | null = null;
  if (needClipping || needPeaking) {
    const combined = new Uint8ClampedArray(source.length);
    if (needPeaking) {
      combined.set(buildFocusPeakingOverlay(source, width, height));
    }
    if (needClipping) {
      const clipping = buildClippingOverlay(source);
      for (let i = 0; i < clipping.length; i += 4) {
        if (clipping[i + 3] > 0) {
          combined[i] = clipping[i];
          combined[i + 1] = clipping[i + 1];
          combined[i + 2] = clipping[i + 2];
          combined[i + 3] = clipping[i + 3];
        }
      }
    }
    overlay = combined;
  }
  return { width, height, histogram, overlay };
}

export function runImageDiagnostics(params: {
  source: Uint8ClampedArray;
  width: number;
  height: number;
  needHistogram: boolean;
  needClipping: boolean;
  needPeaking: boolean;
}): Promise<DiagnosticsResult> {
  const { source, width, height, needHistogram, needClipping, needPeaking } = params;
  const worker = getWorker();
  if (!worker) {
    return Promise.resolve(
      runOnMainThread(source, width, height, needHistogram, needClipping, needPeaking),
    );
  }
  return new Promise<DiagnosticsResult>((resolve) => {
    const id = ++requestSeq;
    const fallback = () => runOnMainThread(source, width, height, needHistogram, needClipping, needPeaking);
    pending.set(id, { resolve, fallback });
    // Copy pixel slice so the caller's cached downsampled buffer stays reusable when toggling overlays or falling back.
    const copy = new Uint8ClampedArray(source);
    const payload: DiagnosticsWorkerRequest = {
      id,
      pixels: copy.buffer,
      width,
      height,
      needHistogram,
      needClipping,
      needPeaking,
    };
    try {
      worker.postMessage(payload, [copy.buffer]);
    } catch {
      failWorker(worker);
    }
  });
}
