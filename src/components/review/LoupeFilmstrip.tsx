import { useEffect, useMemo, useRef } from "react";
import { labels } from "../../lib/constants";
import type { AssistanceResult, LibraryItem, PreviewProfile } from "../../types/photo";
import { CachedPhotoImage } from "../common/CachedPhotoImage";

type LoupeFilmstripProps = {
  root: string;
  items: LibraryItem[];
  active: number;
  previewProfile: PreviewProfile;
  rawCacheOnly: boolean;
  assistanceByPath: Map<string, AssistanceResult>;
  onSelect: (index: number) => void;
};

const WINDOW_RADIUS = 24;

export function LoupeFilmstrip({
  root,
  items,
  active,
  previewProfile,
  rawCacheOnly,
  assistanceByPath,
  onSelect,
}: LoupeFilmstripProps) {
  const stripRef = useRef<HTMLDivElement>(null);

  const { start, windowed } = useMemo(() => {
    const windowStart = Math.max(0, active - WINDOW_RADIUS);
    const windowEnd = Math.min(items.length, active + WINDOW_RADIUS + 1);
    return { start: windowStart, windowed: items.slice(windowStart, windowEnd) };
  }, [active, items]);

  useEffect(() => {
    const activeButton = stripRef.current?.querySelector<HTMLButtonElement>(`[data-filmstrip-index="${active}"]`);
    if (!activeButton || typeof activeButton.scrollIntoView !== "function") return;
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    activeButton.scrollIntoView({ behavior: reducedMotion ? "auto" : "smooth", inline: "center", block: "nearest" });
  }, [active]);

  if (items.length <= 1) return null;

  return (
    <section className="loupe-filmstrip" aria-label="單張底部底片帶">
      <div className="loupe-filmstrip-track" ref={stripRef} role="listbox" aria-label="底片帶縮圖">
        {start > 0 && (
          <button
            type="button"
            className="filmstrip-jump"
            onClick={() => onSelect(Math.max(0, start - 1))}
            aria-label={`往前查看還有 ${start} 張`}
          >
            +{start}
          </button>
        )}
        {windowed.map((item, offset) => {
          const index = start + offset;
          const photo = item.primary;
          const isActive = index === active;
          const assist = assistanceByPath.get(photo.relativePath);
          const statusClass = photo.decision !== "unreviewed" ? ` ${photo.decision}` : "";
          return (
            <div key={item.key} className={`filmstrip-item${isActive ? " active" : ""}${statusClass}`}>
              <button
                type="button"
                role="option"
                tabIndex={isActive ? 0 : -1}
                aria-selected={isActive}
                data-filmstrip-index={index}
                className="photo-hit"
                onClick={() => onSelect(index)}
                aria-label={`${photo.name}，${labels[photo.decision]}${photo.rating ? `，${photo.rating} 星` : ""}`}
                title={photo.name}
              />
              <CachedPhotoImage
                root={root}
                photo={photo}
                variant="grid"
                previewProfile={previewProfile}
                rawCacheOnly={rawCacheOnly}
                alt=""
                draggable={false}
              />
              {photo.decision !== "unreviewed" && (
                <span className={`filmstrip-flag ${photo.decision}`} aria-hidden="true">
                  {photo.decision === "keep" ? "✓" : "✕"}
                </span>
              )}
              {photo.rating > 0 && (
                <span className="filmstrip-rating" aria-hidden="true">
                  ★{photo.rating}
                </span>
              )}
              {assist?.recommendedBest && (
                <span className="filmstrip-ai-dot" aria-hidden="true" title="AI 推薦最佳" />
              )}
              {photo.colorLabel && photo.colorLabel !== "none" && (
                <span className={`filmstrip-color-dot ${photo.colorLabel}`} aria-hidden="true" />
              )}
            </div>
          );
        })}
        {start + windowed.length < items.length && (
          <button
            type="button"
            className="filmstrip-jump"
            onClick={() => onSelect(Math.min(items.length - 1, start + windowed.length))}
            aria-label={`往後查看還有 ${items.length - (start + windowed.length)} 張`}
          >
            +{items.length - (start + windowed.length)}
          </button>
        )}
      </div>
    </section>
  );
}
