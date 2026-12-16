import { useCallback, useEffect, useState, type MutableRefObject } from "react";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { tauriApi } from "../lib/tauriApi";
import type { CopyPicksProgress, CopyPicksResult, Photo } from "../types/photo";

type UseDeliveryToolsOptions = {
  root: string;
  current: Photo | undefined;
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
      } catch {
        setStatus("無法匯出決定清單。XMP 需要選擇一個尚不存在的新資料夾。");
      }
    },
    [root, setStatus],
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
        setStatus(summary);
        notify(summary);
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

  const syncInplaceXmp = useCallback(async (includeNamedPeople = false) => {
    if (!root) return;
    try {
      const result = await tauriApi.syncXmpSidecars(root, undefined, includeNamedPeople);
      const summary = `已安全寫入／合併 ${result.written} 個同目錄 .xmp（略過 ${result.skipped} 張未修改）`;
      setStatus(summary);
      notify(summary);
    } catch {
      setStatus("無法寫入同目錄 .xmp，請確認圖庫資料夾具寫入權限。");
    }
  }, [notify, root, setStatus]);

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
    [notify, rescanLibrary, root, setStatus],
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
    syncInplaceXmp,
    importExternalDecisions,
    chooseExternalEditor,
    revealCurrentPhoto,
    openCurrentInExternalEditor,
  };
}
