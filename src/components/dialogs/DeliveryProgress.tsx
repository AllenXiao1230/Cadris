import { useEffect, useState } from "react";
import { tauriApi } from "../../lib/tauriApi";

export function DeliveryProgress({ root }: { root: string }) {
  const [progress, setProgress] = useState<Awaited<ReturnType<typeof tauriApi.deliveryProgress>>>();
  const [pausing, setPausing] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let closed = false;
    let timer: number;
    async function tick() {
      const info = await tauriApi.deliveryProgress(root).catch(() => null);
      if (closed) return;
      if (info?.total) setProgress(info);
      timer = window.setTimeout(tick, 900);
    }
    void tick();
    return () => { closed = true; window.clearTimeout(timer); };
  }, [root]);
  return <div className="cd-progress" role="status">
    <span>{pausing ? "目前檔案處理完畢後暫停…" : progress
      ? "已備妥 " + progress.ready + " / " + progress.total + " 個檔案，失敗 " + progress.failed + " 個"
      : "正在核對交付內容…"}</span>
    {progress && <progress aria-label="交付進度" max={progress.total} value={progress.ready} />}
    <button type="button" disabled={pausing} onClick={() => {
      setPausing(true);
      setError("");
      void tauriApi.pauseDelivery(root).catch(e => { setError(String(e)); setPausing(false); });
    }}>暫停交付</button>
    {error && <span role="alert">{error}</span>}
  </div>;
}
