import { useCallback, useEffect, useRef, useState } from "react";
import { tauriApi } from "../lib/tauriApi";
import type { DeliveryReportData } from "../components/dialogs/DeliveryReport";

export function useXmpWrites(root: string, includePeople: boolean, notify: (text: string) => void,
  report: (data: DeliveryReportData | null) => void) {
  const tail = useRef(Promise.resolve());
  const [lastFailure, setLastFailure] = useState<DeliveryReportData | null>(null);
  const pending = useRef(new Set<string>());
  const scheduled = useRef(false);
  const unresolved = useRef(new Map<string, string[]>());
  useEffect(() => { unresolved.current.clear(); setLastFailure(null); }, [root]);

  const enqueue = useCallback(function write(paths?: string[], background = false): Promise<void> {
    if (!root) return Promise.resolve();
    const work = tail.current.then(async () => {
      let failed: string[] = [];
      let retry = paths;
      let summary: string;
      try {
        const result = await tauriApi.syncXmpSidecars(root, paths, includePeople);
        failed = result.failed;
        if (result.retryPaths?.length) retry = result.retryPaths;
        summary = failed.length
          ? "XMP 已寫入 " + result.written + " 個，失敗 " + failed.length + " 個。圖庫決定仍保留。"
          : "已安全寫入／合併 " + result.written + " 個同目錄 .xmp（略過 " + result.skipped + " 張未修改）";
      } catch (e) {
        summary = "圖庫決定已保留，XMP 同步失敗。";
        failed = [String(e)];
      }
      // Do not drop older failed paths when another background save completes.
      if (!paths) unresolved.current.clear();
      else paths.forEach(path => unresolved.current.delete(path));
      if (retry && failed.length) retry.forEach(path => unresolved.current.set(path, failed));
      if (unresolved.current.size) {
        retry = [...unresolved.current.keys()];
        failed = [...new Set([...new Set(unresolved.current.values())].flat())];
        summary = "仍有 " + retry.length + " 張照片的 XMP 尚未完成，圖庫決定已保留。";
      }
      if (!failed.length) {
        setLastFailure(null);
        if (!background) notify(summary);
        return;
      }
      const problem = {title: "XMP 同步未完成", summary, errors: failed,
        action: retry?.length ? "重試失敗項目" : "重新同步",
        execute: async () => { report(null); await write(retry); }};
      setLastFailure(problem);
      if (!background) report(problem);
      else notify(summary + " 請在交付選單查看失敗清單。");
    });
    tail.current = work;
    return work;
  }, [root, includePeople, notify, report]);

  const queueXmp = useCallback((paths: string[]) => {
    paths.forEach(path => pending.current.add(path));
    if (scheduled.current) return;
    scheduled.current = true;
    void tail.current.then(() => {
      scheduled.current = false;
      const batch = [...pending.current];
      pending.current.clear();
      return enqueue(batch, true);
    });
  }, [enqueue]);

  async function flushXmp() {
    do { await tail.current; } while (scheduled.current);
    await tail.current;
  }
  return { queueXmp, flushXmp, syncInplaceXmp: () => enqueue(), lastFailure };
}
