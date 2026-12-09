import {
  buildClippingOverlay,
  buildFocusPeakingOverlay,
  computeHistogram,
  type HistogramData,
} from "../lib/imageDiagnostics";

export type DiagnosticsWorkerRequest = {
  id: number;
  pixels: ArrayBuffer;
  width: number;
  height: number;
  needHistogram: boolean;
  needClipping: boolean;
  needPeaking: boolean;
};

export type DiagnosticsWorkerResponse = {
  id: number;
  width: number;
  height: number;
  histogram: HistogramData | null;
  overlay: ArrayBuffer | null;
};

const workerScope = self as unknown as {
  onmessage: ((event: MessageEvent<DiagnosticsWorkerRequest>) => void) | null;
  postMessage: (message: DiagnosticsWorkerResponse, transfer: Transferable[]) => void;
};

workerScope.onmessage = (event: MessageEvent<DiagnosticsWorkerRequest>) => {
  const { id, pixels, width, height, needHistogram, needClipping, needPeaking } = event.data;
  const source = new Uint8ClampedArray(pixels);
  const histogram = needHistogram ? computeHistogram(source) : null;

  let overlayBuffer: ArrayBuffer | null = null;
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
    overlayBuffer = combined.buffer;
  }

  const transfer: Transferable[] = [];
  if (overlayBuffer) transfer.push(overlayBuffer);
  if (histogram) {
    transfer.push(histogram.r.buffer, histogram.g.buffer, histogram.b.buffer, histogram.luma.buffer);
  }

  const response: DiagnosticsWorkerResponse = {
    id,
    width,
    height,
    histogram,
    overlay: overlayBuffer,
  };
  workerScope.postMessage(response, transfer);
};
