import { useLayoutEffect, useRef, type Dispatch, type SetStateAction } from "react";
import { shortcutGroups } from "../lib/constants";
import { normalizeShortcut, shortcutLabel } from "../lib/format";
import type { ColorLabel, Decision, ShortcutAction, ShortcutMap, View, Workspace } from "../types/photo";

type UsePhotoKeyboardOptions = {
  workspace: Workspace;
  onSwitchWorkspace: (workspace: Workspace) => void;
  editingShortcut: ShortcutAction | null;
  setEditingShortcut: Dispatch<SetStateAction<ShortcutAction | null>>;
  shortcuts: ShortcutMap;
  setShortcuts: Dispatch<SetStateAction<ShortcutMap>>;
  setShortcutStatus: Dispatch<SetStateAction<string>>;
  settings: boolean;
  onCloseSettings: () => void;
  commandPaletteOpen: boolean;
  modalOpen: boolean;
  onToggleCommandPalette: () => void;
  onToggleFilmstrip: () => void;
  onToggleClipping: () => void;
  onToggleFocusPeaking: () => void;
  onToggleAfOverlay: () => void;
  onCycleFaceFocus: () => void;
  onExpandActiveBurst: () => boolean;
  selection: string[];
  setSelection: Dispatch<SetStateAction<string[]>>;
  setSelectionAnchor: Dispatch<SetStateAction<number | null>>;
  selectAll: () => void;
  view: View;
  setView: Dispatch<SetStateAction<View>>;
  hasCurrent: boolean;
  resetLoupe: () => void;
  toggleLoupeDetail: () => void;
  setCompareZoom: Dispatch<SetStateAction<boolean>>;
  setComparePan: Dispatch<SetStateAction<{ x: number; y: number }>>;
  move: (direction: number) => void;
  moveVertical: (rows: number) => void;
  toggleComparison: () => void;
  decision: (decision: Decision, fromShortcut?: boolean) => Promise<void>;
  rating: (rating: number, fromShortcut?: boolean) => Promise<void>;
  colorLabel: (color: ColorLabel) => Promise<void>;
  onRevealCurrent: () => void;
  onOpenExternalEditor: () => void;
  undo: () => Promise<void>;
  gridSize: number;
  setGridSize: Dispatch<SetStateAction<number>>;
  notify: (message: string) => void;
};

