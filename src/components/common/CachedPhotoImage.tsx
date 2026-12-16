import { useEffect, useState, type ImgHTMLAttributes, type SyntheticEvent } from "react";
import { Icon } from "./Icon";
import { isVideoExtension } from "../../lib/format";
import { previewFailure, refreshedUrl } from "../../lib/previewFailure";
import { thumbnailCacheKeys } from "../../lib/library";
import { tauriApi } from "../../lib/tauriApi";
import { acquireThumbnail, evictThumbnailSource, readThumbnailSource, rememberThumbnailSource } from "../../lib/thumbnailCache";
import type { Photo, PreviewProfile, ThumbnailVariant } from "../../types/photo";

type CachedPhotoImageProps = Omit<ImgHTMLAttributes<HTMLImageElement>, "src"> & {
  root: string;
  photo: Pick<Photo, "name" | "relativePath" | "size" | "modifiedAt" | "extension">;
  initialSource?: string | null;
  initialError?: string | null;
  variant?: ThumbnailVariant;
  previewProfile?: PreviewProfile;
  rawCacheOnly?: boolean;
};

export function CachedPhotoImage({
  root,
  photo,
  initialSource,
  initialError,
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
  const [retry, setRetry] = useState<{ key: string; count: number } | null>(null);
  const attempt = retry?.key === requestKey ? retry.count : 0;
  const [failure, setFailure] = useState<ReturnType<typeof previewFailure> | null>(null);

  const progressiveFallback = variant === "original" && isLoading
    ? readThumbnailSource("detail", thumbnailCacheKeys(root, photo, "detail", previewProfile, rawCacheOnly).cacheKey)
      ?? readThumbnailSource("grid", thumbnailCacheKeys(root, photo, "grid", previewProfile, rawCacheOnly).cacheKey)
      ?? null
    : null;

  useEffect(() => {
    let mounted = true;
    const refresh = attempt > 0;
    if (!refresh && initialSource !== undefined) {
      setIsLoading(false);
      setSource(initialSource);
      setFailure(initialSource ? null : previewFailure(photo.extension, initialError ?? undefined, cacheOnly));
      return;
    }
    const cached = refresh ? undefined : readThumbnailSource(variant, cacheKey);
    if (cached) {
      setFailure(null);
      setIsLoading(false);
      setSource(cached);
      return () => { mounted = false; };
    }
    setFailure(null);
    setIsLoading(true);
    setSource(null);
    const request = acquireThumbnail(refresh ? `retry:${requestKey}` : requestKey, variant, () =>
      tauriApi.thumbnailFor({ root, relativePath: photo.relativePath, variant, profile, cacheOnly: cacheOnly && !refresh, refresh }).then((thumbnailSource) => thumbnailSource ?? ""),
    );
    void request.promise.then((result) => {
      const nextSource = refresh ? refreshedUrl(result) : result;
      rememberThumbnailSource(variant, cacheKey, nextSource, request.generation);
      if (mounted) {
        setFailure(nextSource ? null : previewFailure(photo.extension, request.failure, cacheOnly && !refresh));
        setIsLoading(false);
        setSource(nextSource || null);
      }
    });
    return () => { mounted = false; request.release(); };
  }, [attempt, initialSource, initialError, cacheKey, cacheOnly, photo.extension, photo.relativePath, profile, requestKey, root, variant]);

  function handleError(event: SyntheticEvent<HTMLImageElement, Event>) {
    evictThumbnailSource(variant, cacheKey);
    setFailure(previewFailure(photo.extension, "display"));
    setIsLoading(false);
    setSource(null);
    onError?.(event);
  }

  if (failure) {
    const action = cacheOnly && !attempt ? "建立此張預覽" : "重試";
    return (
      <div className={`${className ?? ""} preview-failed`}>
        <span role="img" aria-label={`${photo.name} 的預覽無法載入`} title={failure.detail}>{failure.reason}</span>
        <small>{failure.detail}</small>
        <button
          type="button"
          className="preview-retry"
          aria-label={`${action}：${photo.name}`}
          aria-description={`${failure.reason}。${failure.detail}`}
          title={`${failure.reason} · ${failure.detail}`}
          onPointerDown={(event) => event.stopPropagation()}
          onDoubleClick={(event) => event.stopPropagation()}
          onClick={(event) => {
            event.stopPropagation();
            evictThumbnailSource(variant, cacheKey);
            setIsLoading(true);
            setFailure(null);
            setRetry({ key: requestKey, count: attempt + 1 });
          }}
        >
          <Icon name="refresh" /><span>{action}</span>
        </button>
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
            crossOrigin="anonymous"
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

  if (isVideoExtension(photo.extension)) {
    return (
      <video
        className={`${className ?? ""} media-video-preview${source ? "" : " is-loading"}`}
        data-preview-variant={variant}
        src={source ?? undefined}
        preload="metadata"
        muted={variant !== "original"}
        playsInline
        controls={variant === "original"}
        style={props.style}
        aria-label={props.alt ?? photo.name}
        onClick={variant === "original" ? (event) => event.stopPropagation() : undefined}
        onPointerDown={variant === "original" ? (event) => event.stopPropagation() : undefined}
        onError={() => {
          evictThumbnailSource(variant, cacheKey);
          setFailure(previewFailure(photo.extension, "display"));
          setIsLoading(false);
          setSource(null);
        }}
      />
    );
  }

  return <img {...props} crossOrigin={props.crossOrigin ?? "anonymous"} decoding={props.decoding ?? "async"} className={`${className ?? ""}${source ? "" : " is-loading"}`} data-preview-variant={variant} src={source ?? undefined} onError={handleError} />;
}
