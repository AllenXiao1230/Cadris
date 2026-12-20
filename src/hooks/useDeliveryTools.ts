import type { DeliveryReportData } from "../components/dialogs/DeliveryReport";
import { useCallback, useEffect, useState, type MutableRefObject } from "react";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { tauriApi } from "../lib/tauriApi";
import type { CopyPicksProgress, CopyPicksResult, Photo } from "../types/photo";

type UseDeliveryToolsOptions = {
  root: string;
  current: Photo | undefined;
  report: (data: DeliveryReportData | null) => void;
  externalEditorPath: string;
  setExternalEditorPath: (path: string) => void;
  libraryGenerationRef: MutableRefObject<number>;
  rescanLibrary: (folder: string) => Promise<void>;
  setStatus: (message: string) => void;
  notify: (message: string, undo?: boolean) => void;
};

export function useDeliveryTools({
  root,
  current,
  report,
  externalEditorPath,
  setExternalEditorPath,
  libraryGenerationRef,
  rescanLibrary,
  setStatus,
  notify,
}: UseDeliveryToolsOptions) {
  const [copyPicksOpen, setCopyPicksOpen] = useState(false);
  const [copyingPicks, setCopyingPicks] = useState(false);
  const [copyPicksProgress, setCopyPicksProgress] = useState<CopyPicksProgress | null>(null);
  const [copyPicksResult, setCopyPicksResult] = useState<CopyPicksResult | null>(null);

  useEffect(() => {
    if (!root) {
      setCopyPicksProgress(null);
      return;
    }
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<CopyPicksProgress>("cadris://copy-picks-progress", (event) => {
      if (disposed || event.payload.root !== root) return;
      setCopyPicksProgress(event.payload);
    })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [root]);

  const openCopyPicks = useCallback(() => {
    setCopyPicksResult(null);
    setCopyPicksOpen(true);
  }, []);

  const exportLibrary = useCallback(
    async (format: "csv" | "json" | "xmp") => {
      if (!root) return;
      let destination: string | string[] | null = null;
      try {
        destination =
          format === "xmp"
            ? await open({ directory: true, multiple: false, title: "選擇新的 XMP 輸出資料夾" })
            : await save({
                title: "選擇匯出檔案位置",
                defaultPath: `cadris-decisions.${format}`,
                filters: [{ name: format.toUpperCase(), extensions: [format] }],
              });
      } catch {
        setStatus("無法開啟匯出位置對話框。");
        return;
      }
      if (typeof destination !== "string") return;
      try {
        await tauriApi.exportDecisions(root, format, destination);
        setStatus(
          format === "xmp"
            ? "已輸出 Lightroom 可讀的 XMP sidecar；原始照片未變更。"
            : "已輸出非破壞式決定清單。",
        );
      } catch (error) {
        notify(String(error));
        setStatus(String(error));
      }
    },
    [root, setStatus, notify],
  );

  const startCopyPicks = useCallback(
    async (params: { destination: string; relativePaths: string[]; preserveStructure: boolean }) => {
      if (!root || copyingPicks) return;
      const libGen = libraryGenerationRef.current;
      setCopyingPicks(true);
      setCopyPicksResult(null);
      setCopyPicksProgress(null);
      try {
        const result = await tauriApi.copyPicksToFolder(root, params);
        if (libraryGenerationRef.current !== libGen) return;
        setCopyPicksResult(result);
        const summary = `已複製 ${result.copied} 個檔案${result.skipped ? `、略過 ${result.skipped} 個相同檔` : ""}${result.renamed ? `、自動改名 ${result.renamed} 個` : ""}`;
        const status = result.failed.length ? summary + "，另有 " + result.failed.length + " 個檔案失敗，可從交付紀錄補傳。" : summary;
        setStatus(status);
        notify(status);
      } catch (error) {
        if (libraryGenerationRef.current === libGen) {
          const message = typeof error === "string" ? error : "無法複製精選照片至指定資料夾。";
          setStatus(message);
          notify(message);
        }
      } finally {
        if (libraryGenerationRef.current === libGen) setCopyingPicks(false);
      }
    },
    [copyingPicks, libraryGenerationRef, notify, root, setStatus],
  );

  async function showFeedback() {
    try {
      const generation = libraryGenerationRef.current;
      const data = await tauriApi.clientFeedback(root);
      if (!data || generation !== libraryGenerationRef.current) return;
      const batch = data.undoBatch;
      report({
        title: "已保存的客戶回覆",
        summary: "共 " + data.rows.length + " 筆，與攝影師的決定分開保存。",
        feedback: data,
        action: batch ? "撤銷最近一次匯入（" + data.undoCount + " 筆）" : undefined,
        execute: batch ? async () => {
          const restored = await tauriApi.clientFeedback(root, null, batch);
          if (!restored || generation !== libraryGenerationRef.current) return;
          report({ title: "已撤銷最近一次匯入", summary: "目前有 " + restored.rows.length + " 筆客戶回覆。", feedback: restored });
        } : undefined,
      });
    } catch (error) { notify(String(error)); }
  }

  const importExternalDecisions = useCallback(
    async (source: "xmp" | "finder" | "json") => {
      if (!root) return;
      let jsonPath: string | null = null;
      if (source === "json") {
        try {
          const picked = await open({
            directory: false,
            multiple: false,
            title: "選擇 Cadris JSON 決定清單",
            filters: [{ name: "JSON", extensions: ["json"] }],
          });
          if (typeof picked !== "string") return;
          jsonPath = picked;
        } catch {
          setStatus("無法開啟檔案選取對話框。");
          return;
        }
      }
      try {
        if (jsonPath) {
          const generation = libraryGenerationRef.current;
          const preview = await tauriApi.clientFeedback(root, jsonPath);
          if (generation !== libraryGenerationRef.current) return;
          if (preview) {
            const count = preview.rows.length;
            const changes = preview.rows.filter(row => row.changed).length;
            const save = async () => {
              const result = await tauriApi.clientFeedback(root, jsonPath, preview.token);
              if (!result || generation !== libraryGenerationRef.current) throw Error("回覆內容已變更，請重新匯入。");
              report(null);
              notify("已保存 " + changes + " 筆客戶回覆，原審片決定不變。");
            };
            report({
              title: "預覽客戶回覆", feedback: preview,
              summary:  "符合 " + count + " 筆，變更 " + changes + " 筆，找不到 " + preview.unmatched + " 筆，重複 " + preview.duplicate + " 筆。只更新客戶回覆，不改動你的星等、旗標與備註。",
              action: changes ? "保存客戶回覆" : undefined, execute: changes ? save : undefined,
            });
            return;
          }
        }
        const result = await tauriApi.importExternalDecisions({
          root,
          source,
          jsonPath,
          onlyUnreviewed: true,
        });
        await rescanLibrary(root);
        const summary = `已匯入 ${result.imported} 筆既有決定（略過 ${result.skipped} 張已審照片）`;
        setStatus(summary);
        notify(summary);
      } catch (error) {
        const message = typeof error === "string" ? error : "匯入既有決定失敗。";
        setStatus(message);
        notify(message);
      }
    },
    [notify, rescanLibrary, root, setStatus, report, libraryGenerationRef],
  );

  const chooseExternalEditor = useCallback(async () => {
    try {
      const picked = await open({ directory: false, multiple: false, title: "選擇外部修圖應用程式" });
      if (typeof picked === "string") {
        setExternalEditorPath(picked);
        notify("已設定外部編輯器");
      }
    } catch {
      setStatus("無法開啟應用程式選取對話框。");
    }
  }, [notify, setExternalEditorPath, setStatus]);

  const revealCurrentPhoto = useCallback(() => {
    if (!root || !current) return;
    void tauriApi.revealInFileManager(root, current.relativePath).catch(() => {
      setStatus("無法在檔案管理員顯示此照片。");
    });
  }, [current, root, setStatus]);

  const openCurrentInExternalEditor = useCallback(() => {
    if (!root || !current) return;
    void tauriApi
      .openInExternalEditor(root, current.relativePath, externalEditorPath || null)
      .catch((error) => {
        const message = typeof error === "string" ? error : "無法以外部編輯器開啟此照片。";
        setStatus(message);
        notify(message);
      });
  }, [current, externalEditorPath, notify, root, setStatus]);

  return {
    copyPicksOpen,
    setCopyPicksOpen,
    openCopyPicks,
    copyingPicks,
    copyPicksProgress,
    copyPicksResult,
    exportLibrary,
    startCopyPicks,
    showFeedback,
    importExternalDecisions,
    chooseExternalEditor,
    revealCurrentPhoto,
    openCurrentInExternalEditor,
  };
}
