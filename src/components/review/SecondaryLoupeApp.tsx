import { pixelDensity } from "../../lib/loupe";
import { CachedPhotoImage } from "../common/CachedPhotoImage";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { colorLabels, labels } from "../../lib/constants";
import { ratingLabel } from "../../lib/format";
import { tauriApi } from "../../lib/tauriApi";
import type { SecondaryDisplayState } from "../../types/photo";

declare global {
  interface Window {
    __CADRIS_SECONDARY_STATE__?: SecondaryDisplayState;
  }
}

export function SecondaryLoupeApp() {
  const [state, setState] = useState<SecondaryDisplayState | null>(
    () => window.__CADRIS_SECONDARY_STATE__ ?? null,
  );
  const [zoomMode, setZoomMode] = useState<"fit" | "1:1">("fit");
  const [showHud, setShowHud] = useState(true);

  useEffect(() => {
    const theme = state?.theme ?? "midnight";
    document.documentElement.dataset.theme = theme;
  }, [state?.theme]);

  useEffect(() => {
    let active = true;
    let receivedSync = false;
    tauriApi
      .secondaryDisplayState()
      .then((initial) => {
        if (active && !receivedSync && initial) {
          setState(initial);
          setZoomMode(initial.zoomMode);
        }
      })
      .catch(() => {});

    let unlisten: (() => void) | null = null;
    listen<SecondaryDisplayState>("cadris://secondary-sync", (event) => {
      if (!active) return;
      receivedSync = true;
      setState(event.payload);
      setZoomMode(event.payload.zoomMode);
    })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => {});

    const onCustomSync = (event: Event) => {
      const detail = (event as CustomEvent<SecondaryDisplayState>).detail;
      if (detail) {
        receivedSync = true;
        setState(detail);
        setZoomMode(detail.zoomMode);
      }
    };
    window.addEventListener("cadris-secondary-sync", onCustomSync);
    return () => {
      active = false;
      unlisten?.();
      window.removeEventListener("cadris-secondary-sync", onCustomSync);
    };
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.target instanceof HTMLElement && event.target.closest("button")) return;
      if (event.code === "Space") {
        event.preventDefault();
        setZoomMode((current) => (current === "fit" ? "1:1" : "fit"));
      } else if (event.key.toLowerCase() === "i") {
        setShowHud((visible) => !visible);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const [nativeSize, setNativeSize] = useState<{width: number; height: number}>();
  const [density, setDensity] = useState(pixelDensity);
  useEffect(() => {
    const update = () => setDensity(pixelDensity());
    const query = window.matchMedia?.("(resolution: " + density + "dppx)");
    query?.addEventListener("change", update);
    window.addEventListener("resize", update);
    return () => {
      query?.removeEventListener("change", update);
      window.removeEventListener("resize", update);
    };
  }, [density]);
  const hasPhoto = Boolean(state?.name && state.relativePath && state.root);

  return (
    <main className="secondary-loupe-shell" aria-label="雙螢幕審片預覽視窗">
      <div
        className={zoomMode === "1:1" ? "secondary-stage native" : "secondary-stage"}
        onDoubleClick={() => setZoomMode((current) => (current === "fit" ? "1:1" : "fit"))}
      >
        {state?.name && state.relativePath && state.root ? (
          <CachedPhotoImage
            key={JSON.stringify([state.root, state.relativePath, state.previewUrl])}
            root={state.root}
            photo={{
              name: state.name, relativePath: state.relativePath,
              extension: state.name.split(".").pop()?.toUpperCase() ?? "", size: 0, modifiedAt: 0,
            }}
            variant="original"
            initialSource={state.previewUrl}
            initialError={state.previewError}
            rawCacheOnly={state.cacheOnly}
            alt={state.name ?? "預覽照片"}
            className="secondary-image"
            onLoad={({ currentTarget: img }) => setNativeSize({ width: img.naturalWidth, height: img.naturalHeight })}
            style={zoomMode === "1:1" && nativeSize ? { width: nativeSize.width / density, height: nativeSize.height / density } : undefined}
            draggable={false}
          />
        ) : (
          <div className="secondary-empty">
            <img src="/cadris-logo.svg" alt="Cadris" className="secondary-empty-logo" />
            <h1>Cadris 雙螢幕預覽</h1>
            <p>請在主視窗選取照片，此視窗將即時同步顯示目前焦點畫面。</p>
          </div>
        )}
      </div>

      {hasPhoto && state && showHud && (
        <aside className="secondary-hud" aria-label="照片資訊">
          <div className="secondary-hud-primary">
            <span className={`loupe-decision-pill ${state.decision}`}>{labels[state.decision]}</span>
            {state.colorLabel !== "none" && (
              <span className="secondary-color-tag">
                <span className={`color-dot ${state.colorLabel}`} aria-hidden="true" />
                {colorLabels[state.colorLabel]}
              </span>
            )}
            <strong>{state.name}</strong>
            <span>{ratingLabel(state.rating)}</span>
            {state.colorSpace && <span className="color-space-badge">{state.colorSpace}</span>}
          </div>
          <div className="secondary-hud-meta">
            <span>{[state.camera, state.lens, state.exposure].filter(Boolean).join(" · ") || "—"}</span>
            <div className="secondary-hud-actions">
              <button
                type="button"
                aria-pressed={zoomMode === "1:1"}
                onClick={() => setZoomMode((current) => (current === "fit" ? "1:1" : "fit"))}
              >
                {zoomMode === "1:1" ? "適合畫面" : "1:1 細節"}
              </button>
              <button type="button" onClick={() => setShowHud(false)} title="按 I 鍵重新顯示資訊列">
                隱藏資訊
              </button>
            </div>
          </div>
        </aside>
      )}
    </main>
  );
}
