import { useEffect, useRef, useState } from "react";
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

export function Crumbs({ root, dir, navigate }: {
  root: string; dir: string; navigate: (path: string) => void;
}) {
  const parts = dir ? dir.split("/") : [];
  return <div className="backup-crumbs">
    {[root, ...parts].map((name, index) => <button key={index} title={name}
      aria-current={index === parts.length ? "location" : undefined}
      onClick={() => navigate(parts.slice(0, index).join("/"))}>{name}</button>)}
  </div>;
}

export function Thumb({ path }: { path: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let generation = 0;
    const observer = new IntersectionObserver(([entry]) => {
      const ticket = ++generation;
      if (!entry.isIntersecting) {
        setUrl(null);
        return;
      }
      void tauriApi.ingestPreviewUrl(path).then(value => {
        if (ticket === generation) setUrl(value);
      }).catch(() => {});
    });
    observer.observe(ref.current!);
    return () => { generation++; observer.disconnect(); };
  }, [path]);
  return <span className="backup-thumb" ref={ref}>
    {url ? <img alt="" src={url} onError={() => setUrl(null)} /> : "◇"}
  </span>;
}
