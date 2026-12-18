import { useMemo, type Dispatch, type SetStateAction } from "react";
import type { CommandItem } from "../components/dialogs/CommandPalette";
import { emptyAdvancedFilter, themeLabels } from "../lib/constants";
import { isMacPlatform, shortcutLabel } from "../lib/format";
import type {
  AdvancedFilter,
  Decision,
  Photo,
  RecentLibrary,
  ShortcutMap,
  StackMode,
  Theme,
  View,
  Workspace,
} from "../types/photo";

type UseCommandPaletteItemsOptions = {
  workspace: Workspace;
  onSwitchWorkspace: (workspace: Workspace) => void;
  root: string;
  scanning: boolean;
  photosCount: number;
  current: Photo | undefined;
  comparisonCount: number;
  burstGroupCount: number;
  visualGroupCount: number;
  stackMode: StackMode;
  filmstripOpen: boolean;
  analyzingAi: boolean;
  aiAnalyzedCount: number;
  aiBestCount?: number;
  showClipping: boolean;
  showFocusPeaking: boolean;
  showAfOverlay?: boolean;
  settings: boolean;
  shortcuts: ShortcutMap;
  stats: { all: number; unreviewed: number; keep: number; reject: number };
  theme: Theme;
  recentLibraries: RecentLibrary[];
  setSettings: Dispatch<SetStateAction<boolean>>;
  setView: Dispatch<SetStateAction<View>>;
  setFilter: Dispatch<SetStateAction<"all" | Decision>>;
  setAdvancedFilter: Dispatch<SetStateAction<AdvancedFilter>>;
  setShowClipping: Dispatch<SetStateAction<boolean>>;
  setShowFocusPeaking: Dispatch<SetStateAction<boolean>>;
  setShowAfOverlay?: Dispatch<SetStateAction<boolean>>;
  setAiBatchDialogOpen: Dispatch<SetStateAction<boolean>>;
  openPeopleDialog?: () => void;
  peopleCount?: number;
  openIptcDialog?: () => void;
  openProofingPack?: () => void;
  ingestRunning?: boolean;
  liveIngest?: boolean;
  toggleLiveIngest?: () => void;
  setTheme: (theme: Theme) => void;
  openSettings: () => void;
  closeSettings: () => void;
  choose: () => Promise<void>;
  scan: (folder: string) => Promise<void>;
  openComparison: () => void;
  setStackMode: (mode: StackMode) => void;
  toggleFilmstrip: () => void;
  runAssistance: () => Promise<void>;
  addAiBestToComparison?: () => void;
  saveSnapshot: () => Promise<void>;
  reviewSync?: CommandItem;
  deliveryActions?: CommandItem[];
  openCopyPicks: () => void;
  syncInplaceXmp: () => Promise<void>;
  revealCurrentPhoto: () => void;
  openCurrentInExternalEditor: () => void;
  exportLibrary: (format: "csv" | "json" | "xmp") => Promise<void>;
  applySmartCollection: (value: string) => void;
  notify: (message: string, undo?: boolean) => void;
  openAnalyticsReport?: () => void;
  secondaryOpen?: boolean;
  toggleSecondaryDisplay?: () => void;
  semanticMode?: boolean;
  semanticReady?: boolean;
  semanticIndexedCount?: number;
  toggleSemanticMode?: () => void;
  indexSemanticLibrary?: () => Promise<void>;
  findSimilarCurrent?: () => void;
  checkForUpdates?: () => Promise<void>;
};

