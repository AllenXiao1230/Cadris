import { useRef, useState, type ReactNode } from "react";
import { Icon } from "../common/Icon";

type SettingsLayoutProps = {
  library: boolean;
  migration: boolean;
  semantic: boolean;
  updates: boolean;
  onClose: () => void;
  children: ReactNode;
};

export function SettingsLayout({ library, migration, semantic, updates, onClose, children }: SettingsLayoutProps) {
  const sections = [
    { id: "appearance", label: "外觀與操作" },
    { id: "ai", label: "AI 模型與分析" },
    { id: "semantic", label: "語意搜尋", hidden: !semantic },
    { id: "session", label: "工作階段", hidden: !library, divider: true },
    { id: "preview", label: "連拍與預覽", hidden: !library },
    { id: "sync", label: "同步", hidden: !library },
    { id: "migration", label: "路徑變更", hidden: !library || !migration },
    { id: "cache", label: "縮圖快取", hidden: !library },
    { id: "delivery", label: "交付與匯出", hidden: !library, divider: true },
    { id: "import", label: "匯入決定", hidden: !library },
    { id: "editor", label: "外部修圖軟體" },
    { id: "shortcuts", label: "快捷鍵", divider: true },
    { id: "hardware", label: "硬體控制器" },
    { id: "version", label: "版本與更新", hidden: !updates },
  ].filter((section) => !section.hidden);

  const [active, setActive] = useState("settings-appearance");
  const content = useRef<HTMLDivElement>(null);
  function jump(id: string) {
    const section = document.getElementById(id);
    section?.focus({ preventScroll: true });
    section?.scrollIntoView({ block: "start" });
    setActive(id);
  }
  function trackSection() {
    const scroller = content.current;
    if (!scroller) return;
    const atEnd = scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 1;
    const sections = Array.from(scroller.querySelectorAll<HTMLElement>(":scope > section"));
    const current = atEnd
      ? (sections.find((section) => section === document.activeElement) ?? sections[sections.length - 1])
      : sections.reverse().find((section) => section.offsetTop <= scroller.scrollTop + 32);
    if (current) setActive(current.id);
  }
  return (
    <section className="settings-page" aria-labelledby="settings-title">
      <div className="settings-card">
        <div className="settings-header">
          <h1 id="settings-title">設定</h1>
          <select aria-label="跳至設定區段" value={active} onChange={(event) => jump(event.target.value)}>
            {sections.map(({ id, label }) => (
              <option key={id} value={"settings-" + id}>
                {label}
              </option>
            ))}
          </select>
          <button type="button" className="icon-button" onClick={onClose} aria-label="返回圖庫" title="返回圖庫">
            <Icon name="close" />
          </button>
        </div>
        <div className="settings-index" role="navigation" aria-label="設定區段">
          {sections.map(({ id, label, divider }) => (
            <button
              key={id}
              type="button"
              className={divider ? "new-group" : undefined}
              aria-current={active === "settings-" + id ? "location" : undefined}
              onClick={() => jump("settings-" + id)}
            >
              {label}
            </button>
          ))}
        </div>
        <div className="settings-content" ref={content} onScroll={trackSection}>
          {children}
        </div>
      </div>
    </section>
  );
}
