import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { tauriApi } from "../lib/tauriApi";
import type { DeliveryReportData } from "../components/dialogs/DeliveryReport";

export function useXmpWrites(root: string, includePeople: boolean, notify: (text: string) => void,
  report: (data: DeliveryReportData | null) => void, autoXmp=false, ready=true) {
  const tail = useRef(Promise.resolve());
  const [lastFailure, setLastFailure] = useState<DeliveryReportData | null>(null);
  const pending = useRef(new Set<string>());
  const scheduled = useRef(false);
  const unresolved = useRef(new Map<string, string[]>());
  const generation = useRef(0);
  const whole = useRef(false);
  const pendingCount = () => whole.current ? Infinity : unresolved.current.size;
  const library = useRef(0);
  useLayoutEffect(() => {
    generation.current++;
    whole.current = false;
    pending.current.clear();
    unresolved.current.clear();
    scheduled.current = false;
    setLastFailure(null);
    return () => { library.current++; };
  }, [root]);

  const enqueue = useCallback(function write(paths?: string[], background = false): Promise<void> {
    if (!root) return Promise.resolve();
    generation.current++;
    const session = library.current;
    const work = tail.current.then(async () => {
      if (session !== library.current) return;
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
      if (session !== library.current) return;
      // Do not drop older failed paths when another background save completes.
      if (!paths) {unresolved.current.clear(); whole.current = !!failed.length && !retry?.length;}
      else paths.forEach(path => unresolved.current.delete(path));
      if (retry && failed.length) retry.forEach(path => unresolved.current.set(path, failed));
      if (unresolved.current.size) {
        retry = [...unresolved.current.keys()];
        failed = [...new Set([...new Set(unresolved.current.values())].flat())];
        summary = "仍有 " + retry.length + " 張照片的 XMP 尚未完成，圖庫決定已保留。";
      }
      if (whole.current) {
        retry = undefined;
        if (!failed.length) failed = ["仍有整批 XMP 待檢查"];
        summary = "整批 XMP 尚未完成，請重新核對。";
      }
      if (!failed.length) {
        setLastFailure(null);
        if (!background) notify(summary);
        return;
      }
      const problem = {title: "XMP 同步未完成", summary, errors: failed,
        action: retry?.length ? "重試失敗項目" : "重新同步",
        execute: async () => { if (session !== library.current) return; report(null); await write(retry); }};
      setLastFailure(problem);
      if (!background) report(problem);
      else notify(summary + " 請在交付選單查看失敗清單。");
    });
    tail.current = work;
    return work;
  }, [root, includePeople, notify, report]);

  const actions = useRef({enqueue,report,notify});
  actions.current = {enqueue,report,notify};
  useEffect(() => {
    if (!root || !ready) return;
    const version = generation.current;
    const session = library.current;
    let live = true;
    void tauriApi.handoffStatus(root, autoXmp).then(state => {
      if (!live || version !== generation.current || (!state.xmp.length && !state.bulk)) return;
      const errors = state.xmp.map(x => x.sidecar + " · " + x.error);
      if (state.bulk) errors.push(state.bulk);
      whole.current = !!state.bulk;
      for (const group of state.xmp) for (const path of group.paths) unresolved.current.set(path, errors);
      const paths = state.bulk ? undefined : [...unresolved.current.keys()];
      setLastFailure({title:"XMP 同步未完成", summary: state.bulk || paths!.length + " 張照片共 " + state.xmp.length + " 份側車檔待同步。",
        errors, action: paths ? "重試失敗項目" : "重新同步", execute:async () => {
          if (session !== library.current) return;
          actions.current.report(null);
          await actions.current.enqueue(paths);
        }});
    }).catch(error => { if(live) actions.current.notify("無法載入待同步清單 " + String(error)); });
    return () => { live = false; };
  }, [root,autoXmp,ready]);

  const queueXmp = useCallback((paths: string[]) => {
    paths.forEach(path => pending.current.add(path));
    if (scheduled.current) return;
    scheduled.current = true;
    const session = library.current;
    void tail.current.then(() => {
      if (session !== library.current) return;
      scheduled.current = false;
      const batch = [...pending.current];
      pending.current.clear();
      return enqueue(batch, true);
    });
  }, [enqueue]);

  async function flushXmp() {
    let current;
    do {
      current = tail.current;
      await current;
    } while (scheduled.current || current !== tail.current);
  }
  return { queueXmp, flushXmp, pendingCount, syncInplaceXmp: (paths?:string[]) => enqueue(paths), lastFailure };
}
