import { useEffect, useState, type ImgHTMLAttributes, type SyntheticEvent } from "react";
import { thumbnailCacheKeys } from "../../lib/library";
import { tauriApi } from "../../lib/tauriApi";
import { acquireThumbnail, evictThumbnailSource, readThumbnailSource, rememberThumbnailSource } from "../../lib/thumbnailCache";
import type { Photo, PreviewProfile, ThumbnailVariant } from "../../types/photo";

type CachedPhotoImageProps = Omit<ImgHTMLAttributes<HTMLImageElement>, "src"> & {
  root: string;
  photo: Photo;
  variant?: ThumbnailVariant;
  previewProfile?: PreviewProfile;
  rawCacheOnly?: boolean;
};

export function CachedPhotoImage({
  root,
  photo,
  className,
  onError,
  variant: requestedVariant,
  previewProfile = "balanced",
  rawCacheOnly = false,
  ...props
}: CachedPhotoImageProps) {
  const variant: ThumbnailVariant = requestedVariant ?? (props.style ? "detail" : "grid");
  const { profile, cacheOnly, cacheKey, requestKey } = thumbnailCacheKeys(root, photo, variant, previewProfile, rawCacheOnly);
  const [source, setSource] = useState<string | null>(() => readThumbnailSource(variant, cacheKey) ?? null);
  const [isLoading, setIsLoading] = useState(() => !readThumbnailSource(variant, cacheKey));
  const [isFailed, setIsFailed] = useState(false);

  const progressiveFallback = variant === "original" && isLoading
    ? readThumbnailSource("detail", thumbnailCacheKeys(root, photo, "detail", previewProfile, rawCacheOnly).cacheKey)
      ?? readThumbnailSource("grid", thumbnailCacheKeys(root, photo, "grid", previewProfile, rawCacheOnly).cacheKey)
      ?? null
    : null;

  useEffect(() => {
    let mounted = true;
    const cached = readThumbnailSource(variant, cacheKey);
    if (cached) {
      setIsFailed(false);
      setIsLoading(false);
      setSource(cached);
      return () => { mounted = false; };
    }
    setIsFailed(false);
    setIsLoading(true);
    setSource(null);
    const request = acquireThumbnail(requestKey, variant, () =>
      tauriApi.thumbnailFor({ root, relativePath: photo.relativePath, variant, profile, cacheOnly }).then((thumbnailSource) => thumbnailSource ?? ""),
    );
    void request.promise.then((nextSource) => {
      rememberThumbnailSource(variant, cacheKey, nextSource, request.generation);
      if (mounted) {
        setIsFailed(!nextSource);
        setIsLoading(false);
        setSource(nextSource || null);
      }
    });
    return () => { mounted = false; request.release(); };
  }, [cacheKey, cacheOnly, photo.relativePath, profile, requestKey, root, variant]);

  function handleError(event: SyntheticEvent<HTMLImageElement, Event>) {
    evictThumbnailSource(variant, cacheKey);
    setIsFailed(true);
    setIsLoading(false);
    setSource(null);
    onError?.(event);
  }

  if (isFailed) {
    return (
      <div className={`${className ?? ""} preview-failed`} role="img" aria-label={`${photo.name} 的預覽無法載入`}>
        <span>預覽無法載入</span>
        <small>重新開啟照片即可重試</small>
      </div>
    );
  }

  if (variant === "original" && isLoading) {
    return (
      <div className={`${className ?? ""} preview-loading${progressiveFallback ? " has-progressive" : ""}`}>
        {progressiveFallback && (
          <img
            className="preview-placeholder-image"
            src={progressiveFallback}
            alt=""
            aria-hidden="true"
            draggable={false}
          />
        )}
        <div
          className="preview-loading-card"
          role="status"
          aria-live="polite"
          aria-label={`${photo.name} 的完整尺寸預覽正在載入`}
        >
          <span>正在載入完整尺寸預覽</span>
          <div className="preview-loading-track" aria-hidden="true">
            <div className="preview-loading-bar" />
          </div>
          <small>首次開啟 RAW／HEIC 會建立本機快取，下次開啟將大幅加速</small>
        </div>
      </div>
    );
  }

  return <img {...props} decoding={props.decoding ?? "async"} className={`${className ?? ""}${source ? "" : " is-loading"}`} data-preview-variant={variant} src={source ?? undefined} onError={handleError} />;
}
