import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { Icon } from "../common/Icon";
import type { CommandItem } from "../dialogs/CommandPalette";

const menus = [
  { name: "圖庫", groups: ["圖庫", "最近開啟的圖庫"] },
  { name: "檢視", groups: ["檢視"] },
  { name: "篩選", groups: ["篩選", "智慧集合"] },
  { name: "AI 工具", groups: ["AI 工具"] },
  { name: "交付", groups: ["交付"] },
  { name: "外觀", groups: ["主題", "外觀"] },
];

export function CommandMenus({ commands }: { commands: CommandItem[] }) {
  const [open, setOpen] = useState<number | null>(null);
  const bar = useRef<HTMLDivElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const startAtEnd = useRef(false);
  const hovered = useRef<number | null>(null);

  function trigger(index: number) {
    return bar.current?.querySelectorAll<HTMLButtonElement>("[aria-haspopup=menu]")[index];
  }

  useEffect(() => {
    if (open === null) return;
    function dismiss(event: Event) {
      if (!bar.current?.contains(event.target as Node)) setOpen(null);
    }
    document.addEventListener("pointerdown", dismiss);
    document.addEventListener("focusin", dismiss);
    return () => {
      document.removeEventListener("pointerdown", dismiss);
      document.removeEventListener("focusin", dismiss);
    };
  }, [open]);

  useLayoutEffect(() => {
    if (open === null) return;
    const items = popup.current?.querySelectorAll("button");
    if (items?.length) items[startAtEnd.current ? items.length - 1 : 0].focus();
    startAtEnd.current = false;
  }, [open]);

  function close() {
    if (open !== null) trigger(open)?.focus();
    setOpen(null);
  }

  function navigate(event: KeyboardEvent, index: number) {
    hovered.current = null;
    const { key } = event;
    if (event.metaKey || event.ctrlKey || key === "Tab") {
      if (open !== null) close();
      return;
    }
    if (key === "Escape" && open !== null) {
      close();
    } else if (key === "ArrowLeft" || key === "ArrowRight") {
      const next = (index + (key === "ArrowLeft" ? -1 : 1) + menus.length) % menus.length;
      if (open === null) trigger(next)?.focus();
      else setOpen(next);
    } else if (["ArrowDown", "ArrowUp", "Home", "End"].includes(key)) {
      if (open === null) {
        startAtEnd.current = key === "ArrowUp" || key === "End";
        setOpen(index);
      } else {
        const items = Array.from(popup.current?.querySelectorAll("button") ?? []);
        const current = items.indexOf(event.target as HTMLButtonElement);
        const step = key === "ArrowUp" ? -1 : 1;
        const next =
          key === "Home" ? 0 : key === "End" ? items.length - 1 : (current + step + items.length) % items.length;
        items[next]?.focus();
      }
    } else return;
    event.stopPropagation();
    event.preventDefault();
  }

  return (
    <div className="command-menus" ref={bar} role="group" aria-label="指令分類">
      {menus.map(({ name, groups }, index) => (
        <div key={name} onKeyDown={(event) => navigate(event, index)}>
          <button
            type="button"
            aria-haspopup="menu"
            aria-expanded={open === index}
            onClick={() => {
              setOpen(open === index && hovered.current !== index ? null : index);
              hovered.current = null;
            }}
            onPointerEnter={(event) => {
              if (event.pointerType === "mouse" && open !== null && open !== index) {
                hovered.current = index;
                setOpen(index);
              }
            }}
          >
            {name}
          </button>
          {open === index && (
            <div className="command-menu" ref={popup} role="menu" aria-label={name}>
              {groups.map((group) => {
                const items = commands.filter((item) => item.group === group);
                return (
                  items.length > 0 && (
                    <div role="group" key={group} aria-label={group}>
                      {group !== name && <strong>{group}</strong>}
                      {items.map((item) => (
                        <button
                          type="button"
                          key={item.id}
                          tabIndex={-1}
                          role={item.checked === undefined ? "menuitem" : "menuitemradio"}
                          aria-checked={item.checked}
                          aria-disabled={item.disabled}
                          title={item.subtitle}
                          onClick={() => {
                            if (item.disabled) return;
                            close();
                            item.onSelect();
                          }}
                        >
                          <span>{item.label.replace(/^(智慧集合：|切換主題：|切換至|僅顯示)/, "")}</span>
                          {item.checked && <Icon name="check" />}
                          {item.shortcut && <kbd>{item.shortcut}</kbd>}
                        </button>
                      ))}
                    </div>
                  )
                );
              })}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}
