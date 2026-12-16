import { useDialogFocus } from "../../hooks/useDialogFocus";
import { useEffect, useMemo, useRef, useState } from "react";
import { GLASS_DIALOG_OPTICS } from "../../lib/glassOptics";
import { GlassLayer } from "../liquid-glass/glass-layer";

export type CommandItem = {
  id: string;
  group: string;
  label: string;
  subtitle?: string;
  shortcut?: string;
  keywords?: string;
  disabled?: boolean;
  checked?: boolean;
  onSelect: () => void;
};

type CommandPaletteProps = {
  open: boolean;
  commands: CommandItem[];
  onClose: () => void;
};

export function CommandPalette({ open, commands, onClose }: CommandPaletteProps) {
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const dialogRef = useDialogFocus(open, onClose);
  const listRef = useRef<HTMLDivElement>(null);

  const filtered = useMemo(() => {
    const terms = query.trim().toLocaleLowerCase().split(/\s+/).filter(Boolean);
    const available = commands.filter((command) => !command.disabled);
    if (!terms.length) return available;
    return available.filter((command) => {
      const haystack = `${command.group} ${command.label} ${command.subtitle ?? ""} ${command.keywords ?? ""}`.toLocaleLowerCase();
      return terms.every((term) => haystack.includes(term));
    });
  }, [commands, query]);

  useEffect(() => {
    if (!open) return;
    setQuery("");
    setActiveIndex(0);
  }, [open]);

  useEffect(() => {
    setActiveIndex(0);
  }, [query]);

  useEffect(() => {
    if (!open) return;
    const item = listRef.current?.querySelector<HTMLButtonElement>(`[data-command-index="${activeIndex}"]`);
    if (typeof item?.scrollIntoView === "function") item.scrollIntoView({ block: "nearest" });
  }, [activeIndex, open]);

  if (!open) return null;

  function runCommand(command?: CommandItem) {
    if (!command || command.disabled) return;
    onClose();
    command.onSelect();
  }

  const activeOptionId = filtered[activeIndex] ? `command-palette-option-${activeIndex}` : undefined;

  return (
    <div
      className="command-palette-backdrop"
      role="presentation"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className="command-palette-dialog"
        data-glass-host=""
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label="命令面板"
        onKeyDown={(event) => {
          if (event.nativeEvent.isComposing) return;
          if (event.key === "ArrowDown") {
            event.preventDefault();
            setActiveIndex((index) => (filtered.length ? (index + 1) % filtered.length : 0));
            return;
          }
          if (event.key === "ArrowUp") {
            event.preventDefault();
            setActiveIndex((index) => (filtered.length ? (index - 1 + filtered.length) % filtered.length : 0));
            return;
          }
          if (event.key === "Enter") {
            event.preventDefault();
            runCommand(filtered[activeIndex]);
          }
        }}
      >
        <GlassLayer material="clear" blur={5} tint={0.76} swell={false} pull={false} optics={GLASS_DIALOG_OPTICS} />
        <div className="command-palette-search">
          <input
            type="text"
            role="combobox"
            aria-expanded={true}
            aria-controls="command-palette-listbox"
            aria-autocomplete="list"
            aria-activedescendant={activeOptionId}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="輸入指令、篩選條件、主題或最近圖庫…"
            aria-label="搜尋指令"
          />
          <kbd>Esc</kbd>
        </div>
        <div className="command-palette-list" id="command-palette-listbox" ref={listRef} role="listbox" aria-label="指令清單">
          {filtered.length === 0 ? (
            <p className="command-palette-empty">找不到符合「{query}」的指令。</p>
          ) : (
            filtered.map((command, index) => (
              <button
                key={command.id}
                id={`command-palette-option-${index}`}
                type="button"
                role="option"
                tabIndex={-1}
                aria-selected={index === activeIndex}
                data-command-index={index}
                className={index === activeIndex ? "command-palette-item active" : "command-palette-item"}
                onMouseEnter={() => setActiveIndex(index)}
                onClick={() => runCommand(command)}
              >
                <span className="command-palette-copy">
                  <small>{command.group}</small>
                  <strong>{command.label}</strong>
                  {command.subtitle && <em>{command.subtitle}</em>}
                </span>
                {command.shortcut && <kbd>{command.shortcut}</kbd>}
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
