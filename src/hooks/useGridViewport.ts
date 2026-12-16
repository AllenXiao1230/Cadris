import { useCallback, useLayoutEffect, useRef, useState } from "react";

export function useGridViewport(visible: boolean, root: string, onRestore: (top: number) => void) {
  const gridViewportRef = useRef<HTMLElement>(null);
  const saved = useRef<{ root: string; top: number } | null>(null);
  const [gridBounds, setGridBounds] = useState({ width: 0, height: 0 });
  const saveGridPosition = useCallback(() => {
    const el = gridViewportRef.current;
    if (el) saved.current = { root, top: el.scrollTop };
  }, [root]);

  useLayoutEffect(() => {
    const el = gridViewportRef.current;
    if (!visible || !el) return;
    const measure = () => {
      const width = el.clientWidth;
      const height = el.clientHeight;
      setGridBounds(prev => prev.width === width && prev.height === height ? prev : { width, height });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [visible, root]);

  // Restore after the virtual spacer has been laid out for the new window size.
  useLayoutEffect(() => {
    if (!visible || !saved.current) return;
    const frame = requestAnimationFrame(() => {
      const el = gridViewportRef.current;
      if (el && saved.current?.root === root) {
        el.scrollTop = saved.current.top;
        onRestore(el.scrollTop);
      }
      saved.current = null;
    });
    return () => cancelAnimationFrame(frame);
  }, [visible, root, gridBounds, onRestore]);

  return { gridViewportRef, gridBounds, saveGridPosition };
}