export function useCommandPaletteItems({
  workspace,
  onSwitchWorkspace,
  root,
  scanning,
  photosCount,
  current,
  comparisonCount,
  burstGroupCount,
  visualGroupCount,
  stackMode,
  filmstripOpen,
  analyzingAi,
  aiAnalyzedCount,
  aiBestCount = 0,
  showClipping,
  showFocusPeaking,
  showAfOverlay = false,
  settings,
  shortcuts,
  stats,
  theme,
  recentLibraries,
  setSettings,
  setView,
  setFilter,
  setAdvancedFilter,
  setShowClipping,
  setShowFocusPeaking,
  setShowAfOverlay,
  setAiBatchDialogOpen,
  openPeopleDialog,
  peopleCount = 0,
  openIptcDialog,
  openProofingPack,
  ingestRunning = false,
  liveIngest = false,
  toggleLiveIngest,
  setTheme,
  openSettings,
  closeSettings,
  choose,
  scan,
  openComparison,
  setStackMode,
  toggleFilmstrip,
  runAssistance,
  addAiBestToComparison,
  saveSnapshot,
  reviewSync,
  deliveryActions,
  openCopyPicks,
  syncInplaceXmp,
  revealCurrentPhoto,
  openCurrentInExternalEditor,
  exportLibrary,
  applySmartCollection,
  notify,
  openAnalyticsReport,
  secondaryOpen = false,
  toggleSecondaryDisplay,
  semanticMode = false,
  semanticReady = false,
  semanticIndexedCount = 0,
  toggleSemanticMode,
  indexSemanticLibrary,
  findSimilarCurrent,
  checkForUpdates,
}: UseCommandPaletteItemsOptions): CommandItem[] {
  return useMemo<CommandItem[]>(() => {
    const hasPhotos = photosCount > 0;
    const isMac = isMacPlatform();
    const actions: CommandItem[] = [
      {
        id: "action:open-folder",
        group: "圖庫",
        label: root ? "更換照片資料夾" : "開啟照片資料夾",
        disabled: scanning,
        keywords: "open folder library 資料夾 圖庫",
        onSelect: () => { onSwitchWorkspace("cull"); setSettings(false); void choose(); },
      },
      {
        id: "action:refresh",
        group: "圖庫",
        label: "重新整理目前圖庫",
        keywords: "refresh reload rescan 重新整理",
        disabled: !root || scanning,
        onSelect: () => { onSwitchWorkspace("cull"); setSettings(false); void scan(root); },
      },
      {
        id: "action:workspace-cull",
        group: "工作區",
        label: "切換至「選片」工作區",
        shortcut: isMac ? "⌘1" : "Ctrl+1",
        checked: workspace === "cull",
        keywords: "cull library workspace 選片 圖庫 工作區",
        onSelect: () => { onSwitchWorkspace("cull"); },
      },
      {
        id: "action:workspace-ingest",
        group: "工作區",
        label: ingestRunning ? "切換至「備份」工作區（執行中）" : "切換至「備份」工作區（記憶卡讀取）",
        shortcut: isMac ? "⌘2" : "Ctrl+2",
        checked: workspace === "ingest",
        keywords: "ingest card backup sd cfexpress rename import 記憶卡 讀卡 備份 工作區 重新命名",
        onSelect: () => { onSwitchWorkspace("ingest"); },
      },
      {
        id: "action:view-grid",
        group: "檢視",
        label: "切換至圖庫格狀檢視",
        shortcut: shortcutLabel(shortcuts.grid),
        keywords: "grid gallery 格狀 圖庫",
        disabled: !hasPhotos,
        onSelect: () => { setSettings(false); setView("grid"); },
      },
      {
        id: "action:view-loupe",
        group: "檢視",
        label: "切換至單張細節檢視",
        shortcut: shortcutLabel(shortcuts["toggle-view"]),
        keywords: "loupe single detail 單張",
        disabled: !current,
        onSelect: () => { setSettings(false); setView("loupe"); },
      },
      {
        id: "action:view-compare",
        group: "檢視",
        label: `開啟並排比較（${comparisonCount} 張）`,
        keywords: "compare side by side 並排 比較",
        disabled: comparisonCount < 2,
        onSelect: () => { setSettings(false); openComparison(); },
      },
      {
        id: "action:toggle-burst-collapse",
        group: "檢視",
        label: stackMode === "burst" ? "展開所有連拍堆疊" : `收合時間連拍堆疊（${burstGroupCount} 組）`,
        keywords: "burst stack collapse expand 連拍 堆疊",
        disabled: !burstGroupCount && stackMode !== "burst",
        onSelect: () => { setSettings(false); setStackMode(stackMode === "burst" ? "none" : "burst"); },
      },
      {
        id: "action:toggle-visual-stack",
        group: "檢視",
        label: stackMode === "visual"
          ? "展開視覺相似場景堆疊"
          : visualGroupCount > 0
            ? `收合視覺相似場景堆疊（${visualGroupCount} 組）`
            : "收合視覺相似場景堆疊",
        keywords: "visual similarity scene stack cluster 視覺 相似 場景 堆疊",
        disabled: !root || !hasPhotos,
        onSelect: () => { setSettings(false); setStackMode(stackMode === "visual" ? "none" : "visual"); },
      },
      {
        id: "action:toggle-filmstrip",
        group: "檢視",
        label: filmstripOpen ? "隱藏單張底部底片帶" : "顯示單張底部底片帶",
        shortcut: shortcutLabel(shortcuts["toggle-filmstrip"]),
        keywords: "filmstrip strip loupe 底片帶",
        disabled: !hasPhotos,
        onSelect: () => { setSettings(false); setView("loupe"); toggleFilmstrip(); },
      },
      {
        id: "action:run-ai",
        group: "AI 工具",
        label: "執行本機 AI 評分分析",
        keywords: "ai analyze quality score 評分",
        disabled: !root || !hasPhotos || analyzingAi,
        onSelect: () => { void runAssistance(); },
      },
      {
        id: "action:ai-batch-apply",
        group: "AI 工具",
        label: "依 AI 建議套用旗標（預覽）",
        keywords: "ai batch apply keep reject 批次 套用",
        disabled: !root || aiAnalyzedCount === 0,
        onSelect: () => { setSettings(false); setAiBatchDialogOpen(true); },
      },
      ...(addAiBestToComparison
        ? [{
            id: "action:ai-best-compare",
            group: "AI 工具",
            label: aiBestCount > 0 ? `AI 最佳加入比較（${aiBestCount}）` : "AI 最佳加入比較",
            keywords: "ai best compare 推薦 比較",
            disabled: !root || aiBestCount === 0,
            onSelect: () => { setSettings(false); addAiBestToComparison(); },
          }]
        : []),
      ...(openPeopleDialog
        ? [{
            id: "action:people-vip",
            group: "AI 工具",
            label: peopleCount > 0 ? `人物聚類與 VIP 主角（${peopleCount} 位）` : "人物聚類與 VIP 主角",
            keywords: "people face vip person cluster 人物 人臉 主角",
            disabled: !root || !hasPhotos,
            onSelect: () => { setSettings(false); openPeopleDialog(); },
          }]
        : []),
      ...(setShowAfOverlay
        ? [{
            id: "action:toggle-af-overlay",
            group: "檢視",
            label: showAfOverlay ? "關閉相機 AF 對焦點疊層" : "顯示相機 AF 對焦點疊層",
            shortcut: shortcutLabel(shortcuts["toggle-af-overlay"]),
            keywords: "af focus point overlay makernote 對焦點 相機",
            disabled: !current,
            onSelect: () => { setSettings(false); setView("loupe"); setShowAfOverlay((v) => !v); },
          }]
        : []),
      {
        id: "action:toggle-clipping",
        group: "檢視",
        label: showClipping ? "關閉過曝／死黑警示" : "開啟過曝／死黑警示",
        shortcut: shortcutLabel(shortcuts["toggle-clipping"]),
        keywords: "clipping highlight shadow exposure 過曝 死黑 溢位",
        disabled: !current,
        onSelect: () => { setSettings(false); setView("loupe"); setShowClipping((v) => !v); },
      },
      {
        id: "action:toggle-focus-peaking",
        group: "檢視",
        label: showFocusPeaking ? "關閉對焦峰值" : "開啟對焦峰值",
        shortcut: shortcutLabel(shortcuts["toggle-focus-peaking"]),
        keywords: "focus peaking sharpness 對焦 峰值",
        disabled: !current,
        onSelect: () => { setSettings(false); setView("loupe"); setShowFocusPeaking((v) => !v); },
      },
      ...(toggleLiveIngest
        ? [{
            id: "action:toggle-live-ingest",
            group: "圖庫",
            label: liveIngest ? "停止棚拍即時追隨（Live Ingest）" : "開啟棚拍即時追隨（Live Ingest）",
            keywords: "live ingest tether studio auto follow latest 棚拍 即時 追隨 連線",
            disabled: !root,
            onSelect: () => { setSettings(false); toggleLiveIngest(); },
          }]
        : []),
      {
        id: "action:snapshot",
        group: "圖庫",
        label: "建立可攜決定快照",
        keywords: "snapshot backup 快照",
        disabled: !root || !hasPhotos,
        onSelect: () => { void saveSnapshot(); },
      },
      ...(openIptcDialog
        ? [{
            id: "action:iptc-catalog",
            group: "交付",
            label: "IPTC 關鍵字範本、Code Replacement 與自動標籤…",
            keywords: "iptc keyword template code replacement tag xmp 關鍵字 範本 代換 自動標籤",
            disabled: !root || !hasPhotos,
            onSelect: () => { setSettings(false); openIptcDialog(); },
          }]
        : []),
      ...(reviewSync ? [reviewSync] : []),
      ...(deliveryActions ?? []),
      {
        id: "action:copy-picks",
        group: "交付",
        label: "複製精選照片至資料夾…",
        keywords: "copy picks export deliver 複製 精選 交片",
        disabled: !root || !hasPhotos,
        onSelect: () => { setSettings(false); openCopyPicks(); },
      },
      ...(openProofingPack
        ? [{
            id: "action:proofing-pack",
            group: "交付",
            label: "匯出離線客戶挑片包（浮水印 HTML）…",
            keywords: "proofing client html watermark offline export 挑片 客戶 浮水印 離線",
            disabled: !root || !hasPhotos,
            onSelect: () => { setSettings(false); openProofingPack(); },
          }]
        : []),
      {
        id: "action:sync-xmp-inplace",
        group: "交付",
        label: "寫入同目錄 .xmp Sidecar（安全合併）",
        keywords: "xmp sidecar lightroom capture one 同步 合併",
        disabled: !root || !hasPhotos,
        onSelect: () => { void syncInplaceXmp(); },
      },
      {
        id: "action:reveal-current",
        group: "圖庫",
        label: isMacPlatform() ? "在 Finder 中顯示目前照片" : "在檔案總管中顯示目前照片",
        shortcut: isMacPlatform() ? "⌘R" : "Ctrl+R",
        keywords: "reveal finder explorer show file 顯示 檔案",
        disabled: !root || !current,
        onSelect: revealCurrentPhoto,
      },
      {
        id: "action:open-external-editor",
        group: "圖庫",
        label: "以外部修圖軟體開啟目前照片",
        shortcut: isMacPlatform() ? "⌘E" : "Ctrl+E",
        keywords: "edit external lightroom photoshop capture one 編輯器",
        disabled: !root || !current,
        onSelect: openCurrentInExternalEditor,
      },
      {
        id: "action:export-csv",
        group: "交付",
        label: "匯出決定清單（CSV）",
        keywords: "export csv 匯出",
        disabled: !root || !hasPhotos,
        onSelect: () => { void exportLibrary("csv"); },
      },
      {
        id: "action:export-json",
        group: "交付",
        label: "匯出決定清單（JSON）",
        keywords: "export json 匯出",
        disabled: !root || !hasPhotos,
        onSelect: () => { void exportLibrary("json"); },
      },
      {
        id: "action:export-xmp",
        group: "交付",
        label: "匯出 Lightroom XMP Sidecar",
        keywords: "export xmp lightroom sidecar 匯出",
        disabled: !root || !hasPhotos,
        onSelect: () => { void exportLibrary("xmp"); },
      },
      ...(openAnalyticsReport
        ? [{
            id: "action:analytics-report",
            group: "交付",
            label: "開啟審片統計與交片報告",
            keywords: "analytics stats report summary 統計 報告 交片",
            disabled: !root || !hasPhotos,
            onSelect: () => { setSettings(false); openAnalyticsReport(); },
          }]
        : []),
      ...(toggleSecondaryDisplay
        ? [{
            id: "action:toggle-secondary-display",
            group: "檢視",
            label: secondaryOpen ? "關閉雙螢幕審片預覽視窗" : "開啟雙螢幕審片預覽視窗",
            keywords: "dual monitor secondary display window 雙螢幕 第二視窗",
            disabled: !root,
            onSelect: () => { toggleSecondaryDisplay(); },
          }]
        : []),
      ...(toggleSemanticMode
        ? [{
            id: "action:toggle-semantic-search",
            group: "AI 工具",
            label: semanticMode ? "切換回檔名／EXIF 搜尋" : "切換至離線多語語意搜尋（SigLIP 2）",
            keywords: "semantic siglip2 clip ai search 語意 搜尋",
            disabled: !root || !hasPhotos,
            onSelect: () => { setSettings(false); toggleSemanticMode(); },
          }]
        : []),
      ...(findSimilarCurrent
        ? [{
            id: "action:find-similar",
            group: "AI 工具",
            label: "找相似照片（以目前照片搜尋）",
            keywords: "find similar visual match 找相似 相似照片 以圖找圖",
            disabled: !root || !current || semanticIndexedCount < 1,
            onSelect: () => { setSettings(false); findSimilarCurrent(); },
          }]
        : []),
      ...(indexSemanticLibrary
        ? [{
            id: "action:index-semantic-library",
            group: "AI 工具",
            label: "建立圖庫離線語意索引（SigLIP 2）",
            keywords: "semantic siglip2 clip index embedding 語意 索引",
            disabled: !root || !hasPhotos || !semanticReady,
            onSelect: () => { void indexSemanticLibrary(); },
          }]
        : []),
      ...(checkForUpdates
        ? [{
            id: "action:check-updates",
            group: "外觀",
            label: "檢查 Cadris 版本更新",
            keywords: "update release version check 更新 版本",
            onSelect: () => { void checkForUpdates(); },
          }]
        : []),
      {
        id: "action:settings",
        group: "外觀",
        label: settings ? "關閉設定" : "開啟設定與快捷鍵",
        keywords: "settings preferences shortcuts theme 設定 快捷鍵",
        onSelect: () => { if (settings) closeSettings(); else openSettings(); },
      },
    ];

    const filters: CommandItem[] = [
      { id: "filter:all", group: "篩選", label: `全部照片（${stats.all}）`, keywords: "all filter 全部", disabled: !hasPhotos, onSelect: () => { setSettings(false); setFilter("all"); setAdvancedFilter(emptyAdvancedFilter); } },
      { id: "filter:unreviewed", group: "篩選", label: `僅顯示未審（${stats.unreviewed}）`, keywords: "unreviewed pending 未審", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("unreviewed"); } },
      { id: "filter:keep", group: "篩選", label: `僅顯示保留（${stats.keep}）`, keywords: "keep picks 保留", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("keep"); } },
      { id: "filter:reject", group: "篩選", label: `僅顯示淘汰（${stats.reject}）`, keywords: "reject 淘汰", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("reject"); } },
      { id: "smart:burst", group: "智慧集合", label: "智慧集合：僅顯示連拍照片", keywords: "burst smart 連拍", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("burst"); } },
      { id: "smart:pair", group: "智慧集合", label: "智慧集合：僅顯示 RAW 配對照片", keywords: "raw jpeg pair 配對", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("pair"); } },
      { id: "smart:rated", group: "智慧集合", label: "智慧集合：已評等照片（1–5 星）", keywords: "rated stars 星等", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("rated"); } },
      { id: "smart:ai-best", group: "智慧集合", label: "智慧集合：AI 推薦最佳照片", keywords: "ai best recommended 推薦", disabled: !hasPhotos, onSelect: () => { setSettings(false); applySmartCollection("ai-best"); } },
    ];

    const themeCommands: CommandItem[] = (Object.entries(themeLabels) as [Theme, string][]).map(([nextTheme, label]) => ({
      id: `theme:${nextTheme}`,
      group: "主題",
      label: `切換主題：${label}`,
      checked: theme === nextTheme,
      subtitle: theme === nextTheme ? "目前使用" : undefined,
      keywords: `theme appearance ${nextTheme} ${label} 主題 外觀`,
      onSelect: () => { setTheme(nextTheme); notify(`已切換至「${label}」主題`); },
    }));

    const recentCommands: CommandItem[] = recentLibraries.map((entry) => ({
      id: `recent:${entry.path}`,
      group: "最近開啟的圖庫",
      label: entry.name,
      disabled: scanning,
      subtitle: `${entry.reviewedCount} / ${entry.totalCount} · ${entry.path}`,
      keywords: `recent library folder ${entry.name} ${entry.path} 最近`,
      onSelect: () => { onSwitchWorkspace("cull"); void scan(entry.path); },
    }));

    if (workspace === "ingest") {
      return [...actions.filter(item => item.group === "工作區" || item.id === "action:open-folder" ||
        item.id === "action:settings" || item.id === "action:check-updates"), ...themeCommands, ...recentCommands];
    }
    return [...actions, ...filters, ...themeCommands, ...recentCommands];
  }, [
    aiAnalyzedCount,
    aiBestCount,
    addAiBestToComparison,
    analyzingAi,
    applySmartCollection,
    burstGroupCount,
    choose,
    closeSettings,
    comparisonCount,
    current,
    exportLibrary,
    filmstripOpen,
    findSimilarCurrent,
    notify,
    openComparison,
    reviewSync,
    deliveryActions,
    openCopyPicks,
    openCurrentInExternalEditor,
    openSettings,
    photosCount,
    recentLibraries,
    revealCurrentPhoto,
    root,
    runAssistance,
    saveSnapshot,
    scan,
    scanning,
    setAdvancedFilter,
    setAiBatchDialogOpen,
    setFilter,
    setSettings,
    setShowClipping,
    setShowFocusPeaking,
    setStackMode,
    setTheme,
    setView,
    settings,
    shortcuts,
    showClipping,
    showFocusPeaking,
    stackMode,
    stats.all,
    stats.keep,
    stats.reject,
    stats.unreviewed,
    syncInplaceXmp,
    theme,
    toggleFilmstrip,
    visualGroupCount,
    openAnalyticsReport,
    openProofingPack,
    secondaryOpen,
    toggleSecondaryDisplay,
    semanticIndexedCount,
    semanticMode,
    semanticReady,
    toggleSemanticMode,
    indexSemanticLibrary,
    checkForUpdates,
    liveIngest,
    toggleLiveIngest,
    showAfOverlay,
    setShowAfOverlay,
    openPeopleDialog,
    peopleCount,
    openIptcDialog,
    workspace,
    onSwitchWorkspace,
    ingestRunning,
  ]);
}
