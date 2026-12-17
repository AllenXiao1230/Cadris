import { useCallback, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { LOUPE_MAX_ACTUAL_SCALE, LOUPE_MIN_SCALE } from "../lib/constants";
import { measureLoupe } from "../lib/loupe";

type PointerOrigin = { pointerId: number; x: number; y: number; originX: number; originY: number };

const COMPARE_PAN_LIMIT = 420;
const clampComparePan = (pan: { x: number; y: number }) => ({
  x: Math.max(-COMPARE_PAN_LIMIT, Math.min(COMPARE_PAN_LIMIT, pan.x)),
  y: Math.max(-COMPARE_PAN_LIMIT, Math.min(COMPARE_PAN_LIMIT, pan.y)),
});

export function useViewportPanZoom() {
  const [loupeScale, setLoupeScale] = useState(LOUPE_MIN_SCALE);
  const [loupePan, setLoupePan] = useState({ x: 0, y: 0 });
  const [loupeInteracting, setLoupeInteracting] = useState(false);
  const [compareZoom, setCompareZoom] = useState(false);
  const [comparePan, setComparePan] = useState({ x: 0, y: 0 });

  const loupeStageRef = useRef<HTMLDivElement>(null);
  const loupePointerRef = useRef<PointerOrigin | null>(null);
  const comparePointerRef = useRef<PointerOrigin | null>(null);
  const interactTimerRef = useRef<number | null>(null);

  const pulseLoupeInteraction = useCallback(() => {
    setLoupeInteracting(true);
    if (interactTimerRef.current !== null) window.clearTimeout(interactTimerRef.current);
    interactTimerRef.current = window.setTimeout(() => {
      interactTimerRef.current = null;
      if (!loupePointerRef.current) setLoupeInteracting(false);
    }, 240);
  }, []);

  useEffect(() => () => {
    if (interactTimerRef.current !== null) window.clearTimeout(interactTimerRef.current);
  }, []);

  const clampLoupePan = useCallback((pan: { x: number; y: number }, scale: number) => {
    const stage = loupeStageRef.current;
    if (!stage || scale <= LOUPE_MIN_SCALE) return { x: 0, y: 0 };
    const limitX = (stage.clientWidth * (scale - 1)) / 2;
    const limitY = (stage.clientHeight * (scale - 1)) / 2;
    return { x: Math.max(-limitX, Math.min(limitX, pan.x)), y: Math.max(-limitY, Math.min(limitY, pan.y)) };
  }, []);

  const getLoupeMaxScale = useCallback(() => {
    const stage = loupeStageRef.current;
    const image = stage?.querySelector<HTMLImageElement>("img.loupe-image");
    const size = stage && image && measureLoupe(stage, image);
    return size ? size.maxScale : LOUPE_MAX_ACTUAL_SCALE;
  }, []);

  const updateLoupeScale = useCallback((value: number) => {
    const maxScale = getLoupeMaxScale();
    const clamped = Math.max(LOUPE_MIN_SCALE, Math.min(maxScale, value));
    const nextScale = clamped >= maxScale - 0.001
      ? maxScale
      : Math.max(LOUPE_MIN_SCALE, Math.min(maxScale, Math.round(clamped * 100) / 100));
    setLoupeScale(nextScale);
    setLoupePan((pan) => clampLoupePan(pan, nextScale));
    pulseLoupeInteraction();
  }, [clampLoupePan, getLoupeMaxScale, pulseLoupeInteraction]);

  const setLoupeNativeScale = useCallback((value: number) => {
    const maxScale = getLoupeMaxScale();
    const nextScale = Math.max(LOUPE_MIN_SCALE, Math.min(maxScale, value));
    setLoupeScale(nextScale);
    setLoupePan((pan) => clampLoupePan(pan, nextScale));
    pulseLoupeInteraction();
  }, [clampLoupePan, getLoupeMaxScale, pulseLoupeInteraction]);

  const resetLoupe = useCallback(() => {
    setLoupeScale(LOUPE_MIN_SCALE);
    setLoupePan({ x: 0, y: 0 });
    pulseLoupeInteraction();
  }, [pulseLoupeInteraction]);

  const toggleLoupeDetail = useCallback(() => {
    const stage = loupeStageRef.current;
    const image = stage?.querySelector<HTMLImageElement>("img.loupe-image");
    const size = stage && image && measureLoupe(stage, image);
    if (!size) {
      updateLoupeScale(2);
      return;
    }
    const { nativeScale } = size;
    const atNative = Math.abs(loupeScale - nativeScale) < 0.001
      || (loupeScale > LOUPE_MIN_SCALE && Math.abs(image.getBoundingClientRect().width - size.nativeWidth) < 1);
    if (atNative) resetLoupe();
    else setLoupeNativeScale(nativeScale);
  }, [loupeScale, resetLoupe, setLoupeNativeScale, updateLoupeScale]);

  const focusLoupePoint = useCallback((normX: number, normY: number) => {
    const stage = loupeStageRef.current;
    const image = stage?.querySelector<HTMLImageElement>("img.loupe-image");
    const size = stage && image && measureLoupe(stage, image);
    if (!size) {
      updateLoupeScale(LOUPE_MAX_ACTUAL_SCALE);
      return;
    }
    const { nativeScale } = size;
    const clampedX = Math.max(0, Math.min(1, normX));
    const clampedY = Math.max(0, Math.min(1, normY));
    const offsetX = (0.5 - clampedX) * size.nativeWidth * size.fit * nativeScale;
    const offsetY = (0.5 - clampedY) * size.nativeHeight * size.fit * nativeScale;
    setLoupeScale(nativeScale);
    setLoupePan(clampLoupePan({ x: offsetX, y: offsetY }, nativeScale));
    pulseLoupeInteraction();
  }, [clampLoupePan, pulseLoupeInteraction, updateLoupeScale]);

  const startLoupePan = useCallback((event: ReactPointerEvent<HTMLDivElement>) => {
    if (loupeScale <= LOUPE_MIN_SCALE) return;
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch {
      // Synthetic or detached pointer events may reject capture.
    }
    loupePointerRef.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY, originX: loupePan.x, originY: loupePan.y };
    setLoupeInteracting(true);
  }, [loupeScale, loupePan.x, loupePan.y]);

  const moveLoupePan = useCallback((event: ReactPointerEvent<HTMLDivElement>) => {
    const pointer = loupePointerRef.current;
    if (!pointer || pointer.pointerId !== event.pointerId) return;
    setLoupePan(clampLoupePan({ x: pointer.originX + event.clientX - pointer.x, y: pointer.originY + event.clientY - pointer.y }, loupeScale));
  }, [clampLoupePan, loupeScale]);

  const endLoupePan = useCallback((event: ReactPointerEvent<HTMLDivElement>) => {
    if (loupePointerRef.current?.pointerId === event.pointerId) {
      loupePointerRef.current = null;
      try {
        if (event.currentTarget.hasPointerCapture(event.pointerId)) {
          event.currentTarget.releasePointerCapture(event.pointerId);
        }
      } catch {
        // Ignore capture release errors.
      }
      pulseLoupeInteraction();
    }
  }, [pulseLoupeInteraction]);

  const nudgeLoupePan = useCallback((offset: { x: number; y: number }) => {
    if (loupeScale <= LOUPE_MIN_SCALE) return;
    setLoupePan((pan) => clampLoupePan({ x: pan.x + offset.x, y: pan.y + offset.y }, loupeScale));
    pulseLoupeInteraction();
  }, [clampLoupePan, loupeScale, pulseLoupeInteraction]);

  const startComparePan = useCallback((event: ReactPointerEvent<HTMLElement>) => {
    if (!compareZoom) return;
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch {
      // Synthetic or detached pointer events may reject capture.
    }
    comparePointerRef.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY, originX: comparePan.x, originY: comparePan.y };
  }, [compareZoom, comparePan.x, comparePan.y]);

  const moveComparePan = useCallback((event: ReactPointerEvent<HTMLElement>) => {
    const pointer = comparePointerRef.current;
    if (!pointer || pointer.pointerId !== event.pointerId) return;
    setComparePan(clampComparePan({ x: pointer.originX + event.clientX - pointer.x, y: pointer.originY + event.clientY - pointer.y }));
  }, []);

  const endComparePan = useCallback((event: ReactPointerEvent<HTMLElement>) => {
    if (comparePointerRef.current?.pointerId === event.pointerId) {
      comparePointerRef.current = null;
      try {
        if (event.currentTarget.hasPointerCapture(event.pointerId)) {
          event.currentTarget.releasePointerCapture(event.pointerId);
        }
      } catch {
        // Ignore capture release errors.
      }
    }
  }, []);

  const nudgeComparePan = useCallback((offset: { x: number; y: number }) => {
    if (!compareZoom) return;
    setComparePan((pan) => clampComparePan({ x: pan.x + offset.x, y: pan.y + offset.y }));
  }, [compareZoom]);

  const resetCompare = useCallback(() => {
    setCompareZoom(false);
    setComparePan({ x: 0, y: 0 });
  }, []);

  return {
    loupeScale,
    loupePan,
    loupeInteracting,
    loupeStageRef,
    updateLoupeScale,
    setLoupeNativeScale,
    toggleLoupeDetail,
    focusLoupePoint,
    resetLoupe,
    startLoupePan,
    moveLoupePan,
    endLoupePan,
    nudgeLoupePan,
    compareZoom,
    setCompareZoom,
    comparePan,
    setComparePan,
    startComparePan,
    moveComparePan,
    endComparePan,
    nudgeComparePan,
    resetCompare,
  };
}
