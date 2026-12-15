import { useId, useRef, type ReactNode } from "react";
import { Icon } from "../common/Icon";

export function SettingsHelp({ title, children }: { title: string; children: ReactNode }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  return (
    <div className="settings-topic">
      <h2>{title}</h2>
      <button
        type="button"
        className="help-button"
        aria-label={title + "說明"}
        aria-haspopup="dialog"
        onClick={(event) => {
          event.currentTarget.focus();
          dialog.current?.showModal();
        }}
      >
        <Icon name="info" />
      </button>
      <dialog
        ref={dialog}
        aria-labelledby={titleId}
        className="settings-help"
        onKeyDown={(event) => event.stopPropagation()}
        onClick={(event) => {
          if (event.target === event.currentTarget) dialog.current?.close();
        }}
      >
        <div>
          <div className="help-heading">
            <h3 id={titleId}>{title}說明</h3>
            <button
              type="button"
              className="icon-button"
              aria-label="關閉說明"
              onClick={() => dialog.current?.close()}
            >
              <Icon name="close" />
            </button>
          </div>
          {children}
        </div>
      </dialog>
    </div>
  );
}
