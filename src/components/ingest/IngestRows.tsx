import { useEffect, useRef, useState } from "react";
import { acquireThumbnail } from "../../lib/thumbnailCache";
import { tauriApi } from "../../lib/tauriApi";

export function statusBadgeText(status: string): string {
  switch (status) {
    case "copy":
      return "備份";
    case "conflict-renamed":
      return "防碰撞改名";
    case "skip-ledger":
      return "已備份略過";
    case "skip-dual-slot":
      return "雙卡槽去重";
    default:
      return status;
  }
}

export function Crumbs({ root, dir, navigate, disabled }: {
  root: string; dir: string; disabled?: boolean; navigate: (path: string) => void;
}) {
  const parts = dir ? dir.split("/") : [];
  return <div className="backup-crumbs">
    {[root, ...parts].map((name, index) => <button key={index} disabled={disabled} title={name}
      aria-current={index === parts.length ? "location" : undefined}
      onClick={() => navigate(parts.slice(0, index).join("/"))}>{name}</button>)}
  </div>;
}

export function Thumb({ path }: { path: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let generation = 0;
    let release: (() => void) | undefined;
    const observer = new IntersectionObserver(([entry]) => {
      release?.();
      const ticket = ++generation;
      if (!entry.isIntersecting) {
        setUrl(null);
        return;
      }
      const request = acquireThumbnail("ingest:" + path, "grid", async () => (await tauriApi.ingestPreviewUrl(path)) ?? "");
      release = request.release;
      void request.promise.then(value => {
        if (ticket === generation) setUrl(value);
      });
    });
    observer.observe(ref.current!);
    return () => { generation++; release?.(); observer.disconnect(); };
  }, [path]);
  return <span className="backup-thumb" ref={ref}>
    {url ? <img alt="" crossOrigin="anonymous" src={url} onError={() => setUrl(null)} /> : "◇"}
  </span>;
}
