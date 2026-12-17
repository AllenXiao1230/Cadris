import { useLayoutEffect, useRef, useState } from "react";
import { deviceLabel } from "../../lib/portableReview";

type Props = {
  busy: boolean;
  error: string;
  pending: boolean;
  paused: boolean;
  onClose: () => void;
  onConfirm: (device: string) => void;
};

export function HandoffDialog({ busy, error, pending, paused, onClose, onConfirm }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [name, setName] = useState(deviceLabel);
  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  return <dialog ref={ref} className="settings-help update-dialog handoff-dialog" aria-labelledby="handoff-title"
    onCancel={event => { event.preventDefault(); if (!busy) onClose(); }} onKeyDown={event => event.stopPropagation()}>
    <div>
      <h3 id="handoff-title">關閉圖庫並準備交接</h3>
      <p>{pending ? "尚未選擇接續方式，將保留上次的審片位置。" :
        paused ? "工作階段已暫停，將保留暫停時的位置。" :
        "儲存目前的照片位置、檢視與篩選條件，並停止圖庫背景工作。"}
        請等圖庫關閉後再從系統安全退出磁碟。</p>
      {!pending && !paused && <label>這台裝置的顯示名稱
        <input maxLength={32} value={name} disabled={busy} onChange={event => setName(event.target.value)} />
      </label>}
      {error && <p role="alert" className="ingest-danger-text">{error}</p>}
      <div className="dialog-actions">
        <button disabled={busy} onClick={onClose}>取消</button>
        <button disabled={busy} className="primary" onClick={() => onConfirm(name.trim() || deviceLabel())}>
          {busy ? "正在關閉圖庫…" : error ? "重試交接" : "儲存並關閉"}
        </button>
      </div>
    </div>
  </dialog>;
}