export function usePhotoKeyboard(initialOptions: UsePhotoKeyboardOptions) {
  const optionsRef = useRef(initialOptions);
  optionsRef.current = initialOptions;

  useLayoutEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (event.isComposing || event.key === "Process") return;
      const options = optionsRef.current;
      if ((event.metaKey || event.ctrlKey) && !event.altKey && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (!options.modalOpen) options.onToggleCommandPalette();
        return;
      }
      if ((event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey && !options.editingShortcut) {
        const keyLower = event.key.toLowerCase();
        if (keyLower === "1" && !options.modalOpen && !options.commandPaletteOpen) {
          event.preventDefault();
          options.onSwitchWorkspace("cull");
          return;
        }
        if ((keyLower === "2" || keyLower === "i") && !options.modalOpen && !options.commandPaletteOpen) {
          event.preventDefault();
          options.onSwitchWorkspace("ingest");
          return;
        }
      }
      if (options.commandPaletteOpen || options.modalOpen) return;
      const target = event.target;
      if (options.editingShortcut) {
        event.preventDefault();
        const pressed = normalizeShortcut(event.key);
        if (pressed === "Escape") { options.setEditingShortcut(null); options.setShortcutStatus("已取消設定快捷鍵。"); return; }
        if (["Meta", "Control", "Alt", "Shift"].includes(pressed)) return;
        const conflict = Object.entries(options.shortcuts).find(([action, value]) => action !== options.editingShortcut && value === pressed);
        if (conflict) {
          const name = shortcutGroups.flatMap((group) => group.actions).find((item) => item.action === conflict[0])?.label;
          options.setShortcutStatus(`「${shortcutLabel(pressed)}」已用於「${name}」。請選擇其他按鍵。`);
          return;
        }
        const label = shortcutGroups.flatMap((group) => group.actions).find((item) => item.action === options.editingShortcut)?.label;
        options.setShortcuts((current) => ({ ...current, [options.editingShortcut!]: pressed }));
        options.setShortcutStatus(`已將「${label}」設為「${shortcutLabel(pressed)}」。`);
        options.setEditingShortcut(null);
        return;
      }
      if (options.settings) {
        if (event.key === "Escape" && !event.defaultPrevented) {
          event.preventDefault();
          options.onCloseSettings();
        }
        return;
      }
      if (options.workspace !== "cull") {
        return;
      }
      if (
        target instanceof HTMLElement &&
        target.closest("input,textarea,select,summary,button:not([role='option']),a,[contenteditable]")
      ) {
        return;
      }
      if ((event.metaKey || event.ctrlKey) && !event.shiftKey && !event.altKey) {
        const lowered = event.key.toLowerCase();
        if (lowered === "z") {
          event.preventDefault();
          void options.undo();
          return;
        }
        if (lowered === "a" && options.view === "grid") {
          event.preventDefault();
          options.selectAll();
          return;
        }
        if (lowered === "r" && options.hasCurrent) {
          event.preventDefault();
          options.onRevealCurrent();
          return;
        }
        if (lowered === "e" && options.hasCurrent) {
          event.preventDefault();
          options.onOpenExternalEditor();
          return;
        }
      }
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      const pressed = normalizeShortcut(event.key);
      if (pressed === "Escape") {
        if (options.selection.length) {
          event.preventDefault();
          options.setSelection([]);
          options.setSelectionAnchor(null);
          options.notify("已清除選取");
          return;
        }
        if (options.view !== "grid") {
          event.preventDefault();
          options.setView("grid");
          options.resetLoupe();
          options.notify("Esc　圖庫檢視");
          return;
        }
      }
      if (pressed === options.shortcuts.previous) { event.preventDefault(); options.move(-1); options.notify(`${shortcutLabel(pressed)}　上一張`); return; }
      if (pressed === options.shortcuts.next) { event.preventDefault(); options.move(1); options.notify(`${shortcutLabel(pressed)}　下一張`); return; }
      if (options.view === "grid" && pressed === "ArrowUp") { event.preventDefault(); options.moveVertical(-1); return; }
      if (options.view === "grid" && pressed === "ArrowDown") { event.preventDefault(); options.moveVertical(1); return; }
      if (options.view === "grid" && pressed === "Enter") {
        if (options.onExpandActiveBurst()) {
          event.preventDefault();
          return;
        }
      }
      if (pressed === options.shortcuts["toggle-filmstrip"] && options.view === "loupe") {
        event.preventDefault();
        options.onToggleFilmstrip();
        return;
      }
      if (pressed === options.shortcuts["toggle-clipping"] && options.view === "loupe") {
        event.preventDefault();
        options.onToggleClipping();
        return;
      }
      if (pressed === options.shortcuts["toggle-focus-peaking"] && options.view === "loupe") {
        event.preventDefault();
        options.onToggleFocusPeaking();
        return;
      }
      if (pressed === options.shortcuts["toggle-af-overlay"] && options.view === "loupe") {
        event.preventDefault();
        options.onToggleAfOverlay();
        return;
      }
      if (pressed === options.shortcuts["cycle-face-focus"] && options.view === "loupe") {
        event.preventDefault();
        options.onCycleFaceFocus();
        return;
      }
      if (pressed === options.shortcuts["toggle-view"]) {
        event.preventDefault();
        if (options.view === "grid" && options.hasCurrent) { options.setView("loupe"); options.notify(`${shortcutLabel(pressed)}　單張檢視`); }
        else if (options.view === "loupe") { options.toggleLoupeDetail(); options.notify(`${shortcutLabel(pressed)}　切換原始像素細節`); }
        else if (options.view === "compare") { options.setCompareZoom((value) => !value); options.setComparePan({ x: 0, y: 0 }); options.notify(`${shortcutLabel(pressed)}　同步細節縮放`); }
        return;
      }
      if (pressed === options.shortcuts.grid) { event.preventDefault(); options.setView("grid"); options.resetLoupe(); options.notify(`${shortcutLabel(pressed)}　圖庫檢視`); return; }
      if (pressed === options.shortcuts["compare-toggle"]) { event.preventDefault(); options.toggleComparison(); return; }
      if (pressed === options.shortcuts.keep) { void options.decision("keep", true); return; }
      if (pressed === options.shortcuts.reject) { void options.decision("reject", true); return; }
      if (pressed === options.shortcuts.unreviewed) { void options.decision("unreviewed", true); return; }
      const ratingAction = (["rating-0", "rating-1", "rating-2", "rating-3", "rating-4", "rating-5"] as const).find((action) => pressed === options.shortcuts[action]);
      if (ratingAction) { void options.rating(Number(ratingAction.slice(-1)), true); return; }
      const colorAction = (["color-red", "color-yellow", "color-blue", "color-purple"] as const).find((action) => pressed === options.shortcuts[action]);
      if (colorAction) {
        void options.colorLabel(colorAction.replace("color-", "") as ColorLabel);
        return;
      }
      const isZoomIn = pressed === options.shortcuts["zoom-in"] || (options.shortcuts["zoom-in"] === "=" && pressed === "+");
      const isZoomOut = pressed === options.shortcuts["zoom-out"];
      if (options.view === "grid" && (isZoomOut || isZoomIn)) {
        event.preventDefault();
        const next = Math.max(120, Math.min(340, options.gridSize + (isZoomIn ? 20 : -20)));
        options.setGridSize(next);
        options.notify(`${shortcutLabel(pressed)}　圖庫縮放 ${next}px`);
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
}
